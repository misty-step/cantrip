use super::*;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

const ID: &str = "1790001000000-1003";
const ROLLING: &str = "transcript.rolling.ndjson";
const MANIFEST: &str =
    include_str!("../../../tests/fixtures/meetings/1790001000000-1003/manifest.json");

fn fixture() -> (Library, PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "cantrip-meeting-live-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let dir = root.join(ID);
    fs::create_dir_all(&dir).unwrap();
    save(&dir, "recording", false);
    (Library::new(root), dir)
}

fn save(dir: &Path, status: &str, imported: bool) {
    let mut manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    manifest["id"] = json!(dir.file_name().unwrap().to_str().unwrap());
    manifest["status"] = json!(status);
    manifest["imported"] = json!(imported);
    manifest["created_at_ms"] = json!(crate::desktop::events::now_ms());
    if let Ok(data) = fs::read(dir.join("manifest.json")) {
        manifest["created_at_ms"] =
            serde_json::from_slice::<Value>(&data).unwrap()["created_at_ms"].clone();
    }
    fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
}

fn lock(dir: &Path) -> File {
    let file = File::create(dir.join("active.lock")).unwrap();
    fs2::FileExt::lock_exclusive(&file).unwrap();
    file
}

fn snapshot(library: &Library, args: LiveArgs) -> Result<String> {
    let mut output = Vec::new();
    run(library, &args, false, &mut output)?;
    Ok(String::from_utf8(output).unwrap())
}

fn turn(start: u64, text: &str) -> String {
    format!(
        "{}\n",
        json!({"source":"system", "start_ms":start,"end_ms":start+1, "text":text})
    )
}

#[test]
fn mcp_live_requires_a_recorder_and_pins_pagination_to_the_returned_id() {
    let (library, dir) = fixture();
    let recorder = lock(&dir);
    fs::write(dir.join(ROLLING), turn(0, "Draft")).unwrap();
    let mut query = crate::meeting::query::TranscriptQuery {
        meeting_id: "live".into(),
        start: None,
        end: None,
        speaker: None,
        max_chars: 500,
        cursor: None,
    };
    let now = crate::desktop::events::now_ms() + 1000;
    let text = library.transcript(&query, now).unwrap();
    assert!(text.contains(ID) && text.contains("provisional") && text.contains("Draft"));
    query.cursor = Some("0:0".into());
    let error = library.transcript(&query, now).unwrap_err();
    assert!(error.to_string().contains("meeting id"));
    query.cursor = None;
    drop(recorder);
    assert!(library.transcript(&query, now).is_err());
    fs::remove_dir_all(library.root()).unwrap();
}

#[test]
fn only_the_recording_is_read_and_no_files_are_written() {
    let (library, dir) = fixture();
    let imported = library.root().join("1790001000010-1004");
    fs::create_dir(&imported).unwrap();
    save(&imported, "transcribing", true);
    let import = lock(&imported);
    let recorder = lock(&dir);
    let output = snapshot(&library, LiveArgs::default()).unwrap();
    assert!(output.contains("Waiting for the first words."));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    let path = snapshot(
        &library,
        LiveArgs {
            path: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(Path::new(path.trim()), dir.join(ROLLING));
    fs::write(dir.join(ROLLING), format!("{}{{", turn(1, "First"))).unwrap();
    let output = snapshot(
        &library,
        LiveArgs {
            json: true,
            ..Default::default()
        },
    )
    .unwrap();
    let value: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(value["meeting"]["id"], ID);
    assert_eq!(value["meeting"]["transcript_source"], "rolling");
    assert_eq!(value["entries"].as_array().unwrap().len(), 1);
    assert_eq!(value["entries"][0]["text"], "First");
    assert!(
        snapshot(&library, LiveArgs::default())
            .unwrap()
            .contains("First")
    );
    save(&imported, "recording", false);
    assert!(snapshot(&library, LiveArgs::default()).is_err());
    drop(import);
    drop(recorder);
    let err = snapshot(&library, LiveArgs::default())
        .unwrap_err()
        .to_string();
    assert!(err.contains("No meeting is recording."));
    fs::remove_dir_all(library.root()).unwrap();
}

fn follow(library: &Library, tick: impl FnMut()) -> Vec<Value> {
    let mut out = Vec::new();
    let args = LiveArgs {
        follow: true,
        ..Default::default()
    };
    read(library, &args, false, &mut out, tick).unwrap();
    String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

#[test]
fn follow_applies_corrections_and_waits_for_both_final_files() {
    let (library, dir) = fixture();
    let recorder = lock(&dir);
    let path = dir.join(ROLLING);
    let mut step = 0;
    let updates = follow(&library, || {
        step += 1;
        match step {
            1 => fs::write(&path, turn(0, "First")).unwrap(),
            2 => fs::write(
                &path,
                format!("{}{{\"covered_ms\":{{\"system\":55}}}}\n", turn(0, "First")),
            )
            .unwrap(),
            3 => fs::write(&path, format!("{}{}", turn(0, "First"), turn(1, "Second"))).unwrap(),
            4 => crate::durable::write_private(&path, turn(0, "Revised").as_bytes()).unwrap(),
            5 => {
                save(&dir, "transcribing", false);
                fs::write(dir.join("transcript.ndjson"), turn(0, "Final")).unwrap();
            }
            6 => {
                fs::write(dir.join("transcript.md"), "Final").unwrap();
                save(&dir, "complete", false);
                fs2::FileExt::unlock(&recorder).unwrap();
            }
            _ => panic!("continued after recorder exited"),
        }
    });
    assert_eq!(updates.len(), 6);
    assert_eq!(updates[0]["entries"], json!([]));
    assert_eq!(updates[2]["replace_from"], 1);
    assert_eq!(updates[2]["entries"][0]["text"], "Second");
    assert_eq!(updates[3]["replace_from"], 0);
    assert_eq!(updates[3]["entries"][0]["text"], "Revised");
    assert_eq!(updates[4]["entries"], json!([]));
    assert_eq!(updates[4]["meeting"]["transcript_source"], "rolling");
    assert_eq!(updates[5]["meeting"]["transcript_source"], "final");
    assert_eq!(updates[5]["meeting"]["in_progress"], false);
    assert_eq!(updates[5]["entries"][0]["text"], "Final");
    drop(recorder);
    fs::remove_dir_all(library.root()).unwrap();
}

#[test]
fn follow_reports_failure_and_interruption_without_leaking_errors_or_switching_calls() {
    let (library, dir) = fixture();
    let recorder = lock(&dir);
    let next = library.root().join("1790001000020-1010");
    let mut other = None;
    let mut step = 0;
    let updates = follow(&library, || {
        step += 1;
        match step {
            1 => fs::write(
                dir.join("transcript.rolling.error.txt"),
                "sensitive message",
            )
            .unwrap(),
            2 => {
                fs2::FileExt::unlock(&recorder).unwrap();
                fs::create_dir(&next).unwrap();
                save(&next, "recording", false);
                other = Some(lock(&next));
            }
            _ => panic!("continued after interruption"),
        }
    });
    assert_eq!(updates.len(), 3);
    assert_eq!(updates[1]["live_transcription_failed"], true);
    assert!(!updates[1].to_string().contains("sensitive message"));
    assert_eq!(updates[2]["meeting"]["status"], "interrupted");
    assert_eq!(updates[2]["meeting"]["id"], ID);
    drop(other);
    drop(recorder);
    fs::remove_dir_all(library.root()).unwrap();
}
