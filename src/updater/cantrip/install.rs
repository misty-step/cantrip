use super::feed::Package;
use crate::desktop::background_process::command;
use color_eyre::eyre::{Result, WrapErr, ensure, eyre};
use std::ffi::CString;
use std::fs;
use std::os::unix::{ffi::OsStrExt, fs::MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub(super) struct Staged {
    _dir: tempfile::TempDir,
    target: PathBuf,
    replacement: PathBuf,
    identity: (u64, u64),
}

fn identity(path: &Path) -> Result<(u64, u64)> {
    let m = fs::symlink_metadata(path)?;
    Ok((m.dev(), m.ino()))
}

fn target() -> Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    #[cfg(target_os = "linux")]
    let target = {
        ensure!(
            exe.file_name().is_some_and(|s| s == "cantrip"),
            "Not a Cantrip installation"
        );
        exe
    };
    #[cfg(target_os = "macos")]
    let target = {
        let app = exe
            .ancestors()
            .nth(3)
            .ok_or_else(|| eyre!("Expected Cantrip.app"))?;
        ensure!(
            app.ends_with("Cantrip.app")
                && app.join("Contents/MacOS/Cantrip") == exe
                && !app
                    .components()
                    .any(|c| c.as_os_str() == "AppTranslocation"),
            "Install Cantrip.app before updating"
        );
        app.to_owned()
    };
    let uid = unsafe { libc::geteuid() };
    let owned = fs::metadata(&target)?;
    let parent = fs::metadata(
        target
            .parent()
            .ok_or_else(|| eyre!("Missing installation directory"))?,
    )?;
    ensure!(
        uid != 0 && owned.uid() == uid && owned.mode() & 0o022 == 0 && parent.mode() & 0o002 == 0,
        "Cantrip needs a user-owned installation in a protected directory; no privilege escalation"
    );
    Ok(target)
}

pub(super) fn stage(package: &Package, canceled: &AtomicBool) -> Result<Staged> {
    let target = target()?;
    let identity = identity(&target)?;
    let dir = tempfile::Builder::new()
        .prefix(".cantrip-update-")
        .tempdir_in(target.parent().unwrap())?;
    let archive = dir.path().join("archive");
    crate::net::download(
        &crate::net::Download {
            url: &package.url,
            user_agent: "Cantrip-Updater",
            size: Some(package.size),
            canceled: Some(canceled),
        },
        &archive,
        |_| {},
    )?;
    let replacement = verify_and_unpack(&archive, package)?;
    Ok(Staged {
        _dir: dir,
        target,
        replacement,
        identity,
    })
}

fn verify_and_unpack(archive: &Path, package: &Package) -> Result<PathBuf> {
    ensure!(
        fs::metadata(archive)?.len() == package.size
            && crate::transcription::models::sha256_hex(archive, None)? == package.sha256,
        "Cantrip archive SHA-256 or length mismatch"
    );
    unpack(archive, &package.version)
}

#[cfg(target_os = "linux")]
fn unpack(archive: &Path, _version: &str) -> Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let out = archive.with_file_name("cantrip");
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(fs::File::open(archive)?));
    for entry in tar.entries()? {
        let mut entry = entry?;
        if entry.path_bytes().as_ref() != b"cantrip" {
            continue;
        }
        ensure!(
            entry.header().entry_type().is_file()
                && (1..=1024 * 1024 * 1024).contains(&entry.size()),
            "Invalid executable in update"
        );
        let mut file = fs::File::create_new(&out)?;
        let copied = std::io::copy(&mut entry, &mut file)?;
        ensure!(copied == entry.size(), "Truncated executable");
        file.set_permissions(fs::Permissions::from_mode(0o755))?;
        file.sync_all()?;
    }
    ensure!(out.is_file(), "No Cantrip executable in update");
    Ok(out)
}

#[cfg(target_os = "macos")]
fn unpack(archive: &Path, version: &str) -> Result<PathBuf> {
    let dir = archive.parent().unwrap();
    ensure!(
        command("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(archive)
            .arg(dir)
            .output()?
            .status
            .success(),
        "Could not unpack Cantrip.app"
    );
    let app = dir.join("Cantrip.app");
    let plist = app.join("Contents/Info.plist");
    let info = command("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw"])
        .arg(plist)
        .output()?;
    ensure!(
        info.status.success() && String::from_utf8_lossy(&info.stdout).trim() == version,
        "Unexpected Cantrip.app version"
    );
    let team = command("/usr/bin/codesign")
        .args(["-dv", "--verbose=4"])
        .arg(target()?)
        .output()?;
    let detail = String::from_utf8_lossy(&team.stderr);
    let id = detail
        .lines()
        .find_map(|s| s.strip_prefix("TeamIdentifier="))
        .filter(|s| s.len() == 10 && s.bytes().all(|c| c.is_ascii_alphanumeric()))
        .ok_or_else(|| eyre!("Install the Developer ID signed Cantrip.app first"))?;
    let requirement = format!(
        r#"identifier "io.mistystep.cantrip" and anchor apple generic and certificate leaf[subject.OU] = "{id}" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and notarized"#
    );
    ensure!(
        crate::codesign::verify(&app, &requirement).is_ok(),
        "Invalid Cantrip Developer ID or notarization"
    );
    ensure!(
        command("/usr/sbin/spctl")
            .args(["--assess", "--type", "execute"])
            .arg(&app)
            .output()?
            .status
            .success(),
        "Gatekeeper refused Cantrip.app"
    );
    Ok(app)
}

fn exchange(a: &Path, b: &Path) -> Result<()> {
    let a = CString::new(a.as_os_str().as_bytes())?;
    let b = CString::new(b.as_os_str().as_bytes())?;
    // SAFETY: NUL terminated paths live across the syscall. Both are on
    // the same volume; neither path disappears, even on failure.
    #[cfg(target_os = "linux")]
    let status = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    #[cfg(target_os = "macos")]
    let status = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) };
    if status != 0 {
        return Err(std::io::Error::last_os_error()).wrap_err("Cantrip atomic swap failed");
    }
    Ok(())
}

impl Staged {
    pub(super) fn activate(&self, restart: bool) -> Result<()> {
        self.commit(|| {
            if restart {
                relaunch(&self.target)
            } else {
                Ok(())
            }
        })
    }

    fn commit(&self, handoff: impl FnOnce() -> Result<()>) -> Result<()> {
        ensure!(
            identity(&self.target)? == self.identity,
            "Installation changed during update"
        );
        exchange(&self.target, &self.replacement)?;
        if let Err(error) = handoff() {
            exchange(&self.target, &self.replacement).wrap_err("Cantrip rollback failed")?;
            return Err(error).wrap_err("Restart failed; restored previous installation");
        }
        Ok(())
    }
}

fn relaunch(target: &Path) -> Result<()> {
    use std::process::Stdio;
    #[cfg(target_os = "linux")]
    if crate::linux::service::supervised() {
        return crate::linux::service::schedule_restart();
    }
    #[cfg(target_os = "linux")]
    let start = r#"exec "$2" app --hidden"#;
    #[cfg(target_os = "macos")]
    let start = r#"exec /usr/bin/open "$2" --args app --hidden"#;
    command("/bin/sh")
        .arg("-c")
        .arg(format!(
            r#"while kill -0 "$1" 2>/dev/null; do /bin/sleep 0.2; done; {start}"#
        ))
        .arg("cantrip-restart")
        .arg(std::process::id().to_string())
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_handoff_rolls_back_then_retry_exchanges_once() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("old");
        let replacement = dir.path().join("new");
        fs::write(&target, b"old").unwrap();
        fs::write(&replacement, b"new").unwrap();
        let staged = Staged {
            identity: identity(&target).unwrap(),
            target,
            replacement,
            _dir: dir,
        };
        assert!(staged.commit(|| Err(eyre!("handoff failed"))).is_err());
        assert_eq!(fs::read(&staged.target).unwrap(), b"old");
        staged.activate(false).unwrap();
        assert_eq!(fs::read(&staged.target).unwrap(), b"new");
        assert!(staged.activate(false).is_err());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn wrong_digest_never_extracts_then_verified_retry_succeeds() {
        use flate2::{Compression, write::GzEncoder};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("archive");
        let mut tar = tar::Builder::new(GzEncoder::new(
            fs::File::create(&path).unwrap(),
            Compression::fast(),
        ));
        let mut header = tar::Header::new_gnu();
        header.set_size(3);
        tar.append_data(&mut header, "cantrip", &b"new"[..])
            .unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let mut package = Package {
            url: String::new(),
            version: "0.3.1".into(),
            size: fs::metadata(&path).unwrap().len(),
            sha256: "0".repeat(64),
        };
        assert!(verify_and_unpack(&path, &package).is_err());
        assert!(!dir.path().join("cantrip").exists());
        package.sha256 = crate::transcription::models::sha256_hex(&path, None).unwrap();
        assert_eq!(
            fs::read(verify_and_unpack(&path, &package).unwrap()).unwrap(),
            b"new"
        );
    }
}
