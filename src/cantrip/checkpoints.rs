//! Successful local and cloud windows live next to the recording. The key
//! covers the precise request inputs (never secrets). Interrupted or changed
//! takes only reuse complete results with the same key and checksum.
use std::cell::RefCell;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

thread_local! {
    static TAKE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Set this on the inference/processing thread that owns the job. Workers
/// spawned within the scope receive an explicit snapshot via `current`.
pub fn with_dir<T>(dir: Option<&Path>, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<PathBuf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TAKE.set(self.0.take());
        }
    }
    let _restore = Restore(TAKE.replace(dir.map(Path::to_owned)));
    f()
}

pub(crate) fn current() -> Option<PathBuf> {
    TAKE.with_borrow(Clone::clone)
}

pub(super) struct Window {
    path: PathBuf,
    key: String,
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl Window {
    pub(super) fn new(
        dir: &Path,
        stage: &str,
        index: usize,
        request: impl Serialize,
        input: &[u8],
    ) -> Option<Self> {
        let key = hash(&serde_json::to_vec(&(1, stage, index, request, hash(input))).ok()?);
        let path = dir.join(format!("{stage}-{:05}-{key}.json", index + 1));
        Some(Self { path, key })
    }

    pub(super) fn read<T: DeserializeOwned>(&self) -> Option<T> {
        let data = std::fs::read(&self.path).ok()?;
        let (key, checksum, value): (String, String, serde_json::Value) =
            serde_json::from_slice(&data).ok()?;
        if key != self.key || hash(&serde_json::to_vec(&value).ok()?) != checksum {
            return None;
        }
        serde_json::from_value(value).ok()
    }

    pub(super) fn save(&self, output: &impl Serialize) {
        if let Err(error) = self.write(output) {
            super::archive::warn(&error);
        }
    }

    /// A rejected draft belongs to the private take. Use a distinct path
    /// that cannot be read as a successful checkpoint, even on resume.
    pub(super) fn reject(&self, model: &str, reason: &str, candidate: &str) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let file = self.path.with_extension(format!(
            "rejected-{}-{}-{}.json",
            crate::history::now_ms(),
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let draft = serde_json::json!({"accepted": false, "model": model, "reason": reason, "text": candidate});
        if let Err(error) = crate::durable::write_private(&file, draft.to_string().as_bytes()) {
            super::archive::warn(&error);
        }
    }

    fn write(&self, output: &impl Serialize) -> io::Result<()> {
        let value = serde_json::to_value(output)?;
        let checksum = hash(&serde_json::to_vec(&value)?);
        let data = serde_json::to_vec(&(&self.key, checksum, value))?;
        crate::durable::write_private(&self.path, &data)
    }
}

/// Explicit recovery only. A file supplied by a user must never redirect
/// a private transcript write outside Cantrip's archive.
pub(super) fn resume(
    file: &Path,
    language: Option<&str>,
    mut config: super::config::Config,
    provider: Option<super::config::TranscriptionProvider>,
    postproc: bool,
) -> color_eyre::eyre::Result<String> {
    let root = super::archive::root()?.canonicalize()?;
    let audio = file.canonicalize()?;
    let Some(dir) = audio.parent().filter(|dir| {
        dir.parent() == Some(root.as_path())
            && audio.file_name().is_some_and(|name| name == "audio.wav")
    }) else {
        color_eyre::eyre::bail!("--resume requires a Cantrip archive take's audio.wav");
    };
    let run = dir.join(format!(
        "resume-{}-{}",
        crate::history::now_ms(),
        std::process::id()
    ));
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(&run)?;
    crate::durable::sync_directory(dir)?;
    with_dir(Some(dir), || {
        let raw = super::transcribe::resume_audio(&audio, language, &config, provider)?;
        crate::durable::write_private(&run.join("raw.txt"), raw.as_bytes())?;
        if !postproc {
            return Ok(raw);
        }
        // Keep the original speech fingerprint, but use the requested
        // language when deciding whether the English tagger is eligible.
        if let Some(language) = language {
            config.transcription.language = language.to_owned();
        }
        let output = super::postproc::process(&raw, None, &config);
        crate::durable::write_private(&run.join("final.txt"), output.text.as_bytes())?;
        if let Some(reason) = output.fallback_reason {
            eprintln!("Cleanup fallback: {reason}");
        }
        Ok(output.text)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_truncated_modified_and_stale_checkpoints() {
        let dir = std::env::temp_dir().join(format!("cantrip-checkpoint-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let make =
            |model: &str, bytes: &[u8]| Window::new(&dir, "cleanup", 2, model, bytes).unwrap();
        let key = make("a", b"input");
        key.write(&"complete").unwrap();
        assert_eq!(key.read::<String>().as_deref(), Some("complete"));
        assert!(make("b", b"input").read::<String>().is_none());
        assert!(make("a", b"different").read::<String>().is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let bits = key.path.metadata().unwrap().permissions().mode();
            assert_eq!(bits & 0o077, 0);
        }
        let json = std::fs::read_to_string(&key.path).unwrap();
        std::fs::write(&key.path, json.replace("complete", "changed")).unwrap();
        assert!(key.read::<String>().is_none());
        std::fs::write(&key.path, "[").unwrap();
        assert!(key.read::<String>().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn scopes_restore_after_nested_work() {
        assert!(current().is_none());
        with_dir(Some(Path::new("a")), || {
            with_dir(None, || assert!(current().is_none()));
            assert_eq!(current().as_deref(), Some(Path::new("a")));
        });
        assert!(current().is_none());
    }
}
