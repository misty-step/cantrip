//! Launch at login: prefer the Background portal. Without it, use a
//! graphical systemd user session or a managed XDG autostart entry.
mod session;

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr, bail, eyre};

const MANAGED_MARK: &str = "X-Cantrip-Managed=true";

fn config_dir() -> Result<PathBuf> {
    dirs::config_dir().ok_or_else(|| eyre!("the config directory is unavailable"))
}

fn autostart_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("autostart"))
}

fn entry_path() -> Result<PathBuf> {
    Ok(autostart_dir()?.join(format!("{}.desktop", crate::linux::portal::APP_ID)))
}

/// Renames Cantrip's managed `cantrip.desktop` autostart entry, the name before
/// #579, to the app id's, unless an entry already has the new name, then
/// keeps Cantrip's managed entry current: its icon (#652), and its command when
/// the program it starts is gone, as after a downloaded binary moved or a
/// package replaced it (#736). A symlink is the user's, whatever it points to.
pub fn tidy() -> Result<()> {
    let directory = autostart_dir()?;
    move_legacy_entry_in(&directory)?;
    refresh_in(&directory, &launcher()?)
}

fn refresh_in(directory: &Path, launcher: &Path) -> Result<()> {
    let entry = directory.join(format!("{}.desktop", crate::linux::portal::APP_ID));
    match fs::symlink_metadata(&entry) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(error).wrap_err_with(|| format!("could not read {}", entry.display()));
        }
    }
    let current = fs::read_to_string(&entry)
        .wrap_err_with(|| format!("could not read {}", entry.display()))?;
    if !current.lines().any(|line| line.trim() == MANAGED_MARK) {
        return Ok(());
    }
    let refreshed = if starts(&current)
        && program(&current).is_none_or(|program| superseded(&program, launcher))
        && launcher.is_file()
    {
        tracing::info!(entry = %entry.display(), "pointed Launch at login at this Cantrip");
        self::entry(launcher)
    } else {
        crate::linux::portal::with_icon(&current)
    };
    if refreshed == current {
        return Ok(());
    }
    write_atomically(&entry, &refreshed)
}

/// The program a managed entry's `Exec=` starts: its first argument, quoted
/// as [`exec_argument`] writes it.
pub(crate) fn program(entry: &str) -> Option<PathBuf> {
    let exec = entry
        .lines()
        .find_map(|line| line.trim().strip_prefix("Exec="))?;
    // The key file's string escapes first, then the Exec quoting.
    let mut unescaped = String::new();
    let mut escapes = exec.chars();
    while let Some(character) = escapes.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        match escapes.next() {
            Some('s') => unescaped.push(' '),
            Some('n') => unescaped.push('\n'),
            Some('t') => unescaped.push('\t'),
            Some('r') => unescaped.push('\r'),
            Some('\\') => unescaped.push('\\'),
            Some(other) => {
                unescaped.push('\\');
                unescaped.push(other);
            }
            None => unescaped.push('\\'),
        }
    }
    let mut characters = unescaped.strip_prefix('"')?.chars();
    let mut program = String::new();
    loop {
        match characters.next()? {
            '"' => return Some(PathBuf::from(program)),
            '\\' => program.push(characters.next()?),
            '%' => {
                characters.next()?;
                program.push('%');
            }
            character => program.push(character),
        }
    }
}

fn move_legacy_entry_in(directory: &Path) -> Result<()> {
    let legacy = directory.join("cantrip.desktop");
    match fs::symlink_metadata(&legacy) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(error).wrap_err_with(|| format!("could not read {}", legacy.display()));
        }
    }
    let old = fs::read_to_string(&legacy)
        .wrap_err_with(|| format!("could not read {}", legacy.display()))?;
    if !old.lines().any(|line| line.trim() == MANAGED_MARK) {
        return Ok(());
    }
    let entry = directory.join(format!("{}.desktop", crate::linux::portal::APP_ID));
    if fs::symlink_metadata(&entry).is_ok() {
        fs::remove_file(&legacy)
    } else {
        fs::rename(&legacy, &entry)
    }
    .wrap_err_with(|| format!("could not move {}", legacy.display()))
}

/// Whether the desktop starts Cantrip at login: its autostart entry, or a user
/// target that wants `cantrip.service`, as the Home Manager module's `autostart`
/// or `systemctl --user enable cantrip.service` sets up (#1164).
pub fn is_enabled() -> Result<bool> {
    Ok(method()?.is_some())
}

pub(crate) fn method() -> Result<Option<&'static str>> {
    if service_enabled() {
        return Ok(Some("systemd user service: cantrip.service"));
    }
    if session::Session::new(&config_dir()?).enabled() {
        return Ok(Some("systemd user session"));
    }
    let path = entry_path()?;
    match fs::read_to_string(&path) {
        Ok(entry) if starts(&entry) => Ok(Some("XDG autostart")),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).wrap_err_with(|| format!("could not read {}", path.display())),
    }
}

/// Writes or removes Cantrip's autostart entry: through the desktop's Background
/// portal where it has one (#812), else Cantrip's own managed file.
pub fn set_enabled(enabled: bool) -> Result<()> {
    let mut changed = CHANGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *changed = true;
    // systemd starts Cantrip at login; that unit is the user's (or Home
    // Manager's) to enable, and an autostart entry beside it would only
    // start Cantrip twice.
    if service_enabled() {
        if enabled {
            return Ok(());
        }
        bail!(
            "Cantrip starts at login through its systemd user service (cantrip.service); \
             turn it off where it was enabled, such as programs.cantrip.autostart in \
             Home Manager or `systemctl --user disable cantrip.service`"
        );
    }
    let path = entry_path()?;
    let existing = read(&path)?;
    if let Some(entry) = &existing
        && !ours(entry)
    {
        bail!(
            "{} is not Cantrip's; edit or remove it yourself",
            path.display()
        );
    }
    let session = session::Session::new(&config_dir()?);
    if session.enabled() {
        if enabled {
            return Ok(());
        }
        session.disable()?;
        if existing.is_none() {
            return Ok(());
        }
    }
    let executable = launcher()?;
    match crate::linux::background::request(enabled, &executable)? {
        Some(actual) if actual == enabled => return Ok(()),
        Some(_) => bail!(
            "The desktop declined the change. Check Cantrip in the desktop's startup settings."
        ),
        None => {}
    }
    fallback(&session, &path, &executable, enabled)
}

fn fallback(
    session: &session::Session,
    path: &Path,
    executable: &Path,
    enabled: bool,
) -> Result<()> {
    let existing = read(path)?;
    if existing.as_deref().is_some_and(|entry| !ours(entry)) {
        bail!("The startup entry is not managed by Cantrip");
    }
    if enabled {
        if existing.is_none() && session.enable(executable).is_ok() {
            tracing::info!("Launch at login uses the systemd user session");
            return Ok(());
        }
        write_atomically(path, &entry(executable))?;
        tracing::info!(
            "Launch at login uses XDG autostart; if unsupported, bind `cantrip start` in your session"
        );
    } else if existing.is_some() {
        fs::remove_file(path).wrap_err("could not remove the Cantrip autostart entry")?;
    }
    Ok(())
}

/// Tells the desktop's Background portal, once at startup, that Cantrip runs in
/// the background, keeping Launch at login as it is. Asked only while the
/// autostart entry is absent or Cantrip's: any request rewrites or removes it.
pub fn announce_background() {
    let changed = CHANGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    // A Launch at login change already told the portal.
    if *changed {
        return;
    }
    let ask = || -> Result<()> {
        if service_enabled() || session::Session::new(&config_dir()?).enabled() {
            return Ok(());
        }
        let path = entry_path()?;
        let existing = read(&path)?;
        if existing.as_deref().is_some_and(|entry| !ours(entry)) {
            return Ok(());
        }
        let enabled = existing.as_deref().is_some_and(starts);
        crate::linux::background::request(enabled, &launcher()?)?;
        Ok(())
    };
    if let Err(error) = ask() {
        tracing::warn!(error = format!("{error:#}"), "the Background portal failed");
    }
}

/// Whether a user target in `~/.config/systemd/user` wants `cantrip.service`:
/// the link `systemctl --user enable` and Home Manager's `WantedBy` leave.
fn service_enabled() -> bool {
    dirs::config_dir()
        .is_some_and(|config| service_enabled_in(&config.join("systemd").join("user")))
}

fn service_enabled_in(units: &Path) -> bool {
    let Ok(entries) = fs::read_dir(units) else {
        return false;
    };
    entries.filter_map(|entry| entry.ok()).any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.ends_with(".wants"))
            && fs::symlink_metadata(entry.path().join("cantrip.service")).is_ok()
    })
}

/// Launch at login changes and the startup announcement, one at a time:
/// whether a change has run.
static CHANGES: std::sync::Mutex<bool> = std::sync::Mutex::new(false);

/// The autostart entry's contents; a symlink or anything but a regular file
/// reads as empty, which is never Cantrip's, so Cantrip leaves it alone.
fn read(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.file_type().is_file() => return Ok(Some(String::new())),
        Ok(_) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).wrap_err_with(|| format!("could not read {}", path.display()));
        }
    }
    match fs::read_to_string(path) {
        Ok(entry) => Ok(Some(entry)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).wrap_err_with(|| format!("could not read {}", path.display())),
    }
}

/// Cantrip's own entry: its managed mark, or the Background portal's, which
/// writes the entry under Cantrip's app id when Cantrip asks (#812).
fn ours(entry: &str) -> bool {
    entry.lines().map(str::trim).any(|line| {
        line == MANAGED_MARK || line == format!("X-XDP-Autostart={}", crate::linux::portal::APP_ID)
    })
}

/// The executable the entry starts: a managed install's `current/cantrip`,
/// which outlives the version directory this process runs from.
pub(crate) fn launcher() -> Result<PathBuf> {
    let executable = std::env::current_exe().wrap_err("could not locate the Cantrip executable")?;
    // Linux names a running binary that was removed or replaced "… (deleted)".
    let executable = match executable
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"))
    {
        Some(path) if !executable.is_file() => PathBuf::from(path),
        _ => executable,
    };
    let current = crate::app_paths::support_dir()?
        .join("current")
        .join("cantrip");
    let managed = executable
        .parent()
        .and_then(Path::parent)
        .is_some_and(|versions| versions.ends_with("versions"))
        && fs::canonicalize(&current).is_ok_and(|target| target == executable);
    if managed {
        return Ok(current);
    }
    Ok(shim(&executable).unwrap_or(executable))
}

/// A version manager's shim for `executable` (mise, asdf: `<root>/shims/cantrip`
/// beside `<root>/installs/…/cantrip`), which outlives the version it runs: only
/// one inside the home directory, the user's own and writable by no one else,
/// that runs Cantrip from the home directory (a shim whose tool has no version set
/// there fails).
fn shim(executable: &Path) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    // `/home` is a link to `/var/home` on image-based desktops (GNOME OS,
    // Silverblue), and the executable's path is the resolved one.
    let home = fs::canonicalize(&home).unwrap_or(home);
    let shim = shim_path(executable, &home)?;
    static CHECKED: std::sync::Mutex<Option<(PathBuf, bool)>> = std::sync::Mutex::new(None);
    let mut checked = CHECKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((path, runs)) = checked.as_ref()
        && *path == shim
    {
        return runs.then_some(shim);
    }
    let runs = trusted(&shim) && runs_cantrip(&shim, &home);
    *checked = Some((shim.clone(), runs));
    runs.then_some(shim)
}

/// Where a version manager keeps `executable`'s shim, inside `home`.
fn shim_path(executable: &Path, home: &Path) -> Option<PathBuf> {
    let name = executable.file_name()?;
    let installs = executable
        .ancestors()
        .take_while(|ancestor| *ancestor != home)
        .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "installs"))?;
    installs.starts_with(home).then_some(())?;
    let shim = installs.parent()?.join("shims").join(name);
    shim.is_file().then_some(shim)
}

/// The shim and its directory are the user's and writable by no one else;
/// the shim may link to a version manager the system installed (root's).
fn trusted(shim: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // SAFETY: geteuid has no preconditions.
    let user = unsafe { libc::geteuid() };
    let private = |metadata: &fs::Metadata| metadata.mode() & 0o022 == 0;
    let Some(directory) = shim.parent() else {
        return false;
    };
    fs::symlink_metadata(directory)
        .is_ok_and(|metadata| metadata.is_dir() && metadata.uid() == user && private(&metadata))
        && fs::symlink_metadata(shim).is_ok_and(|metadata| metadata.uid() == user)
        && fs::metadata(shim).is_ok_and(|metadata| {
            (metadata.uid() == user || metadata.uid() == 0)
                && private(&metadata)
                && metadata.mode() & 0o111 != 0
        })
}

/// Whether `shim --help`, run from `home`, says it's Cantrip (other tools are
/// called `cantrip` too).
fn runs_cantrip(shim: &Path, home: &Path) -> bool {
    use std::process::Stdio;
    let Ok(mut child) = crate::desktop::background_process::command(shim)
        .arg("--help")
        .current_dir(home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if !wait_success(&mut child) {
        return false;
    }
    let mut output = String::new();
    child
        .stdout
        .take()
        .is_some_and(|mut stdout| std::io::Read::read_to_string(&mut stdout, &mut output).is_ok())
        && output.contains("Cantrip voice dictation")
}

fn wait_success(child: &mut std::process::Child) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return true,
            Ok(Some(_)) | Err(_) => return false,
            Ok(None) if std::time::Instant::now() > deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

/// Whether an entry that starts `program` should start `launcher` instead:
/// `program` is gone, or `launcher` is the version manager's shim that runs
/// it (#810), so an upgrade's prune can't strand the entry.
pub(crate) fn superseded(program: &Path, launcher: &Path) -> bool {
    program != launcher
        && launcher.is_file()
        && (!program.is_file() || shim(program).as_deref() == Some(launcher))
}

/// Whether an autostart entry starts its program: the spec's `Hidden` and
/// GNOME's enabled key can both turn it off.
fn starts(entry: &str) -> bool {
    !entry.lines().map(str::trim).any(|line| {
        line.eq_ignore_ascii_case("Hidden=true")
            || line.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
    })
}

fn entry(executable: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Cantrip\n\
         Comment=Voice dictation\n\
         Exec={} start\n\
         Icon={}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n\
         {MANAGED_MARK}\n",
        crate::linux::portal::exec_argument(&executable.to_string_lossy()),
        crate::linux::portal::APP_ID,
    )
}

/// Stage a new regular file, never following an existing staging symlink.
fn write_atomically(path: &Path, contents: &str) -> Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| eyre!("{} has no parent directory", path.display()))?;
    fs::create_dir_all(directory)
        .wrap_err_with(|| format!("could not create {}", directory.display()))?;
    let staged = directory.join(format!(
        ".{}.{}.next",
        crate::linux::portal::APP_ID,
        std::process::id()
    ));
    let mut file = fs::File::create_new(&staged)
        .wrap_err_with(|| format!("could not write {}", staged.display()))?;
    let result = file
        .write_all(contents.as_bytes())
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&staged, path));
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result.wrap_err_with(|| format!("could not write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_starts_hex_with_a_quoted_path() {
        let entry = entry(Path::new("/home/a b/100%/cantrip$"));
        assert!(entry.contains("Exec=\"/home/a b/100%%/cantrip\\\\$\" start\n"));
        assert!(entry.contains("X-Cantrip-Managed=true\n"));
        assert!(starts(&entry));
    }

    #[test]
    fn a_version_managers_shim_outlives_the_version() {
        let root = std::env::temp_dir().join(format!("cantrip-login-shim-{}", std::process::id()));
        let executable = root.join("mise/installs/cantrip/3.1.1/cantrip");
        fs::create_dir_all(executable.parent().unwrap()).unwrap();
        fs::write(&executable, "").unwrap();
        assert_eq!(shim_path(&executable, &root), None);
        fs::create_dir_all(root.join("mise/shims")).unwrap();
        fs::write(root.join("mise/shims/cantrip"), "").unwrap();
        assert_eq!(
            shim_path(&executable, &root),
            Some(root.join("mise/shims/cantrip"))
        );
        assert_eq!(shim_path(Path::new("/usr/bin/cantrip"), &root), None);
        // Outside the home directory a shim is nobody's to trust.
        assert_eq!(shim_path(&executable, Path::new("/home/nobody")), None);
        // The entry's program reads back through both levels of escaping.
        let odd = Path::new("/tmp/my $dir/100%/a\"b\\c/cantrip");
        assert_eq!(program(&entry(odd)).as_deref(), Some(odd));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_symlinked_entry_is_never_hexs() {
        let root = std::env::temp_dir().join(format!("cantrip-login-link-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let target = root.join("target.desktop");
        fs::write(
            &target,
            "[Desktop Entry]\nX-XDP-Autostart=io.mistystep.cantrip\n",
        )
        .unwrap();
        assert!(ours(&read(&target).unwrap().unwrap()));
        let link = root.join("io.mistystep.cantrip.desktop");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(!ours(&read(&link).unwrap().unwrap()));
        assert_eq!(read(&root.join("missing.desktop")).unwrap(), None);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn only_hexs_old_regular_entry_moves() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("cantrip-autostart-{unique}"));
        fs::create_dir_all(&directory).unwrap();
        let legacy = directory.join("cantrip.desktop");
        let entry = directory.join("io.mistystep.cantrip.desktop");
        fs::write(
            &legacy,
            "[Desktop Entry]\nExec=cantrip start\nX-Cantrip-Managed=true\n",
        )
        .unwrap();
        move_legacy_entry_in(&directory).unwrap();
        assert!(!legacy.exists());
        assert!(starts(&fs::read_to_string(&entry).unwrap()));
        fs::write(&legacy, "[Desktop Entry]\nExec=mine\n").unwrap();
        move_legacy_entry_in(&directory).unwrap();
        assert!(legacy.exists());
        fs::remove_file(&legacy).unwrap();
        std::os::unix::fs::symlink(&entry, &legacy).unwrap();
        move_legacy_entry_in(&directory).unwrap();
        assert!(legacy.is_symlink());
        fs::remove_file(&legacy).unwrap();
        fs::write(
            &entry,
            "[Desktop Entry]\nIcon=audio-input-microphone\nX-Cantrip-Managed=true\n",
        )
        .unwrap();
        refresh_in(&directory, Path::new("/bin/sh")).unwrap();
        assert!(
            fs::read_to_string(&entry)
                .unwrap()
                .contains("\nIcon=io.mistystep.cantrip\n")
        );
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn an_entry_whose_program_is_gone_starts_this_hex() {
        assert_eq!(
            program(&entry(Path::new("/home/a b/100%/cantrip$"))),
            Some(PathBuf::from("/home/a b/100%/cantrip$"))
        );
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("cantrip-autostart-refresh-{unique}"));
        fs::create_dir_all(&directory).unwrap();
        let launcher = directory.join("cantrip");
        fs::write(&launcher, "").unwrap();
        let path = directory.join("io.mistystep.cantrip.desktop");
        // A downloaded binary that has since moved.
        fs::write(&path, entry(&directory.join("Downloads/cantrip"))).unwrap();
        refresh_in(&directory, &launcher).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), entry(&launcher));
        // Turned off in the desktop's settings: left off.
        let off = format!("{}Hidden=true\n", entry(&directory.join("gone")));
        fs::write(&path, &off).unwrap();
        refresh_in(&directory, &launcher).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("gone"));
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn an_enabled_systemd_unit_starts_hex_at_login() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let units = std::env::temp_dir().join(format!("cantrip-login-units-{unique}"));
        assert!(!service_enabled_in(&units));
        fs::create_dir_all(&units).unwrap();
        fs::write(units.join("cantrip.service"), "[Unit]\n").unwrap();
        assert!(!service_enabled_in(&units));
        let wants = units.join("graphical-session.target.wants");
        fs::create_dir_all(&wants).unwrap();
        assert!(!service_enabled_in(&units));
        std::os::unix::fs::symlink(units.join("cantrip.service"), wants.join("cantrip.service"))
            .unwrap();
        assert!(service_enabled_in(&units));
        fs::remove_dir_all(units).unwrap();
    }

    #[test]
    fn hidden_or_disabled_entries_do_not_start() {
        assert!(!starts("[Desktop Entry]\nHidden=true\n"));
        assert!(!starts(
            "[Desktop Entry]\nX-GNOME-Autostart-enabled=false\n"
        ));
    }
}
