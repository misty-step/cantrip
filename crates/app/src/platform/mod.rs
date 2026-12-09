//! The OS boundary of the app crate. Each OS module returns one [`Platform`]
//! bundle of core port implementations plus the few UI/system hooks the core
//! does not need (hotkeys, tray, window behavior, fonts, theme, folder picker).
//! Nothing outside `platform/` contains `cfg(target_os)` except `main.rs`.

use cantrip_core::ports::{
    Clipboard, Desktop, LocalRecognizer, LoginItem, MeetingCapture, Recorder, SecretStore,
    Transport,
};
use cantrip_core::shortcut::{Chord, KeyEvent};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::Arc;

pub mod heartbeat;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(target_os = "macos", test))]
pub mod macos_logic;

/// How the registered shortcut reports presses on this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyMode {
    /// Press and release reported: hold-to-talk and tap-to-toggle.
    PressRelease,
    /// Activation only (some Wayland portals): tap-to-toggle.
    #[cfg_attr(target_os = "macos", allow(dead_code))] // Wayland portals only
    ActivationOnly,
}

/// The one global shortcut plus Escape during a take (or while a
/// dismissible pill shows).
pub trait Hotkeys: Send {
    /// (Re)register `chord`; events go to `sink`. Replaces any earlier chord.
    fn register(&mut self, chord: &Chord, sink: Sender<KeyEvent>) -> Result<HotkeyMode, String>;
    /// Grab Escape only while `AppCore::wants_escape` (a take is active, or a
    /// dismissible pill shows); `KeyEvent::Escape` goes to the sink.
    fn set_escape_grab(&mut self, active: bool);
    /// The mechanism, for the startup log (e.g. `x11-grab`, `sway-ipc`).
    fn backend(&self) -> &'static str {
        "native"
    }
    /// Physical key state of the registered chord, for the lost key-up
    /// heartbeat ([`heartbeat`]). `None` where the session cannot query it
    /// (Wayland compositors and portals report releases themselves).
    fn key_probe(&self) -> Option<Arc<dyn heartbeat::KeyProbe>> {
        None
    }
}

impl HotkeyMode {
    /// The capability report for logs.
    pub fn describe(self) -> &'static str {
        match self {
            HotkeyMode::PressRelease => "hold-to-talk + tap-to-toggle",
            HotkeyMode::ActivationOnly => "tap-to-toggle (activation only)",
        }
    }
}

/// System sleep: told while a meeting records, so the OS backend can hold
/// what prevents idle sleep; on an imminent sleep it calls the `on_sleep`
/// given to [`watch_sleep`] (which stops the meeting with a message).
pub trait SleepWatch: Send {
    fn set_meeting_active(&self, active: bool);
}

/// Watch for system sleep. Best effort: a session that cannot report sleep
/// (no logind, no system bus) gets a watcher that does nothing.
pub fn watch_sleep(on_sleep: Arc<dyn Fn() + Send + Sync>) -> Box<dyn SleepWatch> {
    #[cfg(target_os = "linux")]
    {
        linux::sleep::watch(on_sleep)
    }
    #[cfg(target_os = "macos")]
    {
        macos::sleep::watch(on_sleep)
    }
}

/// Requests from the tray / launcher / IPC to the UI. Every sender also wakes
/// the UI loop, so a request runs at once, not on the next idle poll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UiRequest {
    /// Open (or re-raise) the popover.
    ShowPopover,
    /// Open the popover, or close it when it is open (tray left-click).
    TogglePopover,
    ShowSettings,
    /// Start or stop dictation, like the popover's first control.
    StartStopDictation,
    CopyLastDictation,
    /// Re-transcribe the newest recoverable take onto the clipboard.
    RetranscribeLast,
    /// Hide a dismissible HUD pill (the take stays staged).
    DismissHud,
    /// Verification hook: show a dismissible pill (`alarm`: the red failure
    /// pill with its 10 s dwell; else a notice).
    HudDemo {
        alarm: bool,
    },
    /// Save PNGs of Cantrip's own windows (HUD, popover, Settings) to the
    /// directory, read back from Cantrip's own frame buffers: no screen
    /// recording permission, no other app's pixels.
    SnapshotUi(PathBuf),
    /// Quit like the Quit control (a termination signal).
    Quit,
}

/// Where local speech models live: `$CANTRIP_MODELS_DIR`, else
/// `~/Library/Application Support/cantrip/models` (macOS) or
/// `$XDG_DATA_HOME/cantrip/models` (`~/.local/share/cantrip/models`, Linux).
pub fn models_root() -> PathBuf {
    if let Some(dir) = std::env::var_os("CANTRIP_MODELS_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = crate::home();
    #[cfg(target_os = "macos")]
    {
        home.join("Library/Application Support/cantrip/models")
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"))
            .join("cantrip/models")
    }
}

/// One of Cantrip's own windows, as the OS sees it (for `cantrip status`).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct WindowInfo {
    pub title: String,
    /// Screen frame in points: x, y (bottom-left origin on macOS), w, h.
    pub frame: [f64; 4],
    pub visible: bool,
    pub ignores_mouse: bool,
    pub level: i64,
}

/// Labels of the native tray menu as last built (macOS; empty elsewhere),
/// for `cantrip status`.
pub static TRAY_MENU: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub fn tray_menu_labels() -> Vec<String> {
    TRAY_MENU.lock().map(|m| m.clone()).unwrap_or_default()
}

/// Status-area icon. Left-click toggles the popover; on macOS a right-click
/// (or Control-click) opens the native menu (Start/Stop Dictation, Copy Last
/// Dictation, Re-Transcribe Last, Settings…, Quit Cantrip).
pub trait Tray: Send {
    /// Reflect recording state in the icon (red when recording).
    fn set_recording(&self, recording: bool);
}

/// Window behavior and look hooks for the egui UI.
pub trait UiPlatform: Send + Sync {
    /// Patch the freshly created HUD window: non-activating, click-through,
    /// on every workspace, above others. `raw` is the platform window handle
    /// (X11 window id, NSView pointer…).
    fn configure_hud(&self, raw: raw_window::Raw);
    /// The HUD is about to show (`true`, after it was moved on-screen: raise
    /// it without activating Cantrip) or was just parked off-screen
    /// (`false`). The window itself is never unmapped/ordered out, because
    /// the UI toolkit cannot create the popover or Settings windows while its
    /// root window is invisible.
    fn show_hud(&self, raw: raw_window::Raw, visible: bool);
    /// The HUD was resized to `width`×`height` physical pixels: clip it to
    /// its pill shape where the session cannot composite transparency.
    fn shape_hud(&self, _raw: raw_window::Raw, _width: u32, _height: u32) {}
    /// Make the HUD take clicks (`true`: a dismissible pill is showing, so
    /// its `×` and body can be clicked) or pass them through (`false`: the
    /// passive Listening / Transcribing / Inserted pills never steal a
    /// click). Never activates Cantrip or takes keyboard focus.
    fn set_hud_interactive(&self, _raw: raw_window::Raw, _interactive: bool) {}
    /// Cantrip's own windows as the OS sees them (titles, frames, whether
    /// they take clicks), for `cantrip status`. Never another app's.
    fn cantrip_windows(&self) -> Vec<WindowInfo> {
        Vec::new()
    }
    /// Bottom-centre of the work area of the display under the pointer, in
    /// *physical* pixels of the global desktop, if known. The UI converts with
    /// its window's own scale factor.
    fn hud_anchor(&self) -> Option<(f32, f32)>;
    /// The system appearance right now.
    fn prefers_dark(&self) -> bool;
    /// (sans-serif, monospace) system font bytes.
    fn system_fonts(&self) -> (Option<Vec<u8>>, Option<Vec<u8>>);
    /// Native folder picker. `Err` when no picker exists on this session (the
    /// UI then offers an inline path field).
    fn choose_folder(&self, start: &std::path::Path) -> Result<Option<PathBuf>, String>;
    /// A compositor-native HUD surface (Wayland `wlr-layer-shell`), when this
    /// session has one. The UI then renders the pill to pixels for it and
    /// never shows its own HUD window.
    fn native_hud(&self) -> Option<Arc<dyn NativeHud>> {
        None
    }
}

/// One rendered HUD pill for a native surface: `width`×`height` physical
/// pixels at integer `scale` (both divisible by it), ARGB8888 premultiplied
/// little-endian, placed bottom-centre `bottom_margin` logical px above the
/// bottom of the usable area.
#[derive(Clone, Debug)]
#[cfg_attr(target_os = "macos", allow(dead_code))] // read by the Wayland layer-shell HUD
pub struct HudFrame {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub argb: Vec<u8>,
    pub bottom_margin: u32,
}

/// A compositor-native HUD surface: non-activating, click-through, on every
/// workspace.
pub trait NativeHud: Send + Sync {
    /// The integer buffer scale to render at.
    fn scale(&self) -> u32;
    /// Show `frame` (replacing the previous one) or hide (`None`). `false`
    /// when the surface is gone (the UI then falls back to its own window).
    fn present(&self, frame: Option<HudFrame>) -> bool;
}

pub mod raw_window {
    /// A native window handle as an integer (X11 window id, Wayland surface
    /// pointer, NSView pointer).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Raw {
        X11(u64),
        Wayland(usize),
        AppKit(usize),
        Unknown,
    }
}

/// Everything the app needs from one OS session.
pub struct Platform {
    pub desktop: Arc<dyn Desktop>,
    pub clipboard: Arc<dyn Clipboard>,
    pub recorder: Arc<dyn Recorder>,
    pub meeting: Arc<dyn MeetingCapture>,
    pub local: Arc<dyn LocalRecognizer>,
    pub secrets: Arc<dyn SecretStore>,
    pub login: Arc<dyn LoginItem>,
    pub transport: Arc<dyn Transport>,
    pub hotkeys: Box<dyn Hotkeys>,
    pub ui: Arc<dyn UiPlatform>,
    /// Session description for logs and the release matrix
    /// (e.g. "linux-x11", "linux-wayland-kde", "macos").
    pub session: String,
}

/// OS-specific event-loop setup for the UI (macOS: an accessory app that
/// never activates itself, so showing the HUD cannot take focus).
pub fn event_loop_tweaks(options: &mut eframe::NativeOptions) {
    #[cfg(target_os = "macos")]
    {
        options.event_loop_builder = Some(Box::new(macos::event_loop_tweaks));
    }
    #[cfg(target_os = "linux")]
    linux::event_loop_tweaks(options);
}

/// Build the platform for this session. `requests` receives tray/launcher
/// activations. Returns the tray when this session has one (trayless sessions
/// use the launcher entry → `cantrip popover`).
pub fn detect(requests: Sender<UiRequest>) -> anyhow::Result<(Platform, Option<Box<dyn Tray>>)> {
    #[cfg(target_os = "linux")]
    {
        linux::platform(requests)
    }
    #[cfg(target_os = "macos")]
    {
        macos::platform(requests)
    }
}

/// This OS's on-device speech (Parakeet first; macOS adds Apple Speech as
/// the fallback while Parakeet is not installed), for `cantrip transcribe`.
pub fn local_speech() -> Arc<crate::models::LocalSpeech> {
    #[cfg(target_os = "macos")]
    {
        macos::local_speech()
    }
    #[cfg(target_os = "linux")]
    {
        Arc::new(crate::models::LocalSpeech::new(None))
    }
}

/// This OS's clipboard, for `cantrip transcribe --clipboard`.
pub fn clipboard() -> Arc<dyn Clipboard> {
    #[cfg(target_os = "macos")]
    {
        macos::clipboard()
    }
    #[cfg(target_os = "linux")]
    {
        Arc::new(linux::clipboard::LinuxClipboard::new())
    }
}

pub fn sound_alarm() {
    #[cfg(target_os = "macos")]
    objc2_app_kit::NSBeep();
    #[cfg(target_os = "linux")]
    std::thread::spawn(|| {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        if let Ok(mut child) = Command::new("pw-play")
            .args(["--rate", "16000", "--channels", "1", "--format", "s16", "-"])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut pipe) = child.stdin.take() {
                let tone: Vec<u8> = (0..4800)
                    .flat_map(|i| (((i as f32 * 0.35).sin() * 6000.0) as i16).to_le_bytes())
                    .collect();
                let _ = pipe.write_all(&tone);
            }
            let _ = child.wait();
        }
    });
}

#[cfg(target_os = "linux")]
pub use linux::recovery_deps;
#[cfg(target_os = "macos")]
pub use macos::recovery_deps;
