//! Send completed local originals only. Remote manifests are an encrypted,
//! read-only projection; no path in this module writes back into the archive.
use crate::{
    BAD, Login, Map, Post, Result,
    crypto::*,
    meetings, string,
    vault::{self, STORAGE},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::{
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, UNIX_EPOCH},
};

const BLOCK: usize = 512 * 1024;
const REFERENCE: f64 = 978307200.;
const LARGE: &str = "A recording is too large to share.";
/// Ends a pass that has been sending for a while, so that new notes, words and
/// commands don't wait for a long upload. The next pass goes on from there.
const LATER: &str = "More to send.";
const TURN: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 20 });
#[derive(Serialize, Deserialize)]
struct Note {
    id: String,
    date: f64,
    audio: Vec<String>,
    size: usize,
    texts: Map,
}
#[derive(Serialize, Deserialize, PartialEq)]
struct Entry {
    source: String,
    name: String,
    version: String,
    epoch: usize,
}
#[derive(Serialize, Deserialize)]
struct Copy {
    entry: Entry,
    note: Note,
}
#[derive(Serialize, Deserialize, Default)]
struct Progress {
    stamp: String,
    audio: Vec<String>,
    revision: String,
}
impl Progress {
    /// The length of the audio, once all of it is in the account.
    fn sent(&self) -> Option<usize> {
        let size: usize = self.stamp.split('/').next()?.parse().ok()?;
        (!self.revision.is_empty() && self.audio.len() == size.div_ceil(BLOCK)).then_some(size)
    }
}
enum Audio {
    File(fs::File),
    Meeting(meetings::Mix),
}
impl Audio {
    fn read(&mut self, start: usize, length: usize) -> Result<Vec<u8>> {
        match self {
            Self::File(file) => {
                let mut data = vec![0; length];
                file.seek(std::io::SeekFrom::Start(start as u64))
                    .map_err(|_| STORAGE)?;
                file.read_exact(&mut data).map_err(|_| STORAGE)?;
                Ok(data)
            }
            Self::Meeting(mix) => mix.read(start, length),
        }
    }
}
/// A finished recording as it is on this device.
struct Local {
    texts: Map,
    audio: Audio,
    files: Vec<PathBuf>,
    size: usize,
}
impl Local {
    /// Nothing when there is no sound in it, or no words yet.
    fn open(folder: &Path, meeting: bool) -> Result<Option<Self>> {
        let path = folder.join("audio.wav");
        let local = if meeting {
            let mix = meetings::Mix::open(folder)?;
            Self {
                files: mix.files(),
                size: mix.size(),
                texts: meetings::texts(folder)?,
                audio: Audio::Meeting(mix),
            }
        } else {
            if !regular(&path) {
                return Ok(None);
            }
            let mut wav = fs::File::open(&path).map_err(|_| STORAGE)?;
            let size = wav.metadata().map_err(|_| STORAGE)?.len() as usize;
            if size <= 44 {
                return Ok(None);
            }
            let mut header = [0; 12];
            wav.read_exact(&mut header).map_err(|_| STORAGE)?;
            if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
                return Err(STORAGE);
            }
            Self {
                texts: words(folder)?,
                audio: Audio::File(wav),
                files: vec![path],
                size,
            }
        };
        if local.size >= 1_000_000_000 || local.length() > 580_000 {
            return Err(LARGE);
        }
        Ok((!local.texts.is_empty()).then_some(local))
    }
    fn length(&self) -> usize {
        self.texts.values().map(String::len).sum()
    }
}
/// Changes when the audio does.
fn stamp(size: usize, files: &[PathBuf]) -> Result<String> {
    let mut stamp = size.to_string();
    for file in files {
        let modified = file.metadata().and_then(|m| m.modified());
        stamp += &format!("/{:?}", modified.map_err(|_| STORAGE)?);
    }
    Ok(stamp)
}
/// The words of a dictation. One that never got any, such as an audio file,
/// goes with a name once it has clearly finished.
fn words(folder: &Path) -> Result<Map> {
    let mut texts = Map::new();
    for file in fs::read_dir(folder).map_err(|_| STORAGE)? {
        let file = file.map_err(|_| STORAGE)?;
        let name = file.file_name().to_string_lossy().to_string();
        if !include(&name) || !regular(&file.path()) {
            continue;
        }
        if file.metadata().map_err(|_| STORAGE)?.len() > 580_000 {
            return Err(LARGE);
        }
        let text = fs::read_to_string(file.path()).map_err(|_| STORAGE)?;
        if !text.is_empty() {
            texts.insert(name, text);
        }
    }
    // Only the two display fields travel with the note. They are not edits.
    let summary = folder.join("summary.json");
    if !cfg!(target_os = "ios")
        && texts.contains_key("final.txt")
        && regular(&summary)
        && summary.metadata().is_ok_and(|m| m.len() <= 4096)
        && let Ok(bytes) = fs::read(summary)
        && let Ok(notes) = serde_json::from_slice::<Value>(&bytes)
        && let (Some(title), Some(body)) = (notes["title"].as_str(), notes["summary"].as_str())
    {
        texts.insert("title.txt".into(), title.into());
        texts.insert("summary.txt".into(), body.into());
    }
    let captured = folder.join("captured").metadata();
    let captured = captured.and_then(|m| m.modified()).ok();
    let settled = captured.is_some_and(|at| at.elapsed().is_ok_and(|age| age > SETTLED));
    if texts.is_empty() && settled && !silent(folder) {
        texts.insert("title.txt".into(), "Audio recording".into());
    }
    Ok(texts)
}
const SETTLED: Duration = Duration::from_secs(600);
/// The iPhone listened to all of it and heard nobody, as when a pocket pressed
/// the button. That stays there.
fn silent(folder: &Path) -> bool {
    receipt(folder).is_some_and(|r| r["failure"] == "noWords")
}
/// The iPhone still has to transcribe this or finish its edit. It keeps a
/// receipt until then, and writes a failure into it when it gives up.
fn unfinished(folder: &Path, texts: &Map) -> bool {
    match receipt(folder) {
        Some(receipt) => receipt["failure"].is_null(),
        None => texts.keys().all(|name| name == "title.txt"),
    }
}
fn receipt(folder: &Path) -> Option<Value> {
    let receipt = fs::read(folder.join("transcription.json")).ok()?;
    // One that can't be read stops the iPhone too, until the person retries.
    Some(serde_json::from_slice(&receipt).unwrap_or_else(|_| json!({"failure":"storage"})))
}

/// Notes that the person deleted this recording, so that the next sync removes
/// its account copy. A folder that is only missing never counts as deleted.
pub(super) fn forget(base: &Path, folder: &str) -> Result<()> {
    let dir = base.join("Account");
    if folder.is_empty() || folder.starts_with('.') || folder.contains(['/', '\\', ':']) {
        return Err(BAD);
    }
    if !dir.exists() {
        return Ok(());
    }
    fs::write(dir.join(format!("{folder}{DELETED}")), "").map_err(|_| STORAGE)
}
const DELETED: &str = ".deleted";

fn names(dir: &Path) -> Result<Vec<String>> {
    let files = fs::read_dir(dir).map_err(|_| STORAGE)?;
    Ok(files
        .filter_map(|f| f.ok()?.file_name().into_string().ok())
        .collect())
}
fn regular(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_file())
}
fn digits(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|c| c.is_ascii_digit())
}
fn source(path: &Path) -> Option<f64> {
    let name = path.file_name()?.to_str()?;
    if cfg!(target_os = "ios") {
        let parts: Vec<_> = name.split('-').map(str::len).collect();
        if parts != [8, 4, 4, 4, 12] || !name.bytes().all(|c| c == b'-' || c.is_ascii_hexdigit()) {
            return None;
        }
        return Some(
            path.metadata()
                .ok()?
                .created()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs_f64(),
        );
    }
    let parts: Vec<_> = name.split('-').collect();
    let (stamp, rest) = match parts.as_slice() {
        // Kept from History when the archive was first turned on.
        ["history", stamp, id] => (stamp, [id, id]),
        [stamp, a, b] => (stamp, [a, b]),
        _ => return None,
    };
    if !digits(stamp, 13) || rest.iter().any(|v| v.is_empty() || !digits(v, v.len())) {
        return None;
    }
    Some(stamp.parse::<f64>().ok()? / 1000.)
}
fn include(name: &str) -> bool {
    if !cfg!(target_os = "ios") {
        return matches!(name, "raw.txt" | "processed.txt" | "final.txt");
    }
    let Some(stem) = name.strip_suffix(".txt") else {
        return false;
    };
    match stem.split('-').collect::<Vec<_>>().as_slice() {
        ["title"] => true,
        ["raw", n] | ["subject", "raw", n] => digits(n, 8),
        ["clean" | "elevate", n, m] => digits(n, 8) && digits(m, 8),
        _ => false,
    }
}
impl Login {
    fn cache(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}.inbox", self.device()))
    }
    fn copies(&self, dir: &Path) -> Result<Vec<Copy>> {
        let file = self.cache(dir);
        if !file.exists() {
            return Ok(vec![]);
        }
        let bytes = Seal(&self.id, &self.private)
            .decrypt("inbox", &fs::read(file).map_err(|_| STORAGE)?)?;
        serde_json::from_slice(&bytes).map_err(|_| BAD)
    }
    pub(super) fn notes(&self, dir: &Path) -> Result<Value> {
        Ok(Value::Array(
            self.copies(dir)?
                .into_iter()
                .map(|c| json!(c.note))
                .collect(),
        ))
    }
    fn progress(&self, dir: &Path, id: &str) -> Option<Progress> {
        let bytes = fs::read(dir.join(format!("{id}.sent"))).ok()?;
        let clear = Seal(&self.id, &self.private).decrypt(id, &bytes).ok()?;
        serde_json::from_slice(&clear).ok()
    }
    /// Removes the account copies of recordings the person deleted here, and of
    /// those in which nobody spoke.
    fn remove(&self, post: &Post, base: &Path, dir: &Path) -> Result<()> {
        for (_, folder, meeting) in self.finished(base)? {
            if !meeting && let Some(id) = self.withdrawn(dir, &folder)? {
                self.withdraw(post, dir, &id)?;
            }
        }
        for name in names(dir)? {
            let Some(folder) = name.strip_suffix(DELETED) else {
                continue;
            };
            let id = Seal(&self.id, &self.private).tag(folder.as_bytes());
            // It may be back, such as a meeting taken out of the Trash.
            let back = ["archive", "Takes", "meetings"]
                .iter()
                .any(|root| base.join(root).join(folder).exists());
            if !back && dir.join(format!("{id}.sent")).exists() {
                self.withdraw(post, dir, &id)?;
            }
            fs::remove_file(dir.join(&name)).map_err(|_| STORAGE)?;
        }
        Ok(())
    }
    fn withdraw(&self, post: &Post, dir: &Path, id: &str) -> Result<()> {
        // Identical audio is stored once, so another note may use it.
        let mut audio = self.progress(dir, id).unwrap_or_default().audio;
        for other in names(dir)? {
            let other = other.strip_suffix(".sent").filter(|o| *o != id);
            if let Some(kept) = other.and_then(|o| self.progress(dir, o)) {
                audio.retain(|tag| !kept.audio.contains(tag));
            }
        }
        self.call(post, "remove", json!({"name":id,"audio":audio}))?;
        fs::remove_file(dir.join(format!("{id}.sent"))).map_err(|_| STORAGE)
    }
    fn receive(&self, post: &Post, dir: &Path) -> Result<()> {
        let old = self.copies(dir)?;
        let mut cached: BTreeMap<_, _> =
            old.into_iter().map(|c| (c.entry.name.clone(), c)).collect();
        let mut copies = vec![];
        let mut cursor = String::new();
        loop {
            let req = if cursor.is_empty() {
                json!({})
            } else {
                json!({"cursor":cursor})
            };
            let page = self.call(post, "list", req)?;
            let entries: Vec<Entry> =
                serde_json::from_value(page["records"].clone()).map_err(|_| BAD)?;
            for entry in entries {
                parse(&entry.name)?;
                parse(&entry.version)?;
                let origin = &entry.source;
                if !matches!(origin.as_str(), "mac" | "ios") {
                    parse(origin)?;
                }
                if let Some(copy) = cached.remove(&entry.name)
                    && copy.entry == entry
                {
                    copies.push(copy);
                    continue;
                }
                let seal = Seal(&self.id, self.roots.get(entry.epoch).ok_or(BAD)?);
                let item = self.call(post, "get", json!({"name":entry.name,"source":origin}))?;
                let purpose = format!("{origin}/note/{}/{}", entry.name, entry.version);
                let clear = seal.decrypt(&purpose, &decode(string(&item["value"])?)?)?;
                let note: Note = serde_json::from_slice(&clear).map_err(|_| BAD)?;
                if note.id != entry.name
                    || seal.tag(&clear) != entry.version
                    || !(-REFERENCE..252423993600.).contains(&note.date)
                    || !(45..1_000_000_000).contains(&note.size)
                    || note.audio.len() != note.size.div_ceil(BLOCK)
                    || note.audio.iter().any(|k| parse(k).is_err())
                {
                    return Err(BAD);
                }
                copies.push(Copy { entry, note });
            }
            let Some(next) = page["cursor"].as_str() else {
                break;
            };
            if next <= cursor.as_str() {
                return Err(BAD);
            }
            cursor = next.to_owned();
        }
        // What is left was removed from the account.
        for name in cached.keys() {
            let _ = fs::remove_file(dir.join(format!("{name}.wav")));
        }
        copies.sort_by(|a, b| b.note.date.total_cmp(&a.note.date));
        let raw = serde_json::to_vec(&copies).map_err(|_| BAD)?;
        vault::write(
            &self.cache(dir),
            &Seal(&self.id, &self.private).encrypt("inbox", &raw)?,
        )
    }
    /// Whether it ended with more to send.
    pub(super) fn sync(&self, post: &Post, base: &Path, dir: &Path) -> Result<bool> {
        self.receive(post, dir)?;
        // A removal that fails is tried again later and doesn't hold up notes.
        let removed = self.remove(post, base, dir);
        let more = self.send(post, base, dir)?;
        removed.map(|()| more)
    }
    /// What this device may send, with the newest first.
    fn finished(&self, base: &Path) -> Result<Vec<(f64, PathBuf, bool)>> {
        let Some(since) = self.since else {
            return Ok(vec![]);
        };
        let own = if cfg!(target_os = "ios") {
            "Takes"
        } else {
            "archive"
        };
        let mut found = vec![];
        for (name, meeting) in [(own, false), ("meetings", true)] {
            let root = base.join(name);
            if !root.exists() || root.is_symlink() {
                continue;
            }
            for item in fs::read_dir(root).map_err(|_| STORAGE)? {
                let folder = item.map_err(|_| STORAGE)?.path();
                if folder.is_symlink() || !folder.is_dir() {
                    continue;
                }
                let date = if meeting {
                    meetings::started(&folder)
                } else {
                    source(&folder).filter(|_| regular(&folder.join("captured")))
                };
                if let Some(date) = date.filter(|date| *date >= since) {
                    found.push((date, folder, meeting));
                }
            }
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(found)
    }
    /// What the account still lacks from this device: something `ready` to go,
    /// or only `words` on their way, also after the sound has gone. Reads only
    /// what is here, so that a phone knows offline if it has to wake again.
    pub(super) fn unsent(&self, base: &Path, dir: &Path) -> Result<Option<&'static str>> {
        let mut words = None;
        for file in fs::read_dir(dir).map_err(|_| STORAGE)?.flatten() {
            if file.file_name().to_string_lossy().ends_with(DELETED) {
                return Ok(Some("ready"));
            }
        }
        for (date, folder, meeting) in self.finished(base)? {
            let local = match Local::open(&folder, meeting) {
                Ok(Some(local)) => local,
                Ok(None) if self.withdrawn(dir, &folder)?.is_some() => return Ok(Some("ready")),
                // It goes without them if they take too long.
                Ok(None) if !meeting && regular(&folder.join("audio.wav")) && !silent(&folder) => {
                    words = Some("words");
                    continue;
                }
                // Trying again wouldn't change these.
                Ok(None) | Err(_) => continue,
            };
            let more = !meeting && unfinished(&folder, &local.texts);
            let id = self.name(&folder)?;
            let current = stamp(local.size, &local.files)?;
            let progress = self.resume(dir, &id, &current, &local);
            let done = match progress.sent() {
                Some(size) => {
                    let (_, version) = self.manifest(&id, date, &progress, size, local.texts)?;
                    progress.revision == version
                }
                None => false,
            };
            if !done {
                return Ok(Some("ready"));
            }
            if more {
                words = Some("words");
            }
        }
        Ok(words)
    }
    /// The account name of a recording that went before the iPhone had listened
    /// to it, and in which it then heard nobody. The account copy has to go.
    fn withdrawn(&self, dir: &Path, folder: &Path) -> Result<Option<String>> {
        let id = self.name(folder)?;
        let gone =
            silent(folder) && words(folder)?.is_empty() && dir.join(format!("{id}.sent")).exists();
        Ok(gone.then_some(id))
    }
    /// Identity survives key rotation, but chunk tags and revisions do not. The
    /// same recording always has the same name, so sending it again replaces it.
    fn name(&self, folder: &Path) -> Result<String> {
        let folder = folder.file_name().ok_or(BAD)?;
        Ok(Seal(&self.id, &self.private).tag(folder.as_encoded_bytes()))
    }
    fn resume(&self, dir: &Path, id: &str, current: &str, local: &Local) -> Progress {
        self.progress(dir, id)
            // Audio that has expired here stays in the account.
            .filter(|p| p.stamp == current || (local.files.is_empty() && p.sent().is_some()))
            .unwrap_or_else(|| Progress {
                stamp: current.to_owned(),
                ..Default::default()
            })
    }
    fn manifest(
        &self,
        id: &str,
        date: f64,
        progress: &Progress,
        size: usize,
        texts: Map,
    ) -> Result<(Vec<u8>, String)> {
        let note = Note {
            id: id.to_owned(),
            date: date - REFERENCE,
            audio: progress.audio.clone(),
            size,
            texts,
        };
        let clear = serde_json::to_vec(&note).map_err(|_| BAD)?;
        let version = self.seal()?.tag(&clear);
        Ok((clear, version))
    }
    fn send(&self, post: &Post, base: &Path, dir: &Path) -> Result<bool> {
        let found = self.finished(base)?;
        let (mut issue, end) = (Ok(()), Instant::now() + TURN);
        for (date, folder, meeting) in found {
            match self.upload(post, dir, &folder, date, meeting, end) {
                Err(LATER) => return issue.map(|()| true),
                Err(e @ (LARGE | STORAGE)) => issue = Err(e),
                other => other?,
            }
        }
        issue.map(|()| false)
    }
    fn upload(
        &self,
        post: &Post,
        dir: &Path,
        folder: &Path,
        date: f64,
        meeting: bool,
        end: Instant,
    ) -> Result<()> {
        let Some(mut local) = Local::open(folder, meeting)? else {
            return Ok(());
        };
        let (total, mut size) = (local.length(), local.size);
        let seal = self.seal()?;
        let device = self.device();
        let id = self.name(folder)?;
        let sidecar = dir.join(format!("{id}.sent"));
        let current = stamp(size, &local.files)?;
        let mut progress = self.resume(dir, &id, &current, &local);
        if progress.stamp != current {
            size = progress.sent().ok_or(BAD)?;
        }
        let checkpoint = |p: &Progress| {
            vault::write(
                &sidecar,
                &Seal(&self.id, &self.private)
                    .encrypt(&id, &serde_json::to_vec(p).map_err(|_| BAD)?)?,
            )
        };
        let offset = progress.audio.len() * BLOCK;
        if offset < size {
            let estimate = (size - offset) + size.div_ceil(BLOCK) * 620 + total + 2048;
            self.call(post, "reserve", json!({"name":id,"amount":estimate}))?;
            for start in (offset..size).step_by(BLOCK) {
                let data = local.audio.read(start, BLOCK.min(size - start))?;
                let tag = seal.tag(&data);
                let value = encode(seal.encrypt(&format!("{device}/audio/{tag}"), &data)?);
                self.call(post, "chunk", json!({"name":tag,"value":value}))?;
                progress.audio.push(tag);
                checkpoint(&progress)?;
                if start + BLOCK < size && Instant::now() >= end {
                    return Err(LATER);
                }
            }
        }
        let captured = meeting || regular(&folder.join("captured"));
        if !captured || (!local.files.is_empty() && stamp(size, &local.files).ok() != Some(current))
        {
            return Ok(());
        }
        let (clear, version) = self.manifest(&id, date, &progress, size, local.texts)?;
        if clear.len() > 610000 {
            return Err(LARGE);
        }
        if progress.revision != version {
            let value = encode(seal.encrypt(&format!("{device}/note/{id}/{version}"), &clear)?);
            self.call(
                post,
                "put",
                json!({"name":id,"version":version,"value":value}),
            )?;
            progress.revision = version;
            checkpoint(&progress)?;
            if Instant::now() >= end {
                return Err(LATER);
            }
        }
        Ok(())
    }
    pub(super) fn download(&self, post: &Post, dir: &Path, id: &str) -> Result<PathBuf> {
        parse(id)?;
        let Copy { entry, note } = self
            .copies(dir)?
            .into_iter()
            .find(|c| c.note.id == id)
            .ok_or("Sync first to find this note.")?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| STORAGE)?;
        let mut left = note.size;
        for key in note.audio {
            let item = self.call(post, "audio", json!({"source":entry.source,"name":key}))?;
            let epoch = item["epoch"].as_u64().ok_or(BAD)? as usize;
            let seal = Seal(&self.id, self.roots.get(epoch).ok_or(BAD)?);
            let clear = seal.decrypt(
                &format!("{}/audio/{key}", entry.source),
                &decode(string(&item["value"])?)?,
            )?;
            if seal.tag(&clear) != key || clear.len() != BLOCK.min(left) {
                return Err(BAD);
            }
            tmp.write_all(&clear).map_err(|_| STORAGE)?;
            left -= clear.len();
        }
        if left != 0 {
            return Err(BAD);
        }
        let path = dir.join(format!("{id}.wav"));
        tmp.persist(&path).map_err(|_| STORAGE)?;
        Ok(path)
    }
}
