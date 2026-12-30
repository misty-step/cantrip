//! A separate click-through popover for errors and actions that need the
//! speaker's attention (for example, confirming a long recording's discard).
//! The dictation indicator is a different surface. It supplies placement
//! only; no transcript or progress data reaches this popover.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rune::{
    Anim, Cx, El, OverlayHandle, OverlayOptions, OverlayPlacement, OverlaySpec, ScreenEdge, row,
    text,
};

use super::controls::Paint;

/// The overlay's size: room for about a dozen words on one line.
pub(crate) const SIZE: (f32, f32) = (560.0, 44.0);
/// The plate's height inside the overlay.
const PLATE_H: f32 = 32.0;
/// The overlay's room around the plate, across its height.
const PAD: f32 = (SIZE.1 - PLATE_H) / 2.0;
/// How long a failure notice stays beside the HUD.
const FAILURE_VISIBLE: Duration = Duration::from_secs(6);

enum Notice {
    Warning(String),
    Info(String),
}

#[derive(Default)]
pub(crate) struct Plate {
    notice: Option<Notice>,
}

#[derive(Default)]
struct NoticeTimer {
    expires_at: Option<Instant>,
}

impl NoticeTimer {
    fn show(&mut self, now: Instant, visible: Duration) -> Instant {
        let deadline = now + visible;
        self.expires_at = Some(deadline);
        deadline
    }

    fn capture_started(&mut self) -> bool {
        self.expires_at.take().is_some()
    }

    fn expire(&mut self, deadline: Instant, now: Instant) -> bool {
        if self.expires_at != Some(deadline) || now < deadline {
            return false;
        }
        self.expires_at = None;
        true
    }
}

/// Where the plate starts, just past the HUD.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Spot {
    /// This far from the edge that the HUD is on, on the HUD's display
    /// (`rune_hud::display`).
    Edge(ScreenEdge, f32),
    /// At `y` in Rune's global space (points from the primary display's
    /// top-left, y down), centred on `x`; the plate hangs down from `y`
    /// when `below`, else rises from it.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Global { x: f32, y: f32, below: bool },
}

impl Spot {
    /// The overlay's placement for the plate to start at this spot.
    fn placement(self) -> OverlayPlacement {
        match self {
            Self::Edge(edge, margin) => OverlayPlacement::Edge {
                edge,
                margin: margin - PAD,
                align: rune::Align::Center,
                inset: 0.0,
            },
            Self::Global { x, y, below } => OverlayPlacement::Rect {
                x: x - SIZE.0 / 2.0,
                y: if below { y - PAD } else { y - SIZE.1 + PAD },
                width: SIZE.0,
                height: SIZE.1,
            },
        }
    }

    /// Places `overlay` for the plate to start at this spot.
    fn apply(self, overlay: &OverlayHandle<Plate>) {
        // Off macOS the HUD is placed with `place`, which picks the display
        // again and measures from the same edge of its work area (above the
        // Windows taskbar), so the plate is placed the same way and never
        // lands under the HUD (#797).
        #[cfg(not(target_os = "macos"))]
        if let Self::Edge(edge, margin) = self {
            overlay.set_placement(None);
            overlay.place(edge, margin - PAD);
            return;
        }
        overlay.set_placement(Some(self.placement()));
    }
}

/// The plate's overlay, once installed.
static POPOVER: OnceLock<OverlayHandle<Plate>> = OnceLock::new();

/// Where the plate goes, kept for a failure notice that appears after
/// installation.
static PLACE: OnceLock<Place> = OnceLock::new();

/// The current failure notice, which a timer thread dismisses.
static NOTICE: Mutex<NoticeTimer> = Mutex::new(NoticeTimer { expires_at: None });

/// The timer thread's queue: each newer notice's deadline supersedes the
/// one before it.
static TIMER: OnceLock<Sender<Instant>> = OnceLock::new();

fn notice() -> std::sync::MutexGuard<'static, NoticeTimer> {
    NOTICE.lock().unwrap_or_else(|error| error.into_inner())
}

/// Moves a shown plate to the display under the pointer when it changed
/// (`rune_hud`'s follow, #807).
#[cfg(not(target_os = "macos"))]
pub(crate) fn refollow_pointer() {
    if let Some(overlay) = POPOVER.get() {
        overlay.refollow_pointer();
    }
}

/// Where the plate goes. Called on the app's thread each time the plate
/// appears, so it may read the screen.
pub(crate) type Place = fn() -> Spot;

/// Install independently from the animated recording indicator.
pub(crate) fn install<S: 'static>(app: &mut rune::App<S>, place: Place) {
    let spec = OverlaySpec {
        name: crate::desktop::i18n::brand("Hex notice"),
        size: SIZE,
        // Placed for real each time it appears.
        edge: ScreenEdge::Top,
        margin: 0.0,
        align: rune::Align::Center,
        inset: 0.0,
        interactive: false,
        view,
    }
    .options(OverlayOptions {
        prewarm: true,
        #[cfg(not(target_os = "macos"))]
        display: crate::rune_hud::display(),
        ..Default::default()
    })
    .exclusive_zone(rune::ExclusiveZone::Ignore)
    // Hidden, it holds no GPU surface (nor, on Windows, a window), so it
    // never passes for a game to capture tools (#1308).
    .release_gpu_when_hidden();
    let overlay = app.overlay(spec, Plate::default());
    let _ = POPOVER.set(overlay);
    let _ = PLACE.set(place);
}

/// Explain a failed dictation until the next capture or the notice timeout.
pub(crate) fn show_failure(message: &str) {
    let message = crate::desktop::activity::failure_explanation(message);
    show_warning(message.to_owned(), FAILURE_VISIBLE);
}

/// Shows `message` on the same plate for `visible`, so a first cancel press
/// says the next one discards the dictation.
pub(crate) fn show_notice(message: String, visible: Duration) {
    show_for(Notice::Info(message), visible);
}

pub(crate) fn show_warning(message: String, visible: Duration) {
    show_for(Notice::Warning(message), visible);
}

fn show_for(message: Notice, visible: Duration) {
    let (Some(overlay), Some(place)) = (POPOVER.get(), PLACE.get().copied()) else {
        return;
    };
    let deadline = {
        // Queue in the same order as the deadlines are recorded, even when
        // notifications arrive concurrently from different workers.
        let mut timer = notice();
        let deadline = timer.show(Instant::now(), visible);
        schedule(deadline);
        deadline
    };
    let handle = overlay.clone();
    overlay.update(move |plate, tx| {
        // An older request may be queued behind a dismissal or replacement.
        if notice().expires_at != Some(deadline) {
            return;
        }
        let opening = plate.notice.replace(message).is_none();
        tx.instant();
        if opening {
            place().apply(&handle);
            handle.show();
        }
    });
}

/// A fresh capture dismisses the previous notice.
pub(crate) fn capture_started() {
    dismiss_notice();
}

/// Hides a failure notice at once, as a confirmed cancel does.
pub(crate) fn dismiss_failure() {
    dismiss_notice();
}

fn dismiss_notice() {
    let cleared = { notice().capture_started() };
    if cleared {
        hide_if_clear();
    }
}

/// Start the timer thread only on the first notice.
fn schedule(deadline: Instant) {
    let sender = TIMER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("hex-failure-notice".into())
            .spawn(move || run_timer(receiver));
        sender
    });
    let _ = sender.send(deadline);
}

fn run_timer(receiver: Receiver<Instant>) {
    while let Ok(mut deadline) = receiver.recv() {
        loop {
            let now = Instant::now();
            if now >= deadline {
                hide_expired(deadline);
                break;
            }
            match receiver.recv_timeout(deadline - now) {
                Ok(newer) => deadline = newer,
                Err(RecvTimeoutError::Timeout) => {
                    hide_expired(deadline);
                    break;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn hide_expired(deadline: Instant) {
    let expired = { notice().expire(deadline, Instant::now()) };
    if expired {
        hide_if_clear();
    }
}

fn hide_if_clear() {
    let Some(overlay) = POPOVER.get() else {
        return;
    };
    let handle = overlay.clone();
    overlay.update(move |plate, tx| {
        // A failure that arrived after this deadline keeps its notice.
        if notice().expires_at.is_some() {
            return;
        }
        if plate.notice.take().is_some() {
            tx.instant();
            handle.fade_out(FADE);
        }
    });
}

const FADE: Duration = Duration::from_millis(150);

fn notice_line(notice: &Notice, dark: bool, hair: f32) -> El {
    let kit = super::cantrip_theme::kit(dark);
    let c = &kit.c;
    let line = row()
        .key("plate")
        .h(PLATE_H)
        .max_w(SIZE.0 - 8.)
        .center_y()
        .gap(8.)
        .px(12.)
        .radius(kit.radius.md)
        .fill(c.bg_base)
        .border(hair, c.border_muted);
    let (key, mark, message) = match notice {
        Notice::Warning(message) => (
            "failure",
            rune::icon(&rune_theme_opencode::icons::WARNING_BOLD, 16.).color(c.icon_accent),
            message,
        ),
        Notice::Info(message) => (
            "info",
            rune::icon(&super::icons::SPARKLES_OUTLINE, 16.).color(c.icon_muted),
            message,
        ),
    };
    line.child(mark).child(
        text(message.clone())
            .key(key)
            .truncate()
            .shrink()
            .font(kit.ty.ui_medium)
            .color(c.text_base),
    )
}

fn view(plate_state: &Plate, cx: &mut Cx<Plate>) -> El {
    let p = Paint::new(cx.system_dark(), cx.env().scale);
    let root = row()
        .key("dictation-notice")
        .w_full()
        .h_full()
        .center()
        .px(4.0)
        .hover_motion_within(Anim::INSTANT, Anim::INSTANT);
    root.children(
        plate_state
            .notice
            .as_ref()
            .map(|message| notice_line(message, cx.system_dark(), p.hair)),
    )
}

#[cfg(test)]
mod tests {
    use rune::Runtime;
    use rune::text::TextSystem;

    use super::*;

    #[test]
    fn a_failure_notice_lasts_six_seconds() {
        let start = Instant::now();
        let mut notice = NoticeTimer::default();
        let deadline = notice.show(start, FAILURE_VISIBLE);
        assert_eq!(notice.expires_at, Some(deadline));
        assert!(!notice.expire(deadline, start + FAILURE_VISIBLE - Duration::from_millis(1)));
        assert!(notice.expire(deadline, start + FAILURE_VISIBLE));
        assert_eq!(notice.expires_at, None);
    }

    #[test]
    fn a_new_capture_dismisses_a_failure_notice_at_once() {
        let start = Instant::now();
        let mut notice = NoticeTimer::default();
        let deadline = notice.show(start, FAILURE_VISIBLE);
        assert!(notice.capture_started());
        assert_eq!(notice.expires_at, None);
        assert!(!notice.capture_started());
        assert!(
            !notice.expire(deadline, start + FAILURE_VISIBLE),
            "the old deadline cannot dismiss a later notice"
        );
    }

    #[test]
    fn only_a_notices_own_deadline_dismisses_it() {
        let start = Instant::now();
        let mut notice = NoticeTimer::default();
        let older = notice.show(start, FAILURE_VISIBLE);
        let newer = notice.show(start + Duration::from_secs(1), FAILURE_VISIBLE);
        assert!(!notice.expire(older, start + FAILURE_VISIBLE));
        assert_eq!(notice.expires_at, Some(newer));
        assert!(notice.expire(newer, start + Duration::from_secs(1) + FAILURE_VISIBLE));
        assert_eq!(notice.expires_at, None);
    }

    fn runtime_plate(plate: Plate, dark: bool) -> Runtime<Plate> {
        let mut rt = crate::rune_ui::offscreen::runtime(
            plate,
            view,
            SIZE,
            rune::Env {
                system_dark: dark,
                scale: 2.0,
            },
            TextSystem::new(
                &crate::rune_ui::manaburn_fonts::FONTS,
                crate::rune_ui::manaburn_fonts::FAMILIES,
            ),
        );
        rt.settle_all();
        rt.frame(0.0);
        rt
    }

    fn rect(rt: &Runtime<Plate>, key: &str) -> Option<[f32; 4]> {
        rt.elements()
            .into_iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(key))
            .map(|e| e.rect)
    }

    #[test]
    fn a_spot_places_the_plate_just_past_the_hud() {
        assert_eq!(
            Spot::Edge(ScreenEdge::Bottom, 50.0).placement(),
            OverlayPlacement::Edge {
                edge: ScreenEdge::Bottom,
                margin: 50.0 - PAD,
                align: rune::Align::Center,
                inset: 0.0,
            }
        );
        let rect = |below| match (Spot::Global {
            x: 700.0,
            y: 100.0,
            below,
        })
        .placement()
        {
            OverlayPlacement::Rect { x, y, width, .. } => (x, y, width),
            other => panic!("{other:?}"),
        };
        // Centred on the HUD; the plate's top edge at the spot when hanging
        // below it, its bottom edge at the spot when rising above it.
        assert_eq!(rect(true), (700.0 - SIZE.0 / 2.0, 100.0 - PAD, SIZE.0));
        assert_eq!(
            rect(false),
            (700.0 - SIZE.0 / 2.0, 100.0 - PAD - PLATE_H, SIZE.0)
        );
    }

    fn example(name: &str, dark: bool) -> Runtime<Plate> {
        let notice = match name {
            "failure" => {
                Notice::Warning("No microphone is available. Connect a microphone.".into())
            }
            "info" => Notice::Info(
                "Audio file copied. Paste it into an app that accepts WAV files.".into(),
            ),
            _ => panic!("unknown notice"),
        };
        runtime_plate(
            Plate {
                notice: Some(notice),
            },
            dark,
        )
    }

    #[test]
    fn only_a_notice_opens_the_popover() {
        for dark in [false, true] {
            let blank = runtime_plate(Plate::default(), dark);
            assert!(rect(&blank, "plate").is_none());
            for name in ["failure", "info"] {
                let rt = example(name, dark);
                let [x, _, w, _] = rect(&rt, "plate").unwrap();
                assert!(x >= 0. && x + w <= SIZE.0);
                assert!(rect(&rt, name).is_some());
                assert!(rect(&rt, "progress").is_none());
            }
        }
    }

    #[test]
    #[ignore = "set HEX_NOTICE_SNAPS to a folder; needs a GPU"]
    fn snapshots() {
        let folder = std::path::PathBuf::from(std::env::var("HEX_NOTICE_SNAPS").unwrap());
        let gpu = rune::render::Gpu::try_new(rune::render::Gpu::instance(), None).unwrap();
        for name in ["failure", "info"] {
            for dark in [false, true] {
                let mut rt = example(name, dark);
                let (w, h) = ((SIZE.0 * 2.0) as u32, (SIZE.1 * 2.0) as u32);
                let mut renderer = crate::rune_ui::offscreen::renderer(&gpu.device);
                let target = crate::rune_ui::offscreen::target(&gpu.device, w, h);
                renderer.upload_images(&gpu.device, &gpu.queue, &mut rt.images);
                renderer.prepare(
                    &gpu.device,
                    &gpu.queue,
                    &mut rt.text.atlas,
                    &rt.instances,
                    (w, h),
                );
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                // A desktop grey behind the clear overlay.
                let backdrop = if dark { 0.08 } else { 0.62 };
                renderer.draw(
                    &mut encoder,
                    &target.view,
                    [backdrop, backdrop, backdrop, 1.0],
                );
                target.copy(&mut encoder);
                gpu.queue.submit([encoder.finish()]);
                let theme = if dark { "dark" } else { "light" };
                let path = folder.join(format!("rune-cantrip-notice-{name}-{theme}.png"));
                rune::render::write_png(&path, w, h, &target.read(&gpu.device)).unwrap();
            }
        }
    }
}
