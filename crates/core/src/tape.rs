//! The write-ahead audio tape (intent/write-ahead-audio-tape.md).
//!
//! Every dictation's microphone audio goes to an owner-only WAV at
//! `<root>/<id>.wav` *before* recognition sees it, with a sidecar
//! `<root>/<id>.json` recording the take's state, accepted chunk text and
//! retention facts. The root is `${XDG_DATA_HOME:-~/.local/share}/cantrip/takes`
//! on Linux and `~/Library/Application Support/Cantrip/takes` on macOS.
//!
//! Nothing here deletes audio except two operations:
//! - [`TapeStore::delete`], the user's explicit, confirmed Delete of one take;
//! - [`TapeStore::expire`], rolling expiry, which only removes takes that were
//!   cleanly delivered, are at least [`RETENTION_DAYS`] old, and are either
//!   unprotected or acknowledged by the user.
//!
//! Stopping, cancelling, crashing, a failed or rejected transcript and an
//! accepted transcript all keep the WAV.

use crate::staging::{durable_replace, ensure_private_dir, fsync_dir, unique_suffix};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Minimum rolling retention window.
pub const RETENTION_DAYS: u64 = 30;
/// A take longer than this is protected from expiry until acknowledged.
pub const PROTECTED_DURATION_MS: u64 = 30_000;
const DAY_SECS: u64 = 86_400;
/// Size of the canonical PCM16 WAV header written by the recorders.
const WAV_HEADER_BYTES: u64 = 44;
/// 16 kHz mono PCM16.
const BYTES_PER_MS: u64 = 32;

/// Lifecycle of one take.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TakeState {
    /// Audio is being captured (found at launch → `Interrupted`).
    Recording,
    /// Stopped; recognition / delivery in progress (found at launch →
    /// `Interrupted`).
    Processing,
    /// Text was produced and handed to delivery; `outcome` is the delivery
    /// outcome (`Confirmed`, `CopiedOnly`, …, or `Copied` after a
    /// Re-Transcribe).
    Delivered { outcome: String },
    /// Recognition failed, was rejected by every available provider, or the
    /// local gate refused.
    Failed { reason: String },
    /// Text was produced but even the clipboard write failed.
    NotDelivered,
    /// The app stopped mid-take or mid-processing.
    Interrupted,
    /// Escape: delivery was cancelled; the tape is kept.
    Cancelled,
}

impl TakeState {
    /// Short status for the take list and the CLI.
    pub fn label(&self) -> String {
        match self {
            TakeState::Recording => "Recording".into(),
            TakeState::Processing => "Transcribing".into(),
            TakeState::Delivered { outcome } => {
                // `outcome` is the delivery outcome's debug name, e.g.
                // `Confirmed`, `Copied(FocusChanged)`, `Unconfirmed { tier: 1 }`,
                // or `Copied` after a Re-Transcribe.
                match outcome.as_str() {
                    "Confirmed" => "Delivered".into(),
                    "Copied" => "Re-transcribed (copied)".into(),
                    o if o.starts_with("Copied") => "Copied".into(),
                    o if o.contains("tier: 2") => "Posted — unconfirmed".into(),
                    o if o.starts_with("Unconfirmed") => "Sent — unconfirmed".into(),
                    _ => "Delivered".into(),
                }
            }
            TakeState::Failed { .. } => "Failed".into(),
            TakeState::NotDelivered => "Not delivered".into(),
            TakeState::Interrupted => "Interrupted".into(),
            TakeState::Cancelled => "Cancelled".into(),
        }
    }

    /// States the recovery row headlines (`⚠ Dictation 10:42 failed`).
    pub fn needs_recovery(&self) -> bool {
        matches!(
            self,
            TakeState::Failed { .. }
                | TakeState::NotDelivered
                | TakeState::Interrupted
                | TakeState::Cancelled
        )
    }
}

/// One accepted chunk: its source interval on the tape and its text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptedChunk {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// The sidecar record of one take.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Take {
    pub id: String,
    /// Unix seconds at take start.
    pub started_unix: u64,
    pub state: TakeState,
    /// Audio duration on the tape, refreshed when recording stops.
    #[serde(default)]
    pub duration_ms: u64,
    /// Any failure, warning, cancellation, interruption or alarm happened.
    #[serde(default)]
    pub incident: bool,
    /// The user acknowledged the take (only matters for protected takes).
    #[serde(default)]
    pub acknowledged: bool,
    /// The take's current transcript was delivered (or, after a
    /// Re-Transcribe, copied). Only delivered takes may expire.
    #[serde(default)]
    pub delivered: bool,
    /// Human name of the bound microphone, when known.
    #[serde(default)]
    pub microphone: Option<String>,
    /// Accepted chunks of the current transcript, in tape order.
    #[serde(default)]
    pub chunks: Vec<AcceptedChunk>,
}

impl Take {
    /// Protected from rolling expiry until acknowledged.
    pub fn protected(&self) -> bool {
        self.incident || self.duration_ms > PROTECTED_DURATION_MS
    }

    /// Whether rolling expiry may remove this take at `now_unix`.
    pub fn expirable(&self, now_unix: u64) -> bool {
        matches!(self.state, TakeState::Delivered { .. })
            && self.delivered
            && now_unix.saturating_sub(self.started_unix) >= RETENTION_DAYS * DAY_SECS
            && (!self.protected() || self.acknowledged)
    }

    /// End of the accepted prefix of the tape.
    pub fn stitched_ms(&self) -> u64 {
        self.chunks.last().map(|c| c.end_ms).unwrap_or(0)
    }
}

/// True for ids Cantrip generates (`d<unix>-<pid>-<hex>-<n>`): ASCII
/// alphanumerics and `-` only, so an id can never address another path.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 96 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn bad_id(id: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("not a take id: {id:?}"),
    )
}

/// Owner-only take directory.
#[derive(Clone, Debug)]
pub struct TapeStore {
    root: PathBuf,
    /// Serializes read-modify-write of sidecars within this process.
    guard: Arc<Mutex<()>>,
    /// Bumped on every change made through this store (cache key).
    changes: Arc<AtomicU64>,
}

/// Proof that this process is the only one recording into the tape
/// directory (an exclusive `flock` on `<root>/.owner.lock`, released when
/// dropped or when the process dies).
#[derive(Debug)]
pub struct OwnerLock {
    _file: File,
}

impl TapeStore {
    /// Open (creating owner-only) the tape directory. Changes nothing.
    pub fn open(root: &Path) -> io::Result<TapeStore> {
        ensure_private_dir(root)?;
        Ok(TapeStore {
            root: root.to_path_buf(),
            guard: Arc::new(Mutex::new(())),
            changes: Arc::new(AtomicU64::new(0)),
        })
    }

    /// Become the directory's owner if no other process (a running Cantrip)
    /// is; `None` when one is.
    pub fn claim(&self) -> io::Result<Option<OwnerLock>> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(self.root.join(".owner.lock"))?;
        // SAFETY: flock on a descriptor we own.
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc == 0 {
            return Ok(Some(OwnerLock { _file: file }));
        }
        let e = io::Error::last_os_error();
        if e.kind() == io::ErrorKind::WouldBlock {
            Ok(None)
        } else {
            Err(e)
        }
    }

    /// As the owner: takes left `Recording`/`Processing` by a process that
    /// died become `Interrupted` (an incident), with their duration read from
    /// the WAV left on disk. Returns their ids.
    pub fn recover_interrupted(&self, _owner: &OwnerLock) -> io::Result<Vec<String>> {
        let mut ids = Vec::new();
        for take in self.list() {
            if matches!(take.state, TakeState::Recording | TakeState::Processing) {
                let ms = self.audio_ms(&take.id);
                let _ = self.seal(&take.id);
                self.update(&take.id, |t| {
                    t.state = TakeState::Interrupted;
                    t.incident = true;
                    t.delivered = false;
                    t.duration_ms = ms;
                })?;
                ids.push(take.id);
            }
        }
        Ok(ids)
    }

    /// As the owner: adopt dictations left in the pre-tape staging layout
    /// (`<staging>/dictations/<id>/{audio.wav,item.json}`) by moving each WAV
    /// onto the tape (a rename, never a copy-and-delete) as a take that needs
    /// recovery. Returns the adopted ids.
    pub fn adopt_legacy(&self, _owner: &OwnerLock, staging_root: &Path) -> Vec<String> {
        let dir = staging_root.join("dictations");
        let Ok(rd) = fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut adopted = Vec::new();
        for entry in rd.flatten() {
            let item_dir = entry.path();
            let Ok(bytes) = fs::read(item_dir.join("item.json")) else {
                continue;
            };
            let Ok(item) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                continue;
            };
            let (Some(id), Some(started)) = (item["id"].as_str(), item["started_unix"].as_u64())
            else {
                continue;
            };
            let audio = item_dir.join("audio.wav");
            if !valid_id(id) || !audio.is_file() || self.audio_path(id).exists() {
                continue;
            }
            let state = match &item["state"] {
                serde_json::Value::String(s) if s == "NotDelivered" => TakeState::NotDelivered,
                serde_json::Value::Object(o) if o.contains_key("Failed") => TakeState::Failed {
                    reason: o["Failed"]["reason"]
                        .as_str()
                        .unwrap_or("failed")
                        .to_string(),
                },
                _ => TakeState::Interrupted,
            };
            if fs::rename(&audio, self.audio_path(id)).is_err() {
                continue;
            }
            let _ = self.seal(id);
            let take = Take {
                id: id.to_string(),
                started_unix: started,
                state,
                duration_ms: self.audio_ms(id),
                incident: true,
                acknowledged: false,
                delivered: false,
                microphone: None,
                chunks: Vec::new(),
            };
            if self.write(&take).is_ok() {
                let _ = fs::remove_file(item_dir.join("item.json"));
                let _ = fs::remove_dir(&item_dir);
                adopted.push(id.to_string());
            }
        }
        let _ = fsync_dir(&self.root);
        adopted
    }

    /// `${XDG_DATA_HOME:-~/.local/share}/cantrip/takes` (Linux),
    /// `~/Library/Application Support/Cantrip/takes` (macOS).
    pub fn default_root() -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| "/".into());
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Cantrip/takes")
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(".local/share"))
                .join("cantrip/takes")
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A fresh take id (no I/O).
    pub fn new_id(started_unix: u64) -> String {
        format!("d{started_unix}-{}", unique_suffix())
    }

    /// The take's WAV path.
    pub fn audio_path(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.wav"))
    }

    fn sidecar(&self, id: &str) -> PathBuf {
        self.root.join(format!("{id}.json"))
    }

    /// Durably create take `id` in `Recording` and its owner-only (0600) WAV
    /// file, before the recorder opens it; returns the WAV path.
    pub fn create(
        &self,
        id: &str,
        started_unix: u64,
        microphone: Option<String>,
    ) -> io::Result<PathBuf> {
        if !valid_id(id) {
            return Err(bad_id(id));
        }
        let wav = self.audio_path(id);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&wav)?;
        let take = Take {
            id: id.to_string(),
            started_unix,
            state: TakeState::Recording,
            duration_ms: 0,
            incident: false,
            acknowledged: false,
            delivered: false,
            microphone,
            chunks: Vec::new(),
        };
        if let Err(e) = self.write(&take) {
            let _ = fs::remove_file(&wav);
            return Err(e);
        }
        fsync_dir(&self.root)?;
        Ok(wav)
    }

    /// The take, if it exists and its sidecar is readable.
    pub fn get(&self, id: &str) -> Option<Take> {
        if !valid_id(id) {
            return None;
        }
        let bytes = fs::read(self.sidecar(id)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// Durably apply `f` to the take's record (atomic with respect to other
    /// updates in this process).
    pub fn update(&self, id: &str, f: impl FnOnce(&mut Take)) -> io::Result<Take> {
        let _g = self.guard.lock().unwrap_or_else(|e| e.into_inner());
        let mut take = self
            .get(id)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no such take"))?;
        f(&mut take);
        self.write(&take)?;
        Ok(take)
    }

    /// Changes made through this store so far (with the directory's mtime,
    /// a cache key: other processes' changes show in the mtime).
    pub fn changes(&self) -> u64 {
        self.changes.load(Ordering::SeqCst)
    }

    fn write(&self, take: &Take) -> io::Result<()> {
        if !valid_id(&take.id) {
            return Err(bad_id(&take.id));
        }
        // Bumped before and after the rename: a reader between the two sees
        // a key that is already stale once the rename has landed.
        self.changes.fetch_add(1, Ordering::SeqCst);
        let bytes = serde_json::to_vec_pretty(take).expect("take serialize");
        let r = durable_replace(&self.sidecar(&take.id), &bytes);
        self.changes.fetch_add(1, Ordering::SeqCst);
        r
    }

    /// After recording stops: re-assert owner-only (0600) on the take's WAV,
    /// whatever a recorder did, and flush its audio to disk.
    pub fn seal(&self, id: &str) -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let path = self.audio_path(id);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        File::open(&path)?.sync_all()
    }

    /// Audio milliseconds currently on the take's tape (from the file size,
    /// so an unfinalized header after a crash still counts).
    pub fn audio_ms(&self, id: &str) -> u64 {
        fs::metadata(self.audio_path(id))
            .map(|m| m.len().saturating_sub(WAV_HEADER_BYTES) / BYTES_PER_MS)
            .unwrap_or(0)
    }

    /// Every retained take, newest first (unreadable sidecars are skipped,
    /// never deleted).
    pub fn list(&self) -> Vec<Take> {
        let Ok(rd) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut takes: Vec<Take> = rd
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
            .filter_map(|id| self.get(&id))
            .collect();
        takes.sort_by(|a, b| {
            b.started_unix
                .cmp(&a.started_unix)
                .then_with(|| b.id.cmp(&a.id))
        });
        takes
    }

    /// The user's explicit, confirmed Delete of one take: its WAV and record.
    pub fn delete(&self, id: &str) -> io::Result<()> {
        if !valid_id(id) {
            return Err(bad_id(id));
        }
        self.changes.fetch_add(1, Ordering::SeqCst);
        for p in [self.audio_path(id), self.sidecar(id)] {
            match fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        self.changes.fetch_add(1, Ordering::SeqCst);
        fsync_dir(&self.root)
    }

    /// Remove a take that never received any audio (the microphone failed to
    /// start): nothing was captured, so nothing can be lost.
    pub fn discard_empty(&self, id: &str) -> io::Result<bool> {
        if self.audio_ms(id) > 0 {
            return Ok(false);
        }
        self.delete(id).map(|()| true)
    }

    /// Rolling expiry: remove every take [`Take::expirable`] at `now_unix`;
    /// returns the ids removed.
    pub fn expire(&self, now_unix: u64) -> Vec<String> {
        self.list()
            .into_iter()
            .filter(|t| t.expirable(now_unix))
            .filter(|t| self.delete(&t.id).is_ok())
            .map(|t| t.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn store() -> (tempfile::TempDir, TapeStore) {
        let dir = tempfile::tempdir().unwrap();
        let s = TapeStore::open(&dir.path().join("takes")).unwrap();
        (dir, s)
    }

    fn write_audio(s: &TapeStore, id: &str, ms: u64) {
        let samples = vec![1000i16; (ms * 16) as usize];
        fs::write(s.audio_path(id), crate::wav::encode_pcm16(&samples, 16_000)).unwrap();
    }

    #[test]
    fn wav_and_dir_are_owner_only_at_the_documented_path() {
        let (_d, s) = store();
        let wav = s.create("d1-a", 1, None).unwrap();
        assert_eq!(wav, s.root().join("d1-a.wav"));
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(s.root()), 0o700);
        assert_eq!(mode(&wav), 0o600);
        assert_eq!(s.get("d1-a").unwrap().state, TakeState::Recording);
    }

    #[test]
    fn status_labels_stay_short() {
        let d = |o: &str| TakeState::Delivered { outcome: o.into() }.label();
        assert_eq!(d("Confirmed"), "Delivered");
        assert_eq!(d("Copied(FocusChanged)"), "Copied");
        assert_eq!(d("Copied"), "Re-transcribed (copied)");
        assert_eq!(d("Unconfirmed { tier: 1 }"), "Sent — unconfirmed");
        assert_eq!(d("Unconfirmed { tier: 2 }"), "Posted — unconfirmed");
    }

    #[test]
    fn ids_cannot_address_other_paths() {
        let (_d, s) = store();
        for id in ["", "../x", "a/b", "a.b", "a b"] {
            assert!(s.create(id, 1, None).is_err(), "{id:?}");
            assert!(s.get(id).is_none());
            assert!(s.delete(id).is_err());
        }
    }

    #[test]
    fn interrupted_takes_keep_their_audio_and_duration() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("takes");
        let s = TapeStore::open(&root).unwrap();
        s.create("d1-a", 1, None).unwrap();
        write_audio(&s, "d1-a", 2000);
        // Opening (the CLI next to a running app) changes nothing.
        let s = TapeStore::open(&root).unwrap();
        assert_eq!(s.get("d1-a").unwrap().state, TakeState::Recording);
        let owner = s.claim().unwrap().expect("no other owner");
        assert!(s.claim().unwrap().is_none(), "one owner at a time");
        assert_eq!(s.recover_interrupted(&owner).unwrap(), ["d1-a"]);
        let t = s.get("d1-a").unwrap();
        assert_eq!(t.state, TakeState::Interrupted);
        assert!(t.incident);
        assert_eq!(t.duration_ms, 2000);
        assert!(s.audio_path("d1-a").exists());
    }

    #[test]
    fn list_is_newest_first_and_delete_is_explicit() {
        let (_d, s) = store();
        s.create("d1-a", 1, None).unwrap();
        s.create("d2-b", 2, None).unwrap();
        let ids: Vec<_> = s.list().into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["d2-b", "d1-a"]);
        s.delete("d2-b").unwrap();
        assert!(!s.audio_path("d2-b").exists());
        assert_eq!(s.list().len(), 1);
    }

    fn delivered(s: &TapeStore, id: &str, ms: u64, warned: bool) {
        s.create(id, 0, None).unwrap();
        write_audio(s, id, ms);
        s.update(id, |t| {
            t.duration_ms = ms;
            t.state = TakeState::Delivered {
                outcome: "Confirmed".into(),
            };
            t.delivered = true;
            t.incident = warned;
        })
        .unwrap();
    }

    #[test]
    fn only_clean_short_takes_expire_and_only_after_thirty_days() {
        let (_d, s) = store();
        delivered(&s, "d0-clean", 30_000, false);
        delivered(&s, "d0-long", 30_001, false);
        delivered(&s, "d0-warn", 1_000, true);
        s.create("d0-cancel", 0, None).unwrap();
        s.update("d0-cancel", |t| {
            t.state = TakeState::Cancelled;
            t.incident = true;
            t.acknowledged = true;
        })
        .unwrap();
        let day = 86_400;
        assert!(s.expire(29 * day + day - 1).is_empty());
        assert_eq!(s.expire(30 * day), ["d0-clean"]);
        // Protected takes stay until acknowledged; a cancelled take never
        // expires even when acknowledged (it was never delivered).
        assert!(s.expire(400 * day).is_empty());
        s.update("d0-long", |t| t.acknowledged = true).unwrap();
        assert_eq!(s.expire(400 * day), ["d0-long"]);
        s.update("d0-warn", |t| t.acknowledged = true).unwrap();
        assert_eq!(s.expire(400 * day), ["d0-warn"]);
        let left: Vec<_> = s.list().into_iter().map(|t| t.id).collect();
        assert_eq!(left, ["d0-cancel"]);
        assert!(s.audio_path("d0-cancel").exists());
    }

    #[test]
    fn legacy_staged_dictations_are_moved_onto_the_tape() {
        let (d, s) = store();
        let legacy = d.path().join("v2/dictations/d5-x");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(
            legacy.join("audio.wav"),
            crate::wav::encode_pcm16(&[7; 16_000], 16_000),
        )
        .unwrap();
        fs::write(
            legacy.join("item.json"),
            br#"{"id":"d5-x","started_unix":5,"state":{"Failed":{"reason":"r"}}}"#,
        )
        .unwrap();
        let owner = s.claim().unwrap().unwrap();
        assert_eq!(s.adopt_legacy(&owner, &d.path().join("v2")), ["d5-x"]);
        let t = s.get("d5-x").unwrap();
        assert_eq!(t.state, TakeState::Failed { reason: "r".into() });
        assert_eq!(t.duration_ms, 1000);
        assert!(!legacy.exists());
    }

    #[test]
    fn empty_takes_can_be_discarded_but_never_ones_with_audio() {
        let (_d, s) = store();
        s.create("d1-a", 1, None).unwrap();
        assert!(s.discard_empty("d1-a").unwrap());
        s.create("d1-b", 1, None).unwrap();
        write_audio(&s, "d1-b", 10);
        assert!(!s.discard_empty("d1-b").unwrap());
        assert!(s.audio_path("d1-b").exists());
    }
}
