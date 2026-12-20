//! Own one login hook, never the user's cantrip.service. Only opt into
//! graphical-session.target if this desktop actually starts that target.
use super::{Path, PathBuf, Result, WrapErr, bail, fs, read};
use std::io::Write;
use std::process::Stdio;

const NAME: &str = "io.mistystep.cantrip-login.service";
const MARK: &str = "# X-Cantrip-Managed=true\n";

pub(super) struct Session {
    unit: PathBuf,
    link: PathBuf,
    run: fn(&[&str]) -> bool,
}

impl Session {
    pub(super) fn new(config: &Path) -> Self {
        let units = config.join("systemd/user");
        Self {
            unit: units.join(NAME),
            run: systemctl,
            link: units.join("graphical-session.target.wants").join(NAME),
        }
    }

    pub(super) fn enabled(&self) -> bool {
        fs::read_link(&self.link)
            .is_ok_and(|target| target == self.unit || target == Path::new("..").join(NAME))
    }

    pub(super) fn enable(&self, launcher: &Path) -> Result<()> {
        // The same restricted paths safe for unquoted portal commands
        // also exclude whitespace, specifiers, variable and line expansion.
        let Some(path) = launcher
            .to_str()
            .filter(|s| crate::linux::background::plain(s))
        else {
            bail!("use a quoted XDG launch command");
        };
        if self.link.symlink_metadata().is_ok()
            || !(self.run)(&["is-active", "--quiet", "graphical-session.target"])
        {
            bail!("no available graphical user target");
        }
        let contents = format!(
            "{MARK}[Unit]\nDescription=Cantrip dictation\nPartOf=graphical-session.target\n\n[Service]\nExecStart={path} service\nUMask=0077\n\n[Install]\nWantedBy=graphical-session.target\n"
        );
        fs::create_dir_all(self.unit.parent().unwrap())?;
        let mut file = fs::File::create_new(&self.unit)?;
        let install = || -> Result<()> {
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
            drop(file);
            // Create exactly one link, atomically, without replacing an
            // existing target or asking systemctl to follow other units.
            fs::create_dir_all(self.link.parent().unwrap())?;
            std::os::unix::fs::symlink(&self.unit, &self.link)?;
            Ok(())
        };
        if let Err(error) = install() {
            fs::remove_file(&self.unit)?;
            return Err(error);
        }
        // The link persists for next login even if the manager exits now.
        (self.run)(&["daemon-reload"]);
        Ok(())
    }

    pub(super) fn disable(&self) -> Result<()> {
        if !self.enabled() {
            return Ok(());
        }
        if !read(&self.unit)?.is_some_and(|text| text.starts_with(MARK)) {
            bail!(
                "The login service is not managed by Cantrip. Check systemctl --user status {NAME}"
            );
        }
        // Never stop the running app or remove other targets' links.
        fs::remove_file(&self.link).wrap_err("could not disable Cantrip at login")?;
        fs::remove_file(&self.unit)?;
        (self.run)(&["daemon-reload"]);
        Ok(())
    }
}

fn systemctl(args: &[&str]) -> bool {
    let Ok(mut child) = crate::desktop::background_process::command("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    super::wait_success(&mut child)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::linux::login_item::{entry, fallback};

    #[test]
    fn login_history_preserves_one_owner_across_session_changes() {
        let config =
            std::env::temp_dir().join(format!("cantrip-login-history-{}", std::process::id()));
        fs::create_dir(&config).unwrap();
        let executable = Path::new("/usr/bin/cantrip");
        let desktop = config.join("autostart/io.mistystep.cantrip.desktop");
        let mut session = Session::new(&config);
        session.run = |_| true;
        fallback(&session, &desktop, executable, true).unwrap();
        assert!(session.enabled());
        assert!(!desktop.exists());
        let unit = fs::read_to_string(&session.unit).unwrap();
        assert!(unit.contains("ExecStart=/usr/bin/cantrip service\n"));
        session.run = |_| false;
        session.disable().unwrap();
        assert!(!session.enabled());
        assert!(!session.unit.exists());
        fallback(&session, &desktop, executable, true).unwrap();
        assert_eq!(fs::read_to_string(&desktop).unwrap(), entry(executable));
        session.run = |_| true;
        fallback(&session, &desktop, executable, true).unwrap();
        assert!(!session.enabled());
        fallback(&session, &desktop, executable, false).unwrap();
        assert!(!desktop.exists());
        fs::write(&session.unit, "custom").unwrap();
        fallback(&session, &desktop, executable, true).unwrap();
        assert_eq!(fs::read_to_string(&session.unit).unwrap(), "custom");
        assert!(desktop.exists());
        fs::write(&desktop, "custom").unwrap();
        assert!(fallback(&session, &desktop, executable, false).is_err());
        assert_eq!(fs::read_to_string(&desktop).unwrap(), "custom");
        fs::remove_dir_all(config).unwrap();
    }
}
