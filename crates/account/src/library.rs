//! Send completed local originals only. Remote manifests are an encrypted,
//! read-only projection; no path in this module writes back into the archive.
use crate::{
    BAD, Login, Map, Post, Result,
    crypto::*,
    string,
    vault::{self, STORAGE},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::{
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

const BLOCK: usize = 512 * 1024;
const REFERENCE: f64 = 978307200.;
const LARGE: &str = "A recording is too large to share.";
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
    let [stamp, a, b] = parts.as_slice() else {
        return None;
    };
    if !digits(stamp, 13) || [a, b].iter().any(|v| v.is_empty() || !digits(v, v.len())) {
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
        copies.sort_by(|a, b| b.note.date.total_cmp(&a.note.date));
        let raw = serde_json::to_vec(&copies).map_err(|_| BAD)?;
        vault::write(
            &self.cache(dir),
            &Seal(&self.id, &self.private).encrypt("inbox", &raw)?,
        )
    }
    pub(super) fn sync(&self, post: &Post, base: &Path, dir: &Path) -> Result<()> {
        self.receive(post, dir)?;
        let Some(since) = self.since else {
            return Ok(());
        };
        let root = base.join(if cfg!(target_os = "ios") {
            "Takes"
        } else {
            "archive"
        });
        if !root.exists() || root.is_symlink() {
            return Ok(());
        }
        let mut issue = Ok(());
        for item in fs::read_dir(root).map_err(|_| STORAGE)? {
            let folder = item.map_err(|_| STORAGE)?.path();
            if !folder.is_symlink()
                && folder.is_dir()
                && regular(&folder.join("captured"))
                && let Some(date) = source(&folder)
                && date >= since
            {
                match self.upload(post, dir, &folder, date) {
                    Err(e @ (LARGE | STORAGE)) => issue = Err(e),
                    other => other?,
                }
            }
        }
        issue
    }
    fn upload(&self, post: &Post, dir: &Path, folder: &Path, date: f64) -> Result<()> {
        let path = folder.join("audio.wav");
        if !regular(&path) {
            return Ok(());
        }
        let metadata = path.metadata().map_err(|_| STORAGE)?;
        let size = metadata.len() as usize;
        if size <= 44 {
            return Ok(());
        }
        if size >= 1_000_000_000 {
            return Err(LARGE);
        }
        let seal = self.seal()?;
        let device = self.device();
        // Identity survives key rotation, but future chunk tags and revisions do not.
        let id =
            Seal(&self.id, &self.private).tag(folder.file_name().ok_or(BAD)?.as_encoded_bytes());
        let mut texts = Map::new();
        let mut total = 0;
        for file in fs::read_dir(folder).map_err(|_| STORAGE)? {
            let file = file.map_err(|_| STORAGE)?;
            let name = file.file_name().to_string_lossy().to_string();
            if !include(&name) || !regular(&file.path()) {
                continue;
            }
            total += file.metadata().map_err(|_| STORAGE)?.len();
            if total > 580_000 {
                return Err(LARGE);
            }
            let text = fs::read_to_string(file.path()).map_err(|_| STORAGE)?;
            if !text.is_empty() {
                texts.insert(name, text);
            }
        }
        if texts.is_empty() {
            return Ok(());
        }
        let sidecar = dir.join(format!("{id}.sent"));
        let modified = metadata.modified().map_err(|_| STORAGE)?;
        let stamp = format!("{size}/{modified:?}");
        let mut progress = fs::read(&sidecar)
            .ok()
            .and_then(|b| Seal(&self.id, &self.private).decrypt(&id, &b).ok())
            .and_then(|b| serde_json::from_slice::<Progress>(&b).ok())
            .filter(|p| p.stamp == stamp)
            .unwrap_or(Progress {
                stamp,
                ..Default::default()
            });
        let checkpoint = |p: &Progress| {
            vault::write(
                &sidecar,
                &Seal(&self.id, &self.private)
                    .encrypt(&id, &serde_json::to_vec(p).map_err(|_| BAD)?)?,
            )
        };
        let mut wav = fs::File::open(&path).map_err(|_| STORAGE)?;
        let mut header = [0; 12];
        wav.read_exact(&mut header).map_err(|_| STORAGE)?;
        if &header[..4] != b"RIFF" || &header[8..] != b"WAVE" {
            return Err(STORAGE);
        }
        let offset = progress.audio.len() * BLOCK;
        if offset < size {
            wav.seek(std::io::SeekFrom::Start(offset as u64))
                .map_err(|_| STORAGE)?;
            let estimate = (size - offset) + size.div_ceil(BLOCK) * 620 + total as usize + 2048;
            self.call(post, "reserve", json!({"name":id,"amount":estimate}))?;
            for start in (offset..size).step_by(BLOCK) {
                let mut data = vec![0; BLOCK.min(size - start)];
                wav.read_exact(&mut data).map_err(|_| STORAGE)?;
                let tag = seal.tag(&data);
                let value = encode(seal.encrypt(&format!("{device}/audio/{tag}"), &data)?);
                self.call(post, "chunk", json!({"name":tag,"value":value}))?;
                progress.audio.push(tag);
                checkpoint(&progress)?;
            }
        }
        if !regular(&folder.join("captured"))
            || path.metadata().and_then(|m| m.modified()).ok() != Some(modified)
        {
            return Ok(());
        }
        let note = Note {
            id: id.clone(),
            date: date - REFERENCE,
            audio: progress.audio.clone(),
            size,
            texts,
        };
        let clear = serde_json::to_vec(&note).map_err(|_| BAD)?;
        if clear.len() > 610000 {
            return Err(LARGE);
        }
        let version = seal.tag(&clear);
        if progress.revision != version {
            let value = encode(seal.encrypt(&format!("{device}/note/{id}/{version}"), &clear)?);
            self.call(
                post,
                "put",
                json!({"name":id,"version":version,"value":value}),
            )?;
            progress.revision = version;
            checkpoint(&progress)?;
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
