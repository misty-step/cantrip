//! What the owner's own agents need beyond meetings: every dictation, meeting
//! and note from every device in one list, plus vocabulary and settings.
//! Reading works with the app closed. Changes go to the running app, as the
//! `cantrip` commands do.
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, eyre};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{ErrorData, schemars, tool, tool_router};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{MeetingServer, reply};
use crate::cantrip::config::shared;
use crate::control::{ControlCommand, ControlReply};
use crate::desktop::events::now_ms;
use crate::meeting::query::{TimeRange, iso_local, search_texts};

/// The tools that change something. `--read-only` leaves them out.
pub(super) const CHANGES: [&str; 3] = ["add_vocabulary", "remove_vocabulary", "set_setting"];
const LONGEST: usize = 20_000;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FindNotesArgs {
    /// Words to find, ranked and tolerant of misspellings. Double quotes require an
    /// exact phrase. Without a query, lists the newest notes.
    #[serde(default)]
    pub query: Option<String>,
    /// Only notes from this time or later: `2026-10-15`, `2026-10-15T14:00`, RFC 3339,
    /// `today`, `yesterday`, or relative `7d`/`36h`.
    #[serde(default)]
    pub since: Option<String>,
    /// Only notes before this time; a date alone includes that whole day.
    #[serde(default)]
    pub until: Option<String>,
    /// Maximum notes to return (default 20, maximum 200).
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct NoteArgs {
    /// The note's id from find_notes.
    pub id: String,
    /// `next_start` from the previous call, to continue a long note.
    #[serde(default)]
    pub start: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RecordingArgs {
    /// The note's id from find_notes.
    pub id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AddVocabularyArgs {
    /// The correct spelling.
    pub term: String,
    /// What Cantrip mishears it as.
    #[serde(default)]
    pub sounds_like: Vec<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RemoveVocabularyArgs {
    /// The term to remove, with all its spellings.
    pub term: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GetSettingsArgs {
    /// One setting's key. Without it, returns every setting with its value and choices.
    #[serde(default)]
    pub key: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SetSettingArgs {
    /// The key from get_settings.
    pub key: String,
    /// The new value, written as get_settings shows it.
    pub value: String,
}

/// One dictation, meeting or voice note, from this device or another.
struct Note {
    id: String,
    at: u64,
    kind: &'static str,
    title: String,
    summary: Option<String>,
    /// The text to read first, then what was heard before editing.
    texts: Vec<String>,
    /// Where the sound is, for a note made on this device.
    folder: Option<PathBuf>,
}

fn read(folder: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(folder.join(name)).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

fn first_words(text: &str) -> String {
    let mut words = text.split_whitespace();
    let words: Vec<_> = words.by_ref().take(10).collect();
    words.join(" ").trim_start_matches("# ").to_owned()
}

/// This device's own notes. Folder names begin with the time they were made.
fn own(base: &Path) -> Vec<Note> {
    let mut notes = vec![];
    for (root, kind) in [("archive", "dictation"), ("meetings", "meeting")] {
        let folders = std::fs::read_dir(base.join(root)).into_iter().flatten();
        for folder in folders.flatten().map(|entry| entry.path()) {
            let Some(id) = folder.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let time = id.strip_prefix("history-").unwrap_or(id).split('-').next();
            let Some(at) = time.and_then(|time| time.parse().ok()) else {
                continue;
            };
            let texts: Vec<_> = if kind == "meeting" {
                read(&folder, "transcript.md").into_iter().collect()
            } else {
                let mut texts: Vec<_> = ["final.txt", "processed.txt", "raw.txt"]
                    .into_iter()
                    .filter_map(|name| read(&folder, name))
                    .collect();
                texts.dedup();
                texts
            };
            if texts.is_empty() && !folder.join("audio.wav").is_file() {
                continue;
            }
            let title = texts.first().map_or("Audio recording".into(), |text| {
                first_words(text.lines().next().unwrap_or_default())
            });
            let (title, summary) = if kind == "meeting" {
                crate::meeting::read_manifest(&folder).ok().map(|m| {
                    (
                        crate::meeting::display_title(&m),
                        m.notes.map(|n| n.summary),
                    )
                })
            } else {
                read(&folder, "summary.json")
                    .and_then(|data| {
                        serde_json::from_str::<crate::cantrip::summaries::Summary>(&data).ok()
                    })
                    .map(|n| (n.title, Some(n.summary)))
            }
            .unwrap_or((title, None));
            notes.push(Note {
                summary,
                id: id.to_owned(),
                at,
                kind,
                title,
                texts,
                folder: Some(folder),
            });
        }
    }
    notes
}

#[cfg(unix)]
fn account(op: &str, arg: &str) -> Result<Value, String> {
    // The app syncs every few seconds and holds the account while it does.
    let mut result = Err(String::new());
    for _ in 0..20 {
        result = crate::cantrip::account::run(op, arg);
        match &result {
            Err(error) if error.contains("sync is running") => {
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            _ => break,
        }
    }
    result
}
#[cfg(not(unix))]
fn account(_: &str, _: &str) -> Result<Value, String> {
    Err("Account sync isn't available on this computer.".into())
}

fn synced(library: &Value) -> Vec<Note> {
    let notes = library["library"].as_array().into_iter().flatten();
    notes
        .filter_map(|note| {
            let versions = note["versions"].as_array().into_iter().flatten();
            // The account lists what was heard first and the final text later.
            let mut texts: Vec<_> = versions
                .filter_map(|version| version["text"].as_str().map(str::to_owned))
                .collect();
            texts.reverse();
            Some(Note {
                id: note["id"].as_str()?.to_owned(),
                at: note["timestamp"].as_u64()?,
                kind: "other device",
                summary: note["summary"].as_str().map(str::to_owned),
                title: note["title"].as_str().unwrap_or_default().to_owned(),
                texts,
                folder: None,
            })
        })
        .collect()
}

/// Every note, newest first, and why another device's notes are missing.
fn notes() -> Result<(Vec<Note>, Option<String>)> {
    let mut notes = own(&crate::app_paths::support_dir()?);
    let problem = match account("local", "") {
        Ok(library) => {
            notes.extend(synced(&library));
            None
        }
        Err(problem) => Some(problem),
    };
    notes.sort_by_key(|note| std::cmp::Reverse(note.at));
    Ok((notes, problem))
}

fn find(notes: &[Note], args: &FindNotesArgs, now: u64) -> Result<Value> {
    let range = TimeRange::parse(args.since.as_deref(), args.until.as_deref(), now)?;
    let limit = args.limit.unwrap_or(20).clamp(1, 200);
    let inside: Vec<_> = notes.iter().filter(|n| range.contains(n.at)).collect();
    let row = |note: &Note, snippet: String| {
        json!({"id":note.id, "time":iso_local(note.at), "kind":note.kind,
            "title":note.title, "summary":note.summary, "text":snippet})
    };
    let query = args.query.as_deref().unwrap_or_default().trim();
    let mut rows: Vec<_> = if query.is_empty() {
        let short = |note: &Note| {
            let text = note.texts.first().map_or("", String::as_str);
            text.chars().take(200).collect()
        };
        inside.iter().map(|note| row(note, short(note))).collect()
    } else {
        let texts: Vec<Vec<&str>> = inside
            .iter()
            .map(|note| {
                note.texts
                    .iter()
                    .chain(note.summary.iter())
                    .chain(std::iter::once(&note.title))
                    .map(String::as_str)
                    .collect()
            })
            .collect();
        let hits = search_texts(&texts, query, &[])?;
        let hits = hits.into_iter();
        hits.map(|hit| row(inside[hit.index], hit.snippet))
            .collect()
    };
    let found = rows.len();
    rows.truncate(limit);
    Ok(json!({"found":found, "notes":rows}))
}

fn show(note: &Note, start: usize) -> Value {
    let text = note.texts.first().map_or("", String::as_str);
    let part: String = text.chars().skip(start).take(LONGEST).collect();
    let end = start + part.chars().count();
    let mut shown = json!({"id":note.id, "time":iso_local(note.at), "kind":note.kind,
        "title":note.title, "summary":note.summary, "text":part});
    if end < text.chars().count() {
        shown["next_start"] = json!(end);
    }
    if let Some(heard) = note
        .texts
        .last()
        .filter(|heard| *heard != text && start == 0)
    {
        shown["before_editing"] = heard.chars().take(LONGEST).collect::<String>().into();
    }
    shown
}

fn pick(notes: Vec<Note>, id: &str) -> Result<Note> {
    let mut notes = notes.into_iter();
    notes
        .find(|note| note.id == id)
        .ok_or_else(|| eyre!("No note has this id. Get one from find_notes."))
}

fn files(note: &Note) -> Result<Vec<PathBuf>> {
    let Some(folder) = &note.folder else {
        let view = account("audio", &note.id).map_err(|error| eyre!(error))?;
        let path = view["path"].as_str();
        return Ok(vec![path.ok_or_else(|| eyre!("No recording"))?.into()]);
    };
    let names = ["audio.wav", "system.wav", "microphone.wav"];
    let files = names.map(|name| folder.join(name)).into_iter();
    let files: Vec<_> = files.filter(|file| file.is_file()).collect();
    if files.is_empty() {
        return Err(eyre!("This note's recording is no longer kept."));
    }
    Ok(files)
}

/// The file behind a download path from get_recording: a note's id and a number.
#[cfg(unix)]
pub(crate) fn recording(place: &str) -> Result<PathBuf> {
    let (id, number) = place.split_once('/').ok_or_else(|| eyre!("No recording"))?;
    let number: usize = number.parse()?;
    let mut files = files(&pick(notes()?.0, id)?)?.into_iter();
    files.nth(number).ok_or_else(|| eyre!("No recording"))
}

/// The words every device shares: the app's own list and the config file's.
fn vocabulary() -> Result<String> {
    let mut words = crate::app_settings::AppSettings::read()?.vocabulary;
    if let Some(config) = shared::load()? {
        shared::add_words(&config, &mut words);
    }
    Ok(json!({"entries":words}).to_string())
}

fn remove_word(term: String) -> Result<String> {
    // The app first: when it is closed, nothing changes.
    let removed = control(ControlCommand::VocabularyRemove { term: term.clone() })?;
    if shared::remove_word(&term)? {
        return Ok(json!({"status":"done", "changed":true}).to_string());
    }
    Ok(removed)
}

/// Runs a command in the open app and returns its versioned reply.
fn control(command: ControlCommand) -> Result<String> {
    match crate::control::cli::ask(command) {
        ControlReply::Error { message, .. } => Err(eyre!(message)),
        reply => Ok(serde_json::to_string(&reply)?),
    }
}

#[tool_router(router = everything, vis = "pub(super)")]
impl MeetingServer {
    #[tool(
        description = "Find anything the person has said to Cantrip: dictations, meetings and \
voice notes, from this computer and their other devices, newest first or ranked by query. \
Start here unless you need a meeting's speakers or times.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    fn find_notes(
        &self,
        Parameters(args): Parameters<FindNotesArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        reply(notes().and_then(|(notes, problem)| {
            let mut found = find(&notes, &args, now_ms())?;
            if let Some(problem) = problem {
                found["other_devices_missing"] = problem.into();
            }
            Ok(found.to_string())
        }))
    }

    #[tool(
        description = "Read one note in full, with what was heard before editing when that \
differs. Long notes return next_start to continue.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    fn get_note(
        &self,
        Parameters(args): Parameters<NoteArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        reply(notes().and_then(|(notes, _)| {
            Ok(show(&pick(notes, &args.id)?, args.start.unwrap_or(0)).to_string())
        }))
    }

    #[tool(
        description = "Get a note's WAV files: paths on this computer, or downloads for an agent \
elsewhere. A recording from \
another device is downloaded first. A meeting made here has one file for each side.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    fn get_recording(
        &self,
        Parameters(args): Parameters<RecordingArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        reply(notes().and_then(|(notes, _)| {
            let files = files(&pick(notes, &args.id)?)?;
            if self.remote {
                let places = 0..files.len();
                let places: Vec<_> = places
                    .map(|n| format!("recordings/{}/{n}", args.id))
                    .collect();
                return Ok(
                    json!({"download":places, "how":"GET each path from the address \
that serves /mcp, with the same Authorization header. Each is a WAV file."})
                    .to_string(),
                );
            }
            Ok(json!({"files":files}).to_string())
        }))
    }

    #[tool(
        description = "List the person's vocabulary: each term and what Cantrip mishears it as. \
It is shared with their other devices.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    fn list_vocabulary(&self) -> Result<CallToolResult, ErrorData> {
        reply(vocabulary())
    }

    #[tool(
        description = "Add a term, or more misheard spellings to one already there. This \
changes every device. Needs Cantrip open.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            open_world_hint = false
        )
    )]
    fn add_vocabulary(
        &self,
        Parameters(args): Parameters<AddVocabularyArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        reply(control(ControlCommand::VocabularyAdd {
            term: args.term,
            sounds_like: args.sounds_like,
        }))
    }

    #[tool(
        description = "Remove a term and its spellings from every device. Needs Cantrip open.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    fn remove_vocabulary(
        &self,
        Parameters(args): Parameters<RemoveVocabularyArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        reply(remove_word(args.term))
    }

    #[tool(
        description = "Read Cantrip's settings on this computer, with each one's choices. \
Needs Cantrip open.",
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    fn get_settings(
        &self,
        Parameters(args): Parameters<GetSettingsArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        reply(control(ControlCommand::SettingsGet { key: args.key }))
    }

    #[tool(
        description = "Change one setting on this computer. Read it first with get_settings, \
and only change what the person asked for. Needs Cantrip open.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            open_world_hint = false
        )
    )]
    fn set_setting(
        &self,
        Parameters(args): Parameters<SetSettingArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        reply(control(ControlCommand::SettingsSet {
            key: args.key,
            value: args.value,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(base: &Path, folder: &str, files: &[(&str, &str)]) {
        std::fs::create_dir_all(base.join(folder)).unwrap();
        for (name, text) in files {
            std::fs::write(base.join(folder).join(name), text).unwrap();
        }
    }

    #[test]
    fn generated_metadata_is_searchable_without_replacing_the_original() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "archive/1797000000000-1-0",
            &[
                ("raw.txt", "uh send the plates"),
                ("final.txt", "Send the plates."),
                (
                    "summary.json",
                    r#"{"title":"Crockery","summary":"Ship ceramics."}"#,
                ),
            ],
        );
        let notes = own(dir.path());
        let shown = show(&notes[0], 0);
        assert_eq!(shown["title"], "Crockery");
        assert_eq!(shown["summary"], "Ship ceramics.");
        assert_eq!(shown["text"], "Send the plates.");
        assert_eq!(shown["before_editing"], "uh send the plates");
        for word in ["ceramics", "crockery", "plates"] {
            let args = FindNotesArgs {
                query: Some(word.into()),
                since: None,
                until: None,
                limit: None,
            };
            assert_eq!(find(&notes, &args, 1797001000000).unwrap()["found"], 1);
        }
    }

    #[test]
    fn notes_from_every_place_are_found_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        let spoken = [
            ("raw.txt", "um the kettle"),
            ("processed.txt", "The kettle."),
            ("final.txt", "The kettle."),
            ("audio.wav", "x"),
        ];
        write(base, "archive/1797000000000-1-0", &spoken);
        write(
            base,
            "archive/history-1797000100000-4",
            &[("final.txt", "Old one")],
        );
        write(base, "archive/1797000200000-1-1", &[("audio.wav", "x")]);
        write(base, "archive/1797000300000-1-2", &[]);
        write(base, "archive/retries", &[("4-1-2-3.json", "{}")]);
        let long = format!("# Budget review\n\n{}", "é".repeat(LONGEST));
        write(
            base,
            "meetings/1797000400000-9",
            &[("transcript.md", &long), ("system.wav", "x")],
        );
        let mut notes = own(base);
        notes.extend(synced(
            &json!({"library":[{"id":"ab12", "timestamp":1797000500000_u64,
            "title":"Phone note", "versions":[{"label":"Raw","text":"uh a teapot"},
            {"label":"Final","text":"A teapot."}]}]}),
        ));
        notes.sort_by_key(|note| std::cmp::Reverse(note.at));
        let ask = |query: &str, limit| {
            let args = FindNotesArgs {
                query: Some(query.into()),
                since: None,
                until: None,
                limit,
            };
            find(&notes, &args, 1797001000000).unwrap()
        };
        let all = ask("", None);
        let titles: Vec<_> = all["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| &n["title"])
            .collect();
        assert_eq!(
            json!(titles),
            json!([
                "Phone note",
                "Budget review",
                "Audio recording",
                "Old one",
                "The kettle."
            ])
        );
        assert_eq!(ask("", Some(2))["notes"].as_array().unwrap().len(), 2);
        assert_eq!(ask("", Some(2))["found"], 5);
        assert_eq!(ask("teapot", None)["notes"][0]["id"], "ab12");
        // Words that editing took out are found too.
        assert_eq!(ask("um", None)["notes"][0]["id"], "1797000000000-1-0");

        let note = |id: &str| notes.iter().find(|note| note.id == id).unwrap();
        let shown = show(note("ab12"), 0);
        assert_eq!(
            (&shown["text"], &shown["before_editing"]),
            (&json!("A teapot."), &json!("uh a teapot"))
        );
        let meeting = note("1797000400000-9");
        let start = show(meeting, 0)["next_start"].as_u64().unwrap() as usize;
        let rest = show(meeting, start);
        assert!(rest["next_start"].is_null() && rest["text"].as_str().unwrap().ends_with('é'));
        assert_eq!(
            files(meeting).unwrap(),
            [base.join("meetings/1797000400000-9/system.wav")]
        );
        assert!(files(note("history-1797000100000-4")).is_err());
    }

    #[test]
    fn a_read_only_or_mirrored_server_offers_no_changes() {
        let names = |server: MeetingServer| -> Vec<String> {
            let tools = server.tool_router.list_all().into_iter();
            tools.map(|tool| tool.name.to_string()).collect()
        };
        let all = names(MeetingServer::with_everything("/nowhere".into(), false));
        let reading = names(MeetingServer::with_everything("/nowhere".into(), true));
        assert_eq!(all.len(), 13);
        assert_eq!(reading.len(), 10);
        assert!(
            CHANGES
                .iter()
                .all(|c| all.contains(&c.to_string()) && !reading.contains(&c.to_string()))
        );
        assert_eq!(names(MeetingServer::new("/nowhere".into())).len(), 5);
    }
}
