//! Owner-only, reboot-durable private storage (never a purgeable temp dir) and
//! durable file helpers. Dictation items live here; meetings keep their own
//! subtree and state under [`Staging::meetings_dir`].

use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Write `bytes` to `path` durably, replacing it: temp file in the same dir,
/// fsync, rename, fsync dir. Only for Cantrip's private files.
pub fn durable_replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(".{name}.{}.tmp", unique_suffix()));
    let result = (|| {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&tmp, path)?;
        fsync_dir(dir)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// fsync a directory.
pub fn fsync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

/// Create `path` (and parents) with mode 0700; tighten an existing one.
pub fn ensure_private_dir(path: &Path) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

/// Process-unique suffix for private file names.
pub fn unique_suffix() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    format!(
        "{}-{nanos:x}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}

fn validate_id(id: &str) -> io::Result<()> {
    if id.is_empty()
        || id.len() > 235
        || id.starts_with('.')
        || id.contains('/')
        || id.chars().any(char::is_control)
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid take id",
        ));
    }
    Ok(())
}

/// Lifecycle of one staged dictation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DictationState {
    /// Audio is being captured (found at launch → Interrupted).
    Recording,
    /// Stopped and waiting for transcription / delivery.
    Processing,
    /// Transcription failed, returned nothing, or local recognition refused.
    Failed {
        reason: String,
    },
    /// Even the clipboard write failed.
    NotDelivered,
    /// The app stopped mid-take or mid-processing.
    Interrupted,
    Delivered,
    Cancelled,
}

impl DictationState {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Recording => "recording",
            Self::Processing => "processing",
            Self::Failed { .. } => "failed",
            Self::NotDelivered => "not delivered",
            Self::Delivered => "delivered",
            Self::Interrupted => "interrupted",
            Self::Cancelled => "cancelled",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictationItem {
    pub id: String,
    /// Unix seconds at take start.
    pub started_unix: u64,
    pub state: DictationState,
    #[serde(default)]
    pub incident: bool,
    #[serde(default)]
    pub chunks: Vec<crate::chunker::AcceptedChunk>,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub output: String,
    #[serde(default)]
    pub output_model: String,
}

/// Take metadata and meeting staging, plus the private WAV tape directory.
#[derive(Clone, Debug)]
pub struct Staging {
    root: PathBuf,
    takes: PathBuf,
    imported: Option<(String, PathBuf)>,
    revision: std::sync::Arc<AtomicU64>,
}

impl Staging {
    /// Open (creating owner-only) the staging root. Items found in
    /// `Recording`/`Processing` become `Interrupted`.
    pub fn open(root: &Path) -> io::Result<Staging> {
        let takes = if root == Self::default_root() {
            root.with_file_name("takes")
        } else {
            root.join("takes")
        };
        Self::open_dirs(root, takes)
    }

    pub fn new(root: impl AsRef<Path>) -> io::Result<Self> {
        Self::open(root.as_ref())
    }

    pub fn open_default() -> io::Result<Self> {
        Self::open(&Self::default_root())
    }

    fn open_dirs(root: &Path, takes: PathBuf) -> io::Result<Self> {
        ensure_private_dir(root)?;
        ensure_private_dir(&takes)?;
        let staging = Self {
            root: root.to_owned(),
            takes,
            imported: None,
            revision: Default::default(),
        };
        ensure_private_dir(&staging.root.join("dictations"))?;
        ensure_private_dir(&staging.meetings_dir())?;
        fsync_dir(root)?;
        fsync_dir(staging.private_root())?;
        if let Some(parent) = staging
            .private_root()
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            fsync_dir(parent)?;
        }
        staging.index_existing_wavs()?;
        for entry in staging.list_takes() {
            let Ok(_lease) = staging.lock_take(&entry.id) else {
                continue;
            };
            let item = staging.read_item(&entry.id)?;
            let audio = staging.dictation_audio(&item.id);
            let legacy = staging.item_path(&item.id).with_file_name("audio.wav");
            if legacy.is_file() && !audio.exists() {
                fs::set_permissions(&legacy, fs::Permissions::from_mode(0o600))?;
                fs::rename(&legacy, &audio)?;
                fsync_dir(&staging.takes)?;
                fsync_dir(legacy.parent().unwrap())?;
            }
            if matches!(
                item.state,
                DictationState::Recording | DictationState::Processing
            ) {
                // Older versions could die before their recorder created a file.
                if !audio.exists() {
                    durable_replace(&audio, &crate::wav::tape_header(0)?)?;
                }
                let state = match crate::wav::repair_tape(&audio) {
                    Ok(()) => DictationState::Interrupted,
                    Err(_) => DictationState::Failed {
                        reason: "Cannot read interrupted tape".into(),
                    },
                };
                staging.set_dictation_state(&item.id, state)?;
            }
        }
        Ok(staging)
    }

    /// Adopt older flat WAV archives without opening the recording for write.
    fn index_existing_wavs(&self) -> io::Result<()> {
        let metadata_dir = self.root.join("dictations");
        for entry in fs::read_dir(&self.takes)? {
            let entry = entry?;
            let path = entry.path();
            if !entry.file_type()?.is_file() || path.extension().is_none_or(|ext| ext != "wav") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if validate_id(id).is_err() || self.item_path(id).exists() {
                continue;
            }
            if crate::chunker::Tape::open(&path).is_err() {
                continue;
            }
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(metadata_dir.join(id))?;
            let Ok(_lease) = self.lock_take(id) else {
                continue;
            };
            if self.item_path(id).exists() {
                continue;
            }
            let started = entry
                .metadata()?
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            self.write_item(&DictationItem {
                id: id.to_owned(),
                started_unix: started,
                state: DictationState::Interrupted,
                incident: false,
                chunks: vec![],
                model: String::new(),
                output: String::new(),
                output_model: String::new(),
            })?;
            fsync_dir(&metadata_dir)?;
        }
        Ok(())
    }

    /// Default per-user root: `$XDG_DATA_HOME/cantrip/v2` (Linux),
    /// `~/Library/Application Support/Cantrip/v2` (macOS).
    pub fn default_root() -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| "/".into());
        if cfg!(target_os = "macos") {
            let support = home.join("Library/Application Support");
            let legacy = support.join("Cantrip");
            let current = support.join("cantrip");
            if legacy.is_dir() && !current.is_dir() {
                legacy.join("v2")
            } else {
                current.join("v2")
            }
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(".local/share"))
                .join("cantrip/v2")
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn append_attempt(
        &self,
        id: &str,
        provider: &str,
        model: &str,
        raw: &str,
        start: std::time::Instant,
        error: Option<&str>,
        stage: &str,
    ) -> io::Result<()> {
        self.append_artifact(
            id,
            "transcripts",
            &serde_json::json!({
                "attempt_id":unique_suffix(),
                "timestamp":crate::meeting::time::now_unix(),
                "provider":provider,
                "model":model,
                "raw_text":raw,
                "latency_ms": start.elapsed().as_millis() as u64,
                "stage":stage,
                "status": if error.is_none() {"ok"} else {"failed"},
                "error":error,
            }),
        )
    }
    pub fn append_artifact(
        &self,
        id: &str,
        kind: &str,
        entry: &serde_json::Value,
    ) -> io::Result<()> {
        validate_id(id)?;
        if !matches!(kind, "transcripts" | "postproc") {
            return Err(io::Error::other("invalid artifact type"));
        }
        let path = self
            .dictation_audio(id)
            .with_extension(format!("{kind}.jsonl"));
        Self::append_line(&path, entry)?;
        if let Some((_, source)) = self.imported.as_ref().filter(|(k, _)| k == id) {
            Self::append_line(&source.with_extension(format!("{kind}.jsonl")), entry)?;
        }
        Ok(())
    }
    fn append_line(path: &Path, entry: &serde_json::Value) -> io::Result<()> {
        let mut file = OpenOptions::new()
            .append(true)
            .custom_flags(libc::O_NOFOLLOW)
            .create(true)
            .mode(0o600)
            .open(path)?;
        file.lock()?;
        let mut line = serde_json::to_vec(entry)?;
        line.push(b'\n');
        file.write_all(&line)?;
        file.sync_all()?;
        fsync_dir(path.parent().unwrap())
    }

    /// Import external audio into the private archive. Managed WAVs keep their identity.
    pub fn resolve_wav(&mut self, source: &Path) -> io::Result<String> {
        let source = source.canonicalize()?;
        crate::chunker::Tape::open(&source)?;
        let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if self.dictation(stem).is_some() && self.dictation_audio(stem).canonicalize()? == source {
            return Ok(stem.into());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let id = Self::dictation_id(now);
        let (_, path, _lease) = self.create_leased(&id, now)?;
        let mut dest = File::options().write(true).open(path)?;
        io::copy(&mut File::open(&source)?, &mut dest)?;
        dest.sync_all()?;
        self.set_dictation_state(&id, DictationState::Interrupted)?;
        self.imported = Some((id.clone(), source));
        Ok(id)
    }
    pub fn duration_secs(&self, id: &str) -> u64 {
        crate::chunker::Tape::open(&self.dictation_audio(id))
            .map(|t| t.samples / 16000)
            .unwrap_or_default()
    }
    pub fn private_root(&self) -> &Path {
        self.takes.parent().unwrap_or(&self.root)
    }
    pub fn meetings_dir(&self) -> PathBuf {
        self.root.join("meetings")
    }

    /// Create a new dictation item in `Recording`; returns (item, wav path).
    pub fn new_dictation(&self, started_unix: u64) -> io::Result<(DictationItem, PathBuf)> {
        self.create_dictation(&Self::dictation_id(started_unix), started_unix)
    }

    /// A fresh dictation id (no I/O), for [`Staging::create_dictation`].
    pub fn dictation_id(started_unix: u64) -> String {
        format!("d{started_unix}-{}", unique_suffix())
    }

    /// Durably create the item `id` (state `Recording`); the audio path.
    pub fn create_dictation(
        &self,
        id: &str,
        started_unix: u64,
    ) -> io::Result<(DictationItem, PathBuf)> {
        let (item, path, _lease) = self.create_leased(id, started_unix)?;
        Ok((item, path))
    }
    pub(crate) fn create_leased(
        &self,
        id: &str,
        started_unix: u64,
    ) -> io::Result<(DictationItem, PathBuf, File)> {
        validate_id(id)?;
        let dir = self.root.join("dictations").join(id);
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let lease = self.lock_take(id)?;
        let item = DictationItem {
            id: id.into(),
            started_unix,
            state: DictationState::Recording,
            incident: false,
            chunks: Vec::new(),
            model: String::new(),
            output: String::new(),
            output_model: String::new(),
        };
        let audio = self.dictation_audio(id);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&audio)?;
        file.write_all(&crate::wav::tape_header(0)?)?;
        for kind in ["transcripts", "postproc"] {
            File::options()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(audio.with_extension(format!("{kind}.jsonl")))?
                .sync_all()?;
        }
        file.sync_all()?;
        fsync_dir(&self.takes)?;
        self.write_item(&item)?;
        fsync_dir(&self.root.join("dictations"))?;
        Ok((item, audio, lease))
    }

    pub fn dictation_audio(&self, id: &str) -> PathBuf {
        self.takes.join(format!("{id}.wav"))
    }

    pub fn lock_take(&self, id: &str) -> io::Result<File> {
        validate_id(id)?;
        let lock = File::open(self.root.join("dictations").join(id))?;
        lock.try_lock().map_err(io::Error::from)?;
        Ok(lock)
    }

    pub fn mark_incident(&self, id: &str) -> io::Result<()> {
        let mut item = self.read_item(id)?;
        if !item.incident {
            item.incident = true;
            self.write_item(&item)?
        }
        Ok(())
    }

    pub(crate) fn begin_processing(&self, id: &str) -> io::Result<DictationItem> {
        let mut item = self.read_item(id)?;
        item.incident |= matches!(
            item.state,
            DictationState::Interrupted
                | DictationState::Cancelled
                | DictationState::Failed { .. }
                | DictationState::NotDelivered
        );
        if matches!(item.state, DictationState::Delivered) {
            item.chunks.clear();
        }
        item.state = DictationState::Processing;
        self.write_item(&item)?;
        Ok(item)
    }

    /// Durably record a new state.
    pub fn set_dictation_state(&self, id: &str, state: DictationState) -> io::Result<()> {
        let mut item = self.read_item(id)?;
        item.incident |= !matches!(
            state,
            DictationState::Delivered | DictationState::Recording | DictationState::Processing
        );
        item.state = state;
        self.write_item(&item)
    }

    /// The item, if it exists and is readable.
    pub fn dictation(&self, id: &str) -> Option<DictationItem> {
        self.read_item(id).ok()
    }

    /// Items needing recovery (Failed, NotDelivered, Interrupted), newest first.
    pub fn recoverable_dictations(&self) -> Vec<DictationItem> {
        let mut items: Vec<_> = self
            .list_takes()
            .into_iter()
            .filter(|i| {
                matches!(
                    i.state,
                    DictationState::Failed { .. }
                        | DictationState::NotDelivered
                        | DictationState::Interrupted
                )
            })
            .collect();
        items.sort_by(|a, b| b.started_unix.cmp(&a.started_unix).then(b.id.cmp(&a.id)));
        items
    }

    fn item_path(&self, id: &str) -> PathBuf {
        self.root.join("dictations").join(id).join("item.json")
    }

    fn read_item(&self, id: &str) -> io::Result<DictationItem> {
        validate_id(id)?;
        let bytes = fs::read(self.item_path(id))?;
        let item: DictationItem = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        if item.id != id {
            return Err(io::Error::other("take identity mismatch"));
        }
        Ok(item)
    }

    pub(crate) fn write_item(&self, item: &DictationItem) -> io::Result<()> {
        let bytes = serde_json::to_vec(item).expect("item serialize");
        durable_replace(&self.item_path(&item.id), &bytes)?;
        self.revision.fetch_add(1, Ordering::Release);
        Ok(())
    }

    /// Every readable dictation item (unreadable ones are skipped, never deleted).
    pub fn list_takes(&self) -> Vec<DictationItem> {
        let Ok(rd) = fs::read_dir(self.root.join("dictations")) else {
            return Vec::new();
        };
        let mut items: Vec<_> = rd
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter_map(|id| self.read_item(&id).ok())
            .collect();
        items.sort_by(|a, b| b.started_unix.cmp(&a.started_unix).then(b.id.cmp(&a.id)));
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preexisting_flat_tape_keeps_its_identity_and_contents() {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let staging = Staging::new(dir.path()).unwrap();
        let id = "Take 2026-10-31_123000";
        let path = staging.dictation_audio(id);
        let original = crate::wav::encode_pcm16(&[100; 320], 16000);
        fs::write(&path, &original).unwrap();
        let before = path.metadata().unwrap();
        let mut staging = Staging::new(dir.path()).unwrap();
        assert_eq!(staging.resolve_wav(&path).unwrap(), id);
        assert_eq!(staging.list_takes().len(), 1);
        assert_eq!(path.metadata().unwrap().ino(), before.ino());
        assert_eq!(
            path.metadata().unwrap().modified().unwrap(),
            before.modified().unwrap()
        );
        assert_eq!(fs::read(path).unwrap(), original);
    }

    #[test]
    fn staging_is_owner_only_and_items_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("stage");
        let st = Staging::open(&root).unwrap();
        let mode = fs::metadata(&root).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
        let (item, wav) = st.new_dictation(100).unwrap();
        assert_eq!(wav, st.dictation_audio(&item.id));
        assert!(st.recoverable_dictations().is_empty());
        st.set_dictation_state(&item.id, DictationState::NotDelivered)
            .unwrap();
        assert_eq!(
            st.recoverable_dictations()[0].state,
            DictationState::NotDelivered
        );
        assert!(wav.exists());
    }

    #[test]
    fn takes_found_recording_at_launch_become_interrupted_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let st = Staging::open(dir.path()).unwrap();
        let (a, _) = st.new_dictation(10).unwrap();
        let (b, _) = st.new_dictation(20).unwrap();
        st.set_dictation_state(&b.id, DictationState::Processing)
            .unwrap();
        let st = Staging::open(dir.path()).unwrap();
        let items = st.recoverable_dictations();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, b.id);
        assert_eq!(items[1].id, a.id);
        assert!(items.iter().all(|i| i.state == DictationState::Interrupted));
    }

    #[test]
    fn durable_replace_leaves_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("f.json");
        durable_replace(&p, b"one").unwrap();
        durable_replace(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
