//! Single-instance control socket (cfg-free Unix socket; Linux and macOS).
//!
//! The running app serves one owner-only socket. A second `cantrip` launch —
//! the app-launcher entry on trayless sessions (`cantrip popover`), a
//! compositor-bound command (`cantrip toggle`) — sends one line and exits.
//! Lines: `popover` (`show-popover`), `toggle-popover`, `settings`, `toggle`
//! (`start-stop`), `copy-last`, `retranscribe-last`, `dismiss-hud`,
//! `hud-demo [alarm|notice]`, `quit`,
//! `snapshot-ui <absolute dir>`, `status`, and the compositor-bound shortcut
//! lines `hotkey-down`, `hotkey-up`, `cancel` (for bindings a user writes as
//! `cantrip ipc …`; Cantrip's own Sway bindings are `nop` markers delivered by
//! Sway's event stream, `platform::linux::sway`); reply `ok` or `unknown`.
//! `status` replies `ok <one-line JSON>` (HUD, popover, recovery count, local
//! speech backend and readiness, Cantrip's own windows); never transcript
//! text, clipboard contents or keys.
//! Shortcut lines go straight to the core's press-length state machine on the
//! IPC thread, never through the UI loop. [`KeyRelay`] is shared by both.

use crate::platform::UiRequest;
use cantrip_core::shortcut::KeyEvent;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// Longest request line (a `snapshot-ui` path) and reply (`status` JSON).
const MAX_LINE: u64 = 4096;
const MAX_REPLY: u64 = 256 * 1024;

/// The per-user socket path.
pub fn socket_path() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/".into());
    if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Cantrip/v2/run/cantrip.sock")
    } else {
        match std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            Some(dir) => dir.join("cantrip-v2.sock"),
            // No runtime dir: a private dir in Cantrip's own data folder.
            None => home.join(".local/share/cantrip/v2/run/cantrip.sock"),
        }
    }
}

/// One compositor-bound shortcut line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyLine {
    /// The chord went down (`hotkey-down`).
    Down,
    /// The chord came up (`hotkey-up`).
    Up,
    /// Plain Escape during a take (`cancel`).
    Cancel,
}

/// One parsed request line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Ui(UiRequest),
    Key(KeyLine),
    /// `status`: answered on the IPC thread with a JSON line.
    Status,
}

/// Parse one request line.
pub fn parse_command(line: &str) -> Option<Request> {
    let line = line.trim();
    if let Some(dir) = line.strip_prefix("snapshot-ui ") {
        let dir = PathBuf::from(dir.trim());
        return dir
            .is_absolute()
            .then_some(Request::Ui(UiRequest::SnapshotUi(dir)));
    }
    Some(match line {
        "popover" | "show-popover" => Request::Ui(UiRequest::ShowPopover),
        "toggle-popover" => Request::Ui(UiRequest::TogglePopover),
        "settings" => Request::Ui(UiRequest::ShowSettings),
        "toggle" | "start-stop" => Request::Ui(UiRequest::StartStopDictation),
        "copy-last" => Request::Ui(UiRequest::CopyLastDictation),
        "retranscribe-last" => Request::Ui(UiRequest::RetranscribeLast),
        "dismiss-hud" => Request::Ui(UiRequest::DismissHud),
        "hud-demo" | "hud-demo alarm" => Request::Ui(UiRequest::HudDemo { alarm: true }),
        "hud-demo notice" => Request::Ui(UiRequest::HudDemo { alarm: false }),
        "quit" => Request::Ui(UiRequest::Quit),
        "status" => Request::Status,
        "hotkey-down" => Request::Key(KeyLine::Down),
        "hotkey-up" => Request::Key(KeyLine::Up),
        "cancel" => Request::Key(KeyLine::Cancel),
        _ => return None,
    })
}

/// Turns compositor-bound press/release lines into one press and one release
/// per hold, like the X11 grab does. A press while already down means the
/// release was lost (the compositor never ran it): it ends the stuck hold
/// (an IPC release), so the next press can never leave a take running
/// forever. IPC releases are [`KeyEvent::IpcReleased`]: they end only a hold
/// an IPC press began, never a physical one.
#[derive(Debug, Default)]
pub struct KeyRelay {
    down: bool,
}

impl KeyRelay {
    pub fn event(&mut self, line: KeyLine, now: Instant) -> Option<KeyEvent> {
        match line {
            KeyLine::Down if !self.down => {
                self.down = true;
                Some(KeyEvent::IpcPressed(now))
            }
            KeyLine::Down | KeyLine::Up if self.down => {
                self.down = false;
                Some(KeyEvent::IpcReleased(now))
            }
            KeyLine::Down | KeyLine::Up => None,
            KeyLine::Cancel => Some(KeyEvent::Escape),
        }
    }
}

/// Where served requests go: UI requests to the UI loop, shortcut lines to
/// the core's key thread.
#[derive(Clone)]
pub struct Sinks {
    pub ui: Sender<UiRequest>,
    pub keys: Sender<KeyEvent>,
    /// Builds the `status` reply (`None`: `status` answers `{}`).
    pub status: Option<StatusFn>,
}

/// Produces the one-line `status` JSON.
pub type StatusFn = std::sync::Arc<dyn Fn() -> serde_json::Value + Send + Sync>;

/// The running server; dropping it removes the socket file.
#[derive(Debug)]
pub struct Server {
    path: PathBuf,
    _thread: JoinHandle<()>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Serve `path`. Fails with `AddrInUse` when another live instance answers;
/// a stale socket left by a crash is replaced.
pub fn serve(path: &Path, sink: Sinks) -> io::Result<Server> {
    if let Some(dir) = path.parent() {
        if !dir.exists() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)?;
        }
    }
    let listener = match UnixListener::bind(path) {
        Ok(l) => l,
        Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
            if UnixStream::connect(path).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    "Cantrip is already running",
                ));
            }
            // Only ever remove a socket, never another kind of file.
            let meta = std::fs::symlink_metadata(path)?;
            use std::os::unix::fs::FileTypeExt;
            if !meta.file_type().is_socket() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "control socket path is not a socket",
                ));
            }
            std::fs::remove_file(path)?;
            UnixListener::bind(path)?
        }
        Err(e) => return Err(e),
    };
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    let thread = thread::Builder::new()
        .name("cantrip-ipc".into())
        .spawn(move || {
            let mut relay = KeyRelay::default();
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                if !same_user(&stream) {
                    continue;
                }
                let _ = handle(stream, &sink, &mut relay);
            }
        })?;
    Ok(Server {
        path: path.to_path_buf(),
        _thread: thread,
    })
}

fn handle(stream: UnixStream, sink: &Sinks, relay: &mut KeyRelay) -> io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let mut line = String::new();
    BufReader::new(stream.try_clone()?)
        .take(MAX_LINE)
        .read_line(&mut line)?;
    let now = Instant::now();
    let mut w = stream;
    match parse_command(&line) {
        Some(Request::Status) => {
            let status = sink
                .status
                .as_ref()
                .map(|f| f())
                .unwrap_or_else(|| serde_json::json!({}));
            w.write_all(format!("ok {status}\n").as_bytes())
        }
        Some(Request::Ui(req)) => {
            let _ = sink.ui.send(req);
            crate::ui::wake();
            w.write_all(b"ok\n")
        }
        Some(Request::Key(key)) => {
            if let Some(ev) = relay.event(key, now) {
                let _ = sink.keys.send(ev);
            }
            w.write_all(b"ok\n")
        }
        None => w.write_all(b"unknown\n"),
    }
}

/// Reject peers of another user (the socket is already 0600; belt and braces).
fn same_user(stream: &UnixStream) -> bool {
    peer_uid(stream).is_none_or(|uid| uid == unsafe { libc::getuid() })
}

#[cfg(target_os = "linux")]
fn peer_uid(stream: &UnixStream) -> Option<u32> {
    use std::os::unix::io::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: getsockopt with a correctly sized ucred out-parameter.
    let r = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut len,
        )
    };
    (r == 0).then_some(cred.uid)
}

#[cfg(not(target_os = "linux"))]
fn peer_uid(stream: &UnixStream) -> Option<u32> {
    use std::os::unix::io::AsRawFd;
    let (mut uid, mut gid) = (0, 0);
    // SAFETY: getpeereid writes two integers.
    let r = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    (r == 0).then_some(uid)
}

/// Send `cmd` to the running instance at the default path.
/// `Ok(false)` when no instance is running.
pub fn send(cmd: &str) -> io::Result<bool> {
    send_to(&socket_path(), cmd)
}

/// `cantrip ipc <line> [--socket PATH]`: the compositor-bound fast path.
/// Writes one line to the running instance before anything else starts (no
/// UI, no session probing), so a bound key reaches the core in milliseconds.
pub fn run_cli(args: &[String]) -> anyhow::Result<()> {
    let line = args
        .first()
        .filter(|l| matches!(parse_command(l), Some(Request::Key(_))))
        .ok_or_else(|| anyhow::anyhow!("usage: cantrip ipc hotkey-down|hotkey-up|cancel"))?;
    let path = match args.get(1).map(String::as_str) {
        Some("--socket") => PathBuf::from(
            args.get(2)
                .ok_or_else(|| anyhow::anyhow!("--socket needs a path"))?,
        ),
        _ => socket_path(),
    };
    match send_to(&path, line)? {
        true => Ok(()),
        false => Err(anyhow::anyhow!("Cantrip is not running")),
    }
}

pub fn send_to(path: &Path, cmd: &str) -> io::Result<bool> {
    Ok(query_to(path, cmd)?.is_some())
}

/// Send `cmd` to the running instance at the default path; the reply's
/// payload after `ok` (empty for plain commands). `None`: not running.
pub fn query(cmd: &str) -> io::Result<Option<String>> {
    query_to(&socket_path(), cmd)
}

pub fn query_to(path: &Path, cmd: &str) -> io::Result<Option<String>> {
    let mut s = match UnixStream::connect(path) {
        Ok(s) => s,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None)
        }
        Err(e) => return Err(e),
    };
    s.set_read_timeout(Some(IO_TIMEOUT))?;
    s.set_write_timeout(Some(IO_TIMEOUT))?;
    s.write_all(format!("{}\n", cmd.trim()).as_bytes())?;
    let mut reply = String::new();
    BufReader::new(s).take(MAX_REPLY).read_line(&mut reply)?;
    let reply = reply.trim();
    match reply.strip_prefix("ok") {
        Some(rest) if rest.is_empty() || rest.starts_with(' ') => Ok(Some(rest.trim().to_string())),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Cantrip did not accept {:?} ({reply})", cmd.trim()),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn round_trip_and_single_instance() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("run/c.sock");
        assert!(!send_to(&path, "popover").unwrap());
        let (tx, rx) = mpsc::channel();
        let (ktx, krx) = mpsc::channel();
        let sinks = Sinks {
            ui: tx,
            keys: ktx,
            status: Some(std::sync::Arc::new(|| serde_json::json!({"hud": "hidden"}))),
        };
        let server = serve(&path, sinks.clone()).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert!(send_to(&path, "popover").unwrap());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            UiRequest::ShowPopover
        );
        assert!(send_to(&path, "toggle").unwrap());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            UiRequest::StartStopDictation
        );
        for (line, want) in [
            ("show-popover", UiRequest::ShowPopover),
            ("toggle-popover", UiRequest::TogglePopover),
            ("copy-last", UiRequest::CopyLastDictation),
            ("retranscribe-last", UiRequest::RetranscribeLast),
            ("dismiss-hud", UiRequest::DismissHud),
            ("quit", UiRequest::Quit),
            (
                "snapshot-ui /tmp/shots",
                UiRequest::SnapshotUi("/tmp/shots".into()),
            ),
        ] {
            assert!(send_to(&path, line).unwrap(), "{line}");
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), want);
        }
        assert_eq!(
            query_to(&path, "status").unwrap().as_deref(),
            Some(r#"{"hud":"hidden"}"#)
        );
        assert_eq!(query_to(&path, "popover").unwrap().as_deref(), Some(""));
        assert!(send_to(&path, "bogus").is_err());
        assert!(send_to(&path, "snapshot-ui relative/dir").is_err());
        // Compositor-bound shortcut lines reach the key sink, one press and
        // one release per hold.
        for line in [
            "hotkey-down",
            "hotkey-down",
            "hotkey-up",
            "hotkey-up",
            "cancel",
        ] {
            assert!(send_to(&path, line).unwrap());
        }
        let keys: Vec<_> = (0..3)
            .map(|_| krx.recv_timeout(Duration::from_secs(2)).unwrap())
            .collect();
        assert!(matches!(keys[0], KeyEvent::IpcPressed(_)), "{keys:?}");
        assert!(matches!(keys[1], KeyEvent::IpcReleased(_)), "{keys:?}");
        assert_eq!(keys[2], KeyEvent::Escape);
        assert!(krx.recv_timeout(Duration::from_millis(100)).is_err());
        let second = serve(&path, sinks).unwrap_err();
        assert_eq!(second.kind(), io::ErrorKind::AddrInUse);
        drop(server);
        assert!(!path.exists());
    }

    #[test]
    fn stale_socket_is_replaced_but_other_files_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.sock");
        drop(UnixListener::bind(&path).unwrap()); // stale socket file remains
        assert!(path.exists());
        let (tx, rx) = mpsc::channel();
        let (ktx, _krx) = mpsc::channel();
        let sinks = Sinks {
            ui: tx,
            keys: ktx,
            status: None,
        };
        let _server = serve(&path, sinks.clone()).unwrap();
        assert!(send_to(&path, "settings").unwrap());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            UiRequest::ShowSettings
        );

        let file = dir.path().join("notasocket");
        std::fs::write(&file, "keep").unwrap();
        // bind on an existing regular file fails AddrInUse; it must not be removed.
        assert!(serve(&file, sinks).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "keep");
    }

    #[test]
    fn commands_parse() {
        assert_eq!(
            parse_command("popover\n"),
            Some(Request::Ui(UiRequest::ShowPopover))
        );
        assert_eq!(
            parse_command(" settings "),
            Some(Request::Ui(UiRequest::ShowSettings))
        );
        assert_eq!(
            parse_command("hotkey-up\n"),
            Some(Request::Key(KeyLine::Up))
        );
        assert_eq!(parse_command("cancel"), Some(Request::Key(KeyLine::Cancel)));
        assert_eq!(parse_command("quit"), Some(Request::Ui(UiRequest::Quit)));
        assert_eq!(parse_command("status"), Some(Request::Status));
        assert_eq!(parse_command("snapshot-ui"), None);
        assert_eq!(parse_command("frobnicate"), None);
    }

    #[test]
    fn relay_gives_one_press_and_release_per_hold() {
        let mut r = KeyRelay::default();
        let t = Instant::now();
        assert_eq!(r.event(KeyLine::Up, t), None, "stray release");
        assert_eq!(r.event(KeyLine::Down, t), Some(KeyEvent::IpcPressed(t)));
        assert_eq!(r.event(KeyLine::Up, t), Some(KeyEvent::IpcReleased(t)));
        assert_eq!(r.event(KeyLine::Up, t), None);
        // A lost release: the next press ends the stuck hold instead of
        // being swallowed as a repeat; its own release is then ignored.
        assert_eq!(r.event(KeyLine::Down, t), Some(KeyEvent::IpcPressed(t)));
        assert_eq!(r.event(KeyLine::Down, t), Some(KeyEvent::IpcReleased(t)));
        assert_eq!(r.event(KeyLine::Up, t), None);
        assert_eq!(r.event(KeyLine::Cancel, t), Some(KeyEvent::Escape));
    }
}
