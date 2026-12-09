//! The egui UI: popover, single-pane Settings and the HUD pill, one codebase
//! for macOS and Linux. A pure view over `cantrip_core::app::Control`: each
//! frame reads one snapshot and turns input into commands.
//!
//! Window model: the root viewport *is* the HUD pill (transparent, undecorated,
//! click-through, never focused, parked off-screen while `Hud::Hidden`). The
//! popover and the Settings window are immediate child viewports opened by
//! tray / launcher requests. Before the root's first paint eframe runs only
//! `App::logic`; opening a child asks for a painted pass with
//! `RequestPaintWhileHidden`.
//!
//! Where the platform offers a compositor-native HUD surface (Wayland
//! `wlr-layer-shell`), the pill is rendered to pixels by [`raster`] — the same
//! painting code and theme tokens — and shown there instead; the root window
//! then never shows the pill (it keeps only its accessible label).
//!
//! The HUD window is click-through except while a dismissible pill (a
//! failure, a notice: `Hud::is_dismissible`) is up: then it takes clicks, and
//! its `×` button, a click on the pill, or Escape dismiss it (the take stays
//! staged). `cantrip snapshot-ui <dir>` saves Cantrip's own windows as PNGs
//! (the HUD from its frame buffer; the popover and Settings by the same
//! painting code offscreen), with no screen-recording permission.

pub mod gallery;
pub mod hud;
pub mod popover;
pub mod raster;
pub mod settings;
pub mod theme;
pub mod widgets;

use crate::platform::raw_window::Raw;
use crate::platform::{HudFrame, NativeHud, UiPlatform, UiRequest, WindowInfo};
use cantrip_core::app::{Command, Control, UiSnapshot};
use cantrip_core::surface::Hud;
use eframe::egui::{self, Pos2, Vec2, ViewportBuilder, ViewportCommand, ViewportId};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static UI_CTX: OnceLock<egui::Context> = OnceLock::new();

/// What the UI shows right now, for `cantrip status` (read off the UI thread).
static POPOVER_OPEN: AtomicBool = AtomicBool::new(false);
static SETTINGS_OPEN: AtomicBool = AtomicBool::new(false);
static HUD_INTERACTIVE: AtomicBool = AtomicBool::new(false);
static WINDOWS: Mutex<Vec<WindowInfo>> = Mutex::new(Vec::new());
/// Runs if Quit has not ended the event loop in [`QUIT_GRACE`].
static QUIT_FALLBACK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
const QUIT_GRACE: Duration = Duration::from_secs(3);
/// A tray click right after the popover closed itself (it lost focus to the
/// very click) means "close", not "open again".
const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(400);
/// Longest wait for the HUD's frame-buffer screenshot.
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(3);

/// Install what Quit falls back to if the event loop does not end by itself
/// (finish staged audio, then exit the process).
pub fn set_quit_fallback(f: Box<dyn Fn() + Send + Sync>) {
    let _ = QUIT_FALLBACK.set(f);
}

/// The UI's own state for `cantrip status`: open windows, whether the HUD
/// takes clicks, and Cantrip's windows as the OS sees them.
pub fn state_json() -> serde_json::Value {
    let windows = WINDOWS.lock().map(|w| w.clone()).unwrap_or_default();
    serde_json::json!({
        "popover_open": POPOVER_OPEN.load(Ordering::SeqCst),
        "settings_open": SETTINGS_OPEN.load(Ordering::SeqCst),
        "hud_interactive": HUD_INTERACTIVE.load(Ordering::SeqCst),
        "windows": windows,
    })
}

/// Wake the UI from any thread (wire into the core's `notify`), so state
/// changes such as the HUD appearing repaint at once instead of on the next
/// idle poll.
pub fn wake() {
    if let Some(ctx) = UI_CTX.get() {
        ctx.request_repaint();
    }
}

/// Idle poll interval for tray / launcher requests when nothing is shown.
const IDLE_POLL: Duration = Duration::from_millis(200);
/// Repaint cadence while the HUD is animating (meter, timer, spinner).
const LIVE_POLL: Duration = Duration::from_millis(50);
const THEME_POLL: Duration = Duration::from_secs(2);
/// Distance of the HUD's bottom edge above the anchor (display bottom-centre).
const HUD_BOTTOM_MARGIN: f32 = 72.0;
/// Where the hidden HUD waits: off every display, still mapped, so eframe can
/// keep creating the popover and Settings windows (it cannot while its root
/// window is invisible). Click-through and never focusable either way.
const HUD_PARKED: Pos2 = Pos2::new(-4000.0, -4000.0);

/// Called once per UI pass on the main thread (hotkey re-registration,
/// Escape grab, tray state — platform work that must stay on the main thread).
pub type Tick = Box<dyn FnMut()>;

/// Run the UI event loop on the main thread until Quit.
/// `requests` carries tray / launcher / IPC activations.
pub fn run(
    control: Arc<dyn Control>,
    platform: Arc<dyn UiPlatform>,
    requests: Receiver<UiRequest>,
    tick: Tick,
) -> anyhow::Result<()> {
    // With a native HUD surface the root window never shows the pill: it is
    // a transparent, click-through window the platform keeps out of the way,
    // sized like the usual compositor minimum for floating windows (Sway's
    // 75×50) so the compositor never pads it with clickable area.
    let root_size = if platform.native_hud().is_some() {
        Vec2::new(75.0, 50.0)
    } else {
        Vec2::new(160.0, hud::PILL_H)
    };
    let hud_viewport = ViewportBuilder::default()
        .with_title("Cantrip HUD")
        .with_app_id("cantrip")
        .with_inner_size(root_size)
        .with_decorations(false)
        .with_transparent(true)
        .with_resizable(false)
        .with_always_on_top()
        .with_mouse_passthrough(true)
        .with_taskbar(false)
        .with_active(false)
        .with_has_shadow(false)
        .with_window_type(egui::X11WindowType::Notification)
        .with_override_redirect(true)
        // "Hidden" is parked off-screen (see `sync_hud`).
        .with_position(HUD_PARKED)
        .with_visible(false);
    let mut options = eframe::NativeOptions {
        viewport: hud_viewport,
        renderer: eframe::Renderer::Glow,
        centered: false,
        persist_window: false,
        ..Default::default()
    };
    crate::platform::event_loop_tweaks(&mut options);
    eframe::run_native(
        "cantrip",
        options,
        Box::new(move |cc| {
            let _ = UI_CTX.set(cc.egui_ctx.clone());
            let (sans, mono) = platform.system_fonts();
            let native = platform.native_hud();
            let raster = native
                .is_some()
                .then(|| raster::PillRaster::new(sans.clone(), mono.clone()));
            theme::install_fonts(&cc.egui_ctx, sans.clone(), mono.clone());
            let dark = platform.prefers_dark();
            theme::apply(&cc.egui_ctx, &theme::palette(dark));
            let raw = raw_of(cc.window_handle().ok().map(|h| h.as_raw()));
            platform.configure_hud(raw);
            let mut shell = Shell::new(control, platform, requests, raw, dark, tick);
            shell.fonts = (sans.clone(), mono.clone());
            if let (Some(n), Some(r)) = (native, raster) {
                eprintln!("[cantrip] HUD: wlr-layer-shell overlay");
                shell.native = Some(NativeShell {
                    hud: n,
                    raster: r,
                    last: None,
                });
            }
            Ok(Box::new(shell))
        }),
    )
    .map_err(|e| anyhow::anyhow!("UI event loop failed: {e}"))
}

#[allow(clippy::unnecessary_cast)] // Xlib window is c_ulong
fn raw_of(h: Option<RawWindowHandle>) -> Raw {
    match h {
        Some(RawWindowHandle::Xlib(h)) => Raw::X11(h.window as u64),
        Some(RawWindowHandle::Xcb(h)) => Raw::X11(h.window.get() as u64),
        Some(RawWindowHandle::Wayland(h)) => Raw::Wayland(h.surface.as_ptr() as usize),
        Some(RawWindowHandle::AppKit(h)) => Raw::AppKit(h.ns_view.as_ptr() as usize),
        _ => Raw::Unknown,
    }
}

struct Shell {
    /// System font bytes, for offscreen snapshots.
    fonts: (Option<Vec<u8>>, Option<Vec<u8>>),
    control: Arc<dyn Control>,
    platform: Arc<dyn UiPlatform>,
    requests: Receiver<UiRequest>,
    raw: Raw,
    dark: bool,
    theme_checked: Instant,
    snap: Option<UiSnapshot>,
    /// What the HUD window currently shows (`Hidden` = unmapped).
    hud_shown: Hud,
    hud_size: Vec2,
    popover: Child<popover::PopoverState>,
    settings: Child<settings::SettingsState>,
    quitting: bool,
    tick: Tick,
    /// The compositor-native HUD, when the session has one.
    native: Option<NativeShell>,
    /// The HUD window takes clicks (a dismissible pill is up).
    hud_interactive: bool,
    /// When the popover last closed itself (focus loss), for the tray toggle.
    popover_closed_at: Option<Instant>,
    /// A `snapshot-ui` request in flight.
    snapshot: Option<Snapshot>,
    windows_checked: Instant,
}

/// Where the HUD's screenshot callback leaves its result (file path or error).
type CaptureSlot = Arc<Mutex<Option<Result<String, String>>>>;

/// One `cantrip snapshot-ui` request: the HUD's frame buffer arrives by
/// callback; the manifest is written when it has (or on timeout).
struct Snapshot {
    dir: PathBuf,
    started: Instant,
    hud: Option<CaptureSlot>,
    files: Vec<serde_json::Value>,
}

/// The native HUD surface, its pill renderer and the last frame shown.
struct NativeShell {
    hud: Arc<dyn NativeHud>,
    raster: raster::PillRaster,
    last: Option<raster::Pixels>,
}

/// One child window's open/focus bookkeeping.
#[derive(Default)]
struct Child<S> {
    open: bool,
    just_opened: bool,
    focused_once: bool,
    height: f32,
    state: S,
}

impl<S: Default> Child<S> {
    fn open(&mut self) {
        if !self.open {
            self.open = true;
            self.just_opened = true;
            self.focused_once = false;
        } else {
            self.just_opened = true; // re-raise
        }
    }
    fn close(&mut self) {
        self.open = false;
        self.state = S::default();
    }
}

impl Shell {
    fn new(
        control: Arc<dyn Control>,
        platform: Arc<dyn UiPlatform>,
        requests: Receiver<UiRequest>,
        raw: Raw,
        dark: bool,
        tick: Tick,
    ) -> Self {
        Shell {
            fonts: (None, None),
            control,
            platform,
            requests,
            raw,
            dark,
            theme_checked: Instant::now(),
            snap: None,
            hud_shown: Hud::Hidden,
            hud_size: Vec2::new(160.0, hud::PILL_H),
            popover: Child {
                height: 300.0,
                ..Default::default()
            },
            settings: Child {
                height: 520.0,
                ..Default::default()
            },
            quitting: false,
            tick,
            native: None,
            hud_interactive: false,
            popover_closed_at: None,
            snapshot: None,
            windows_checked: Instant::now(),
        }
    }

    fn palette(&self) -> theme::Palette {
        theme::palette(self.dark)
    }

    fn handle(&mut self, ctx: &egui::Context, cmd: Command) {
        let quit = cmd == Command::Quit;
        self.control.send(cmd);
        if quit && !self.quitting {
            self.quitting = true;
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            ctx.request_repaint();
            // Quit always ends the process, even if the event loop never
            // gets to close its root window (idle, hidden, wedged).
            std::thread::spawn(|| {
                std::thread::sleep(QUIT_GRACE);
                eprintln!("[cantrip] quit: event loop still running; exiting");
                if let Some(f) = QUIT_FALLBACK.get() {
                    f();
                }
                std::process::exit(0);
            });
        }
    }

    /// One tray / launcher / IPC request.
    fn request(&mut self, ctx: &egui::Context, req: UiRequest) {
        match req {
            UiRequest::ShowPopover => self.popover.open(),
            UiRequest::TogglePopover => {
                let just_closed = self
                    .popover_closed_at
                    .is_some_and(|t| t.elapsed() < TOGGLE_DEBOUNCE);
                if self.popover.open {
                    self.close_popover();
                } else if !just_closed {
                    self.popover.open();
                }
            }
            UiRequest::ShowSettings => self.settings.open(),
            UiRequest::StartStopDictation => self.control.send(Command::ToggleDictation),
            UiRequest::CopyLastDictation => self.control.send(Command::CopyLastDictation),
            UiRequest::RetranscribeLast => self.control.send(Command::RetranscribeLast),
            UiRequest::DismissHud => self.control.dismiss_hud(),
            UiRequest::HudDemo { alarm } => self.control.send(Command::PreviewHud(if alarm {
                Hud::LoudError {
                    reason: "HUD check".into(),
                    take_id: String::new(),
                }
            } else {
                Hud::Notice("HUD check · click × to dismiss".into())
            })),
            UiRequest::SnapshotUi(dir) => self.start_snapshot(ctx, dir),
            UiRequest::Quit => self.handle(ctx, Command::Quit),
        }
    }

    fn close_popover(&mut self) {
        self.popover.close();
        self.popover_closed_at = Some(Instant::now());
    }

    /// Click-through for passive pills, clickable for dismissible ones.
    fn sync_interactive(&mut self, ctx: &egui::Context, hud: &Hud) {
        let want = hud::Close::for_hud(hud, self.native.is_none()) != hud::Close::None;
        if want == self.hud_interactive {
            return;
        }
        self.hud_interactive = want;
        HUD_INTERACTIVE.store(want, Ordering::SeqCst);
        // egui-winit's own flag first (so it never re-asserts the old
        // state), then the platform's direct window call.
        ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::MousePassthrough(!want));
        self.platform.set_hud_interactive(self.raw, want);
    }

    /// Begin `snapshot-ui`: write what can be drawn now, ask the HUD window
    /// for its frame buffer, and finish in [`Shell::poll_snapshot`].
    fn start_snapshot(&mut self, ctx: &egui::Context, dir: PathBuf) {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("[cantrip] snapshot-ui: cannot create folder ({})", e.kind());
            return;
        }
        let mut job = Snapshot {
            dir: dir.clone(),
            started: Instant::now(),
            hud: None,
            files: Vec::new(),
        };
        let snap = self.control.snapshot();
        let p = self.palette();
        let mut raster = raster::PillRaster::new(self.fonts.0.clone(), self.fonts.1.clone());
        let scale = ctx
            .native_pixels_per_point()
            .unwrap_or(1.0)
            .round()
            .max(1.0) as u32;
        if self.popover.open {
            let mut st = popover::PopoverState::default();
            let px = raster.render_surface(&p, scale, Vec2::new(popover::WIDTH, 2000.0), |ui| {
                let r = popover_frame(ui, &p, &snap, &mut st);
                Vec2::new(popover::WIDTH, r.1)
            });
            job.files.push(save_snapshot(
                &dir,
                "popover.png",
                &px,
                "offscreen-same-code",
            ));
        }
        if self.settings.open {
            let mut st = settings::SettingsState::default();
            let platform = self.platform.clone();
            let px = raster.render_surface(&p, scale, Vec2::new(settings::WIDTH, 2000.0), |ui| {
                let r = egui::Frame::new()
                    .fill(p.bg)
                    .show(ui, |ui| {
                        ui.set_width(settings::WIDTH);
                        settings::show(ui, &p, &snap, &mut st, platform.as_ref());
                    })
                    .response
                    .rect;
                Vec2::new(settings::WIDTH, r.bottom())
            });
            job.files.push(save_snapshot(
                &dir,
                "settings.png",
                &px,
                "offscreen-same-code",
            ));
        }
        if self.hud_shown != Hud::Hidden {
            if let Some(n) = &self.native {
                // Layer-shell HUD: its pixels are ours already.
                if let Some(px) = &n.last {
                    job.files
                        .push(save_snapshot(&dir, "hud.png", px, "layer-shell-buffer"));
                }
            } else {
                let slot = Arc::new(Mutex::new(None));
                let out = slot.clone();
                let path = dir.join("hud.png");
                let size = self.hud_size;
                // The frame buffer is physical pixels; the pill size is points.
                let ppp = ctx.pixels_per_point();
                ctx.send_viewport_cmd_to(
                    ViewportId::ROOT,
                    ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                        let result = save_color_image(&img, size, ppp, &path)
                            .map(|_| path.display().to_string());
                        *out.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
                        wake();
                    })),
                );
                ctx.request_repaint_of(ViewportId::ROOT);
                job.hud = Some(slot);
            }
        }
        self.snapshot = Some(job);
        self.poll_snapshot();
    }

    /// Write the manifest once the HUD capture is in (or timed out).
    fn poll_snapshot(&mut self) {
        let Some(job) = &mut self.snapshot else {
            return;
        };
        if let Some(slot) = &job.hud {
            let done = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
            match done {
                Some(Ok(path)) => {
                    job.files.push(serde_json::json!({
                        "file": path, "surface": "hud", "source": "window-frame-buffer"
                    }));
                    job.hud = None;
                }
                Some(Err(e)) => {
                    job.files
                        .push(serde_json::json!({ "surface": "hud", "error": e }));
                    job.hud = None;
                }
                None if job.started.elapsed() < SNAPSHOT_TIMEOUT => return,
                None => {
                    job.files.push(serde_json::json!({
                        "surface": "hud", "error": "no frame within 3 s"
                    }));
                    job.hud = None;
                }
            }
        }
        let job = self.snapshot.take().expect("checked above");
        let snap = self.control.snapshot();
        let manifest = serde_json::json!({
            "hud": hud::describe(&snap.hud),
            "hud_dismissible": snap.hud.is_dismissible(),
            "recovery_rows": snap.recovery.iter().count() + snap.other_takes.len(),
            "ui": state_json(),
            "files": job.files,
        });
        let path = job.dir.join("snapshot.json");
        if let Err(e) = std::fs::write(&path, format!("{manifest:#}\n")) {
            eprintln!(
                "[cantrip] snapshot-ui: cannot write manifest ({})",
                e.kind()
            );
        }
    }

    /// Show, update or hide the native HUD surface to match `hud`. `false`
    /// when there is none (or it just failed: the HUD window takes over).
    fn sync_native_hud(&mut self, ctx: &egui::Context, hud: &Hud, level: f32) -> bool {
        let p = self.palette();
        let Some(n) = self.native.as_mut() else {
            return false;
        };
        let ok = if *hud == Hud::Hidden {
            n.last = None;
            self.hud_shown == Hud::Hidden || n.hud.present(None)
        } else {
            let px = n.raster.render(hud, level, &p, n.hud.scale());
            if n.last.as_ref() == Some(&px) {
                true
            } else {
                let frame = HudFrame {
                    width: px.width,
                    height: px.height,
                    scale: px.scale,
                    argb: px.argb.clone(),
                    bottom_margin: HUD_BOTTOM_MARGIN as u32,
                };
                n.last = Some(px);
                n.hud.present(Some(frame))
            }
        };
        if !ok {
            eprintln!("[cantrip] HUD: layer-shell surface lost; using the HUD window");
            self.native = None;
            self.hud_shown = Hud::Hidden;
            return false;
        }
        if *hud != Hud::Hidden {
            self.hud_size = hud::pill_size(ctx, hud, hud::Close::None);
        }
        self.hud_shown = hud.clone();
        true
    }

    /// Show, resize, move or park the HUD window to match `hud`.
    fn sync_hud(&mut self, ctx: &egui::Context, hud: &Hud, level: f32) {
        self.sync_interactive(ctx, hud);
        if self.sync_native_hud(ctx, hud, level) {
            return;
        }
        if *hud == Hud::Hidden {
            if self.hud_shown != Hud::Hidden {
                ctx.send_viewport_cmd_to(
                    ViewportId::ROOT,
                    ViewportCommand::OuterPosition(HUD_PARKED),
                );
                self.platform.show_hud(self.raw, false);
                self.hud_shown = Hud::Hidden;
            }
            return;
        }
        let size = hud::pill_size(ctx, hud, hud::Close::for_hud(hud, true));
        let was_hidden = self.hud_shown == Hud::Hidden;
        if was_hidden || size != self.hud_size {
            self.hud_size = size;
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::InnerSize(size));
            let ppp = ctx.native_pixels_per_point().unwrap_or(1.0);
            self.platform.shape_hud(
                self.raw,
                (size.x * ppp).round() as u32,
                (size.y * ppp).round() as u32,
            );
            let scale = ctx.native_pixels_per_point().unwrap_or(1.0).max(0.1);
            let anchor = self
                .platform
                .hud_anchor()
                .map(|(x, y)| (x / scale, y / scale));
            let (ax, ay) = anchor.unwrap_or_else(|| {
                let m = ctx
                    .input(|i| i.viewport().monitor_size)
                    .unwrap_or(Vec2::new(1280.0, 800.0));
                (m.x / 2.0, m.y)
            });
            let pos = Pos2::new(
                (ax - size.x / 2.0).round(),
                (ay - HUD_BOTTOM_MARGIN - size.y).round(),
            );
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::OuterPosition(pos));
        }
        if was_hidden {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
            self.platform.show_hud(self.raw, true);
        }
        self.hud_shown = hud.clone();
    }

    fn show_popover(&mut self, ctx: &egui::Context, snap: &UiSnapshot) {
        let p = self.palette();
        let id = ViewportId::from_hash_of("cantrip-popover");
        let monitor = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1280.0, 800.0));
        let size = Vec2::new(popover::WIDTH, self.popover.height);
        let builder = ViewportBuilder::default()
            .with_title("Cantrip")
            .with_app_id("cantrip")
            .with_inner_size(size)
            .with_position(Pos2::new(monitor.x - popover::WIDTH - 12.0, 36.0))
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_taskbar(false);
        let just_opened = std::mem::take(&mut self.popover.just_opened);
        let mut actions = Vec::new();
        let mut measured = self.popover.height;
        let mut lost_focus = false;
        let mut focused = None;
        let mut close_req = false;
        let st = &mut self.popover.state;
        ctx.show_viewport_immediate(id, builder, |ui, _class| {
            if just_opened {
                ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
            }
            close_req = ui.input(|i| i.viewport().close_requested());
            focused = ui.input(|i| i.viewport().focused);
            lost_focus = focused == Some(false);
            (actions, measured) = popover_frame(ui, &p, snap, st);
            if quit_shortcut(ui) {
                actions.push(popover::Action::Send(Command::Quit));
            }
            if (measured - size.y).abs() > 0.5 {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                        popover::WIDTH,
                        measured,
                    )));
            }
        });
        self.popover.height = measured;
        if focused == Some(true) {
            self.popover.focused_once = true;
        }
        for a in actions {
            match a {
                popover::Action::Send(cmd) => self.handle(ctx, cmd),
                popover::Action::OpenSettings => self.settings.open(),
                popover::Action::Close => self.popover.close(),
            }
        }
        if close_req || (lost_focus && self.popover.focused_once) {
            self.close_popover();
        }
    }

    fn show_settings(&mut self, ctx: &egui::Context, snap: &UiSnapshot) {
        let p = self.palette();
        let id = ViewportId::from_hash_of("cantrip-settings");
        let size = Vec2::new(settings::WIDTH, self.settings.height);
        let monitor = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(Vec2::new(1280.0, 800.0));
        let builder = ViewportBuilder::default()
            .with_title("Cantrip Settings")
            .with_position(Pos2::new(
                ((monitor.x - settings::WIDTH) / 2.0).max(0.0).round(),
                ((monitor.y - self.settings.height) / 3.0).max(0.0).round(),
            ))
            .with_app_id("cantrip")
            .with_inner_size(size)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_minimize_button(false);
        let just_opened = std::mem::take(&mut self.settings.just_opened);
        let platform = self.platform.clone();
        let mut cmds = Vec::new();
        let mut measured = self.settings.height;
        let mut close_req = false;
        let st = &mut self.settings.state;
        ctx.show_viewport_immediate(id, builder, |ui, _class| {
            if just_opened {
                ui.ctx().send_viewport_cmd(ViewportCommand::Focus);
            }
            close_req = ui.input(|i| i.viewport().close_requested());
            if quit_shortcut(ui) {
                cmds.push(Command::Quit);
            }
            egui::Frame::new().fill(p.bg).show(ui, |ui| {
                ui.set_width(settings::WIDTH);
                cmds.extend(settings::show(ui, &p, snap, st, platform.as_ref()));
                measured = ui.min_rect().height();
            });
            if (measured - size.y).abs() > 0.5 {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                        settings::WIDTH,
                        measured,
                    )));
            }
        });
        self.settings.height = measured;
        for c in cmds {
            self.handle(ctx, c);
        }
        if close_req {
            self.settings.close();
        }
    }
}

impl eframe::App for Shell {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        (self.tick)();
        while let Ok(req) = self.requests.try_recv() {
            self.request(ctx, req);
        }
        if self.windows_checked.elapsed() >= Duration::from_millis(250) {
            self.windows_checked = Instant::now();
            let windows = self.platform.cantrip_windows();
            if let Ok(mut w) = WINDOWS.lock() {
                *w = windows;
            }
        }
        if self.theme_checked.elapsed() >= THEME_POLL {
            self.theme_checked = Instant::now();
            let dark = self.platform.prefers_dark();
            if dark != self.dark {
                self.dark = dark;
                theme::apply(ctx, &self.palette());
            }
        }
        let snap = self.control.snapshot();
        let hud = if self.quitting {
            Hud::Hidden
        } else {
            snap.hud.clone()
        };
        if matches!(hud, Hud::DeadMicAlarm { .. })
            && !matches!(self.hud_shown, Hud::DeadMicAlarm { .. })
        {
            crate::platform::sound_alarm();
        }
        self.sync_hud(ctx, &hud, snap.level);
        let live = hud != Hud::Hidden;
        self.snap = Some(snap);
        POPOVER_OPEN.store(self.popover.open, Ordering::SeqCst);
        SETTINGS_OPEN.store(self.settings.open, Ordering::SeqCst);
        if self.snapshot.is_some() {
            self.poll_snapshot();
            ctx.request_repaint_after(LIVE_POLL);
        }
        if self.popover.open || self.settings.open {
            // Child windows are painted from the root's pass, which eframe
            // skips while the HUD (root) is hidden unless asked.
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint_after(LIVE_POLL);
        } else {
            ctx.request_repaint_after(if live { LIVE_POLL } else { IDLE_POLL });
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let Some(snap) = self.snap.clone() else {
            return;
        };
        let p = self.palette();
        if self.hud_shown != Hud::Hidden {
            let hud = self.hud_shown.clone();
            let origin = ui.max_rect().min;
            let close = hud::Close::for_hud(&hud, self.native.is_none());
            let close_hovered = close != hud::Close::None
                && ui.input(|i| i.pointer.hover_pos()).is_some_and(|pos| {
                    hud::close_rect(egui::Rect::from_min_size(origin, self.hud_size)).contains(pos)
                });
            let close = match close {
                hud::Close::Shown { .. } => hud::Close::Shown {
                    hovered: close_hovered,
                },
                none => none,
            };
            let rect = if self.native.is_some() {
                // Shown by the native surface; keep the accessible label.
                egui::Rect::from_min_size(origin, self.hud_size)
            } else {
                hud::paint_pill_within(
                    ui,
                    &p,
                    origin,
                    &hud,
                    snap.level,
                    close,
                    ui.max_rect().width(),
                )
            };
            let desc = hud::describe(&hud);
            let dismissible = close != hud::Close::None;
            let sense = if dismissible {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let response = ui.allocate_rect(rect, sense);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &desc));
            if dismissible {
                let close_rect = hud::close_rect(rect);
                let close_resp = ui.interact(
                    close_rect,
                    response.id.with("dismiss"),
                    egui::Sense::click(),
                );
                close_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, hud::CLOSE_LABEL)
                });
                let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if close_hovered || response.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                // `×`, a click anywhere on the pill, or Escape: hide it now;
                // the take stays staged for Re-Transcribe.
                if close_resp.clicked() || response.clicked() || escape {
                    self.control.dismiss_hud();
                    ctx.request_repaint();
                }
            }
            if hud.tone() == cantrip_core::surface::Tone::Alarm {
                ctx.accesskit_node_builder(response.id, |node| {
                    node.set_role(egui::accesskit::Role::Alert);
                    node.set_live(egui::accesskit::Live::Assertive);
                });
            }
        }
        if self.popover.open {
            self.show_popover(&ctx, &snap);
        }
        if self.settings.open {
            self.show_settings(&ctx, &snap);
        }
    }
}

/// The popover's framed content (shared by the live window and snapshots):
/// its actions and measured outer height.
fn popover_frame(
    ui: &mut egui::Ui,
    p: &theme::Palette,
    snap: &UiSnapshot,
    st: &mut popover::PopoverState,
) -> (Vec<popover::Action>, f32) {
    let mut actions = Vec::new();
    let mut measured = 0.0;
    egui::Frame::new()
        .fill(p.bg)
        .stroke(egui::Stroke::new(1.0, p.hairline))
        .inner_margin(egui::Margin::symmetric(6, 8))
        .show(ui, |ui| {
            ui.set_width(popover::WIDTH - 14.0);
            actions = popover::show(ui, p, snap, st);
            measured = ui.min_rect().height() + 16.0 + 2.0;
        });
    (actions, measured)
}

/// ⌘Q (Ctrl+Q off macOS) in a focused Cantrip window quits, like the menu's
/// Quit Cantrip.
fn quit_shortcut(ui: &egui::Ui) -> bool {
    ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Q))
}

/// Save one offscreen-rendered surface; its manifest entry.
fn save_snapshot(
    dir: &std::path::Path,
    name: &str,
    px: &raster::Pixels,
    source: &str,
) -> serde_json::Value {
    let path = dir.join(name);
    let surface = name.trim_end_matches(".png");
    match image::save_buffer(
        &path,
        &raster::to_rgba(px),
        px.width,
        px.height,
        image::ColorType::Rgba8,
    ) {
        Ok(()) => serde_json::json!({
            "file": path, "surface": surface, "source": source,
            "width": px.width, "height": px.height,
        }),
        Err(e) => serde_json::json!({ "surface": surface, "error": e.to_string() }),
    }
}

/// Save the HUD window's frame buffer, cropped to the pill (`size` logical).
fn save_color_image(
    img: &egui::ColorImage,
    size: Vec2,
    pixels_per_point: f32,
    path: &std::path::Path,
) -> Result<(), String> {
    let [w, h] = img.size;
    let scale = pixels_per_point.max(1.0);
    let cw = ((size.x * scale).round() as usize).clamp(1, w.max(1));
    let ch = ((size.y * scale).round() as usize).clamp(1, h.max(1));
    let mut rgba = Vec::with_capacity(cw * ch * 4);
    for y in 0..ch.min(h) {
        for x in 0..cw.min(w) {
            let [r, g, b, a] = img.pixels[y * w + x].to_srgba_unmultiplied();
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    image::save_buffer(
        path,
        &rgba,
        cw.min(w) as u32,
        ch.min(h) as u32,
        image::ColorType::Rgba8,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retina_hud_screenshot_keeps_the_full_physical_pill() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hud.png");
        // A 278×32 pt pill on a 2× display: a 556×64 px frame buffer.
        let img = egui::ColorImage::new([556, 64], vec![egui::Color32::RED; 556 * 64]);
        save_color_image(&img, Vec2::new(278.0, 32.0), 2.0, &path).unwrap();
        let saved = image::open(&path).unwrap();
        assert_eq!(
            (saved.width(), saved.height()),
            (556, 64),
            "not cropped to points"
        );
        save_color_image(&img, Vec2::new(278.0, 32.0), 1.0, &path).unwrap();
        let saved = image::open(&path).unwrap();
        assert_eq!((saved.width(), saved.height()), (278, 32));
    }
}
