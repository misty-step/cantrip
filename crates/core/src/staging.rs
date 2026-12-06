//! Owner-only, reboot-durable private storage (never a purgeable temp dir) and
//! durable file helpers. Meetings keep their subtree and state under
//! [`Staging::meetings_dir`]; dictation takes live on the tape.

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

/// The private data root for meetings: `<root>/meetings/…`. Dictation audio
/// lives on the write-ahead tape ([`crate::tape`]).
#[derive(Clone, Debug)]
pub struct Staging {
    root: PathBuf,
}

impl Staging {
    /// Open (creating owner-only) the staging root.
    pub fn open(root: &Path) -> io::Result<Staging> {
        ensure_private_dir(root)?;
        let staging = Staging {
            root: root.to_path_buf(),
        };
        ensure_private_dir(&staging.meetings_dir())?;
        Ok(staging)
    }

    /// Default per-user root: `$XDG_DATA_HOME/cantrip/v2` (Linux),
    /// `~/Library/Application Support/Cantrip/v2` (macOS).
    pub fn default_root() -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| "/".into());
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Cantrip/v2")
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

    pub fn meetings_dir(&self) -> PathBuf {
        self.root.join("meetings")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_is_owner_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("stage");
        Staging::open(&root).unwrap();
        let mode = fs::metadata(&root).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700);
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
