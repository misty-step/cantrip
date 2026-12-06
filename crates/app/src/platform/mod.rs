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

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(any(target_os = "macos", test))]
pub mod macos_logic;

pub fn models_root() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        crate::home().join("Library/Application Support/cantrip/models")
    }
    #[cfg(target_os = "linux")]
    {
        cantrip_core::staging::Staging::default_root().with_file_name("models")
    }
}

/// How the registered shortcut reports presses on this session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyMode {
    /// Press and release reported: hold-to-talk and tap-to-toggle.
    PressRelease,
    /// Activation only (some Wayland portals): tap-to-toggle.
    #[cfg_attr(target_os = "macos", allow(dead_code))] // Wayland portals only
    ActivationOnly,
}

/// The one global shortcut plus Escape-during-a-take.
pub trait Hotkeys: Send {
    /// (Re)register `chord`; events go to `sink`. Replaces any earlier chord.
    fn register(&mut self, chord: &Chord, sink: Sender<KeyEvent>) -> Result<HotkeyMode, String>;
    /// Grab Escape only while a take is active (`KeyEvent::Escape` to the sink).
    fn set_escape_grab(&mut self, active: bool);
    /// The mechanism, for the startup log (e.g. `x11-grab`, `sway-ipc`).
    fn backend(&self) -> &'static str {
        "native"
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

/// Requests from the tray / launcher / IPC to the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiRequest {
    ShowPopover,
    ShowSettings,
    HudPreview,
    ToggleDictation,
    /// Quit like the Quit control (a termination signal).
    Quit,
}

/// Status-area icon. Activation (click) sends `UiRequest::ShowPopover`.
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
    /// Centre of the requested edge of the work area of the display under the pointer, in
    /// *physical* pixels of the global desktop, if known. The UI converts with
    /// its window's own scale factor.
    fn hud_anchor(&self, _top: bool) -> Option<(f32, f32)> {
        None
    }
    /// Place the window in native screen coordinates when the platform supports it.
    fn position_hud(&self, _raw: raw_window::Raw, _size: (f32, f32), _top: bool) -> Option<()> {
        None
    }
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
/// little-endian, placed at the selected edge of the
/// bottom of the usable area.
#[derive(Clone, Debug)]
#[cfg_attr(target_os = "macos", allow(dead_code))] // read by the Wayland layer-shell HUD
pub struct HudFrame {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub argb: Vec<u8>,
    pub top: bool,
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
