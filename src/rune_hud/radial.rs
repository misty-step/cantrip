//! A transient picker above the HUD. Only this overlay takes keys. Its transparent
//! surround catches a second click on the signal or a click outside the fan.
mod view;

use super::Hud;
use crate::dictation::{DictationFlavour, indicator::ListeningOutput};
use crate::rune_ui::notices::Spot;
use rune::{
    Key, KeyEvent, OverlayHandle, OverlayInput, OverlayOptions, OverlayPlacement, OverlaySpec, Tx,
};
use std::sync::{
    OnceLock,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
#[cfg(not(target_os = "macos"))]
use std::time::Instant;

#[cfg(target_os = "macos")]
use crate::recognition::output_menu::{self, Menu as Take};

/// A fresh slot per local recording. The listener reads it at release before
/// taking context and building the job. Late clicks cannot reach another take.
#[cfg(not(target_os = "macos"))]
#[derive(Clone)]
pub(crate) struct Take(std::sync::Arc<std::sync::Mutex<DictationFlavour>>);

#[cfg(not(target_os = "macos"))]
impl Take {
    pub(crate) fn new(mode: DictationFlavour) -> Option<Self> {
        use DictationFlavour::*;
        match mode {
            Normal | Second | Raw | Clean | Elevate => {
                Some(Self(std::sync::Arc::new(std::sync::Mutex::new(mode))))
            }
            Audio | TerminalPaste => None,
        }
    }

    pub(crate) fn mode(&self) -> DictationFlavour {
        *self.0.lock().unwrap()
    }
}

#[cfg(not(target_os = "macos"))]
impl super::HudSender {
    pub(crate) fn start_take(&self, flavour: DictationFlavour, take: Option<Take>) {
        self.send(super::HudEvent::Started);
        self.overlay.update(move |hud, _| {
            hud.model.set_ink(
                ListeningOutput::resolve(flavour),
                Instant::now(),
                hud.reduce,
            );
            hud.take = take;
        });
    }

    pub(crate) fn finish_take(&self) {
        self.overlay.update(|hud, _| hud.close_picker());
    }
}

static PICKER: OnceLock<OverlayHandle<Picker>> = OnceLock::new();
static OPEN: AtomicBool = AtomicBool::new(false);

/// Escape can already be owned by a platform's recording shortcut.
pub(crate) fn dismiss() -> bool {
    if !OPEN.swap(false, Ordering::AcqRel) {
        return false;
    }
    if let Some(handle) = PICKER.get() {
        handle.hide();
        handle.update(|picker, _| picker.take = None);
    }
    true
}

pub(super) fn install<S: 'static>(app: &mut rune::App<S>) {
    let spec = OverlaySpec::new("Cantrip Cleanup", (288., 160.), view::panel)
        .options(OverlayOptions {
            placement: Some(OverlayPlacement::FullScreen),
            display: rune::DisplayTarget::UnderPointer,
            input: OverlayInput::All,
            keys: rune::KeyPolicy::Exclusive,
            level: rune::OverlayLevel::AboveOverlays,
            ..Default::default()
        })
        .on_key(key)
        .on_focus(|picker, focused, _| {
            // A new surface reports its initial blur before accepting keys.
            if focused {
                picker.focused = true;
            } else if picker.focused {
                picker.finish(None);
            }
        })
        .animate_reveal()
        .release_gpu_after(Duration::from_secs(10));
    let _ = PICKER.set(app.overlay(spec, Picker::default()));
}

#[derive(Default)]
struct Picker {
    #[cfg(not(target_os = "macos"))]
    hud: Option<OverlayHandle<Hud>>,
    take: Option<Take>,
    spot: Option<Spot>,
    selected: usize,
    highlight: Option<usize>,
    focused: bool,
}

const MODES: [DictationFlavour; 3] = [
    DictationFlavour::Raw,
    DictationFlavour::Clean,
    DictationFlavour::Elevate,
];

impl Picker {
    fn finish(&mut self, choice: Option<usize>) {
        let Some(take) = self.take.take() else { return };
        dismiss();
        let Some(mode) = choice.map(|i| MODES[i]) else {
            return;
        };
        #[cfg(not(target_os = "macos"))]
        {
            *take.0.lock().unwrap() = mode;
            if let Some(handle) = &self.hud {
                handle.update(move |hud, _| {
                    // A queued click must never recolor the next recording.
                    if hud
                        .take
                        .as_ref()
                        .is_some_and(|active| std::sync::Arc::ptr_eq(&active.0, &take.0))
                    {
                        hud.model.set_ink(
                            ListeningOutput::resolve(mode),
                            Instant::now(),
                            hud.reduce,
                        );
                    }
                });
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(runtime) = crate::macos_rune::runtime() {
            let selection = output_menu::Selection {
                menu: take,
                output: ListeningOutput::explicit(mode),
            };
            if runtime
                .recognition(crate::recognition::RecognitionControl::Output(selection))
                .is_err()
            {
                tracing::warn!("cleanup picker could not reach the listener");
            }
        }
    }
}

fn key(picker: &mut Picker, event: &KeyEvent, _: &mut Tx) -> bool {
    if picker.take.is_none() {
        return false;
    }
    let current = picker.highlight.unwrap_or(picker.selected);
    match &event.key {
        Key::Escape => picker.finish(None),
        Key::Enter => picker.finish(Some(current)),
        Key::Left | Key::Up => picker.highlight = Some((current + 2) % 3),
        Key::Right | Key::Down => picker.highlight = Some((current + 1) % 3),
        Key::Tab => picker.highlight = Some((current + if event.mods.shift { 2 } else { 1 }) % 3),
        Key::Text(t) if t == " " => picker.finish(Some(current)),
        Key::Text(t) if !event.mods.cmd => {
            let Some(i) = ["r", "c", "e"]
                .iter()
                .position(|k| t.eq_ignore_ascii_case(k))
            else {
                return false;
            };
            picker.finish(Some(i));
        }
        _ => return false,
    }
    true
}

fn open(hud: &mut Hud) {
    let Some(handle) = PICKER.get() else { return };
    if !hud.model.recording() || dismiss() {
        return;
    }
    #[cfg(target_os = "macos")]
    let Some(take @ Take::Recording { output, .. }) = output_menu::radial() else {
        return;
    };
    #[cfg(not(target_os = "macos"))]
    let Some(take) = hud.take.clone() else { return };
    #[cfg(not(target_os = "macos"))]
    let output = take.mode();
    let selected = match ListeningOutput::resolve(output) {
        ListeningOutput::Raw => 0,
        ListeningOutput::Clean => 1,
        ListeningOutput::Elevate => 2,
        ListeningOutput::Audio => return,
    };
    #[cfg(target_os = "macos")]
    let Some(spot) = hud.picker_spot() else {
        return;
    };
    #[cfg(not(target_os = "macos"))]
    let spot = super::notice_place();
    #[cfg(not(target_os = "macos"))]
    let overlay = hud.this.clone();
    OPEN.store(true, Ordering::Release);
    handle.update(move |picker, tx| {
        *picker = Picker {
            #[cfg(not(target_os = "macos"))]
            hud: overlay,
            take: Some(take),
            spot: Some(spot),
            selected,
            highlight: None,
            focused: false,
        };
        tx.animated();
    });
    if hud.reduce {
        handle.show();
    } else {
        handle.fade_in(Duration::from_millis(115));
    }
    handle.request_keys();
}

pub(super) fn trigger(hud: &Hud, status: rune::El) -> rune::El {
    #[cfg(not(target_os = "macos"))]
    if hud.take.is_none() {
        return status;
    }
    #[cfg(target_os = "macos")]
    if output_menu::radial().is_none() {
        return status;
    }
    if !hud.model.recording() {
        return status;
    }
    let [mut x, y] = hud.layout.center;
    let fit = hud.layout.fit;
    if hud.layout.anchor_left {
        x += 144. * fit;
    }
    let width = match crate::app_settings::indicator_style() {
        crate::app_settings::IndicatorStyle::Matrix => 226.,
        crate::app_settings::IndicatorStyle::Stipple => 280.,
    } * fit;
    let height = 48. * fit;
    status.child(
        rune::el()
            .key("pick-cleanup")
            .absolute(
                x + (super::WINDOW.0 - width) * 0.5,
                y + (super::WINDOW.1 - height) * 0.5,
            )
            .size(width, height)
            .role("button")
            .label(crate::desktop::i18n::tr("Cleanup"))
            .cursor(rune::Cursor::Pointer)
            .hit()
            .on_press(open),
    )
}

pub(super) fn input() -> OverlayInput {
    // GNOME's input-free XWayland fallback cannot accept regions or take
    // keyboard focus. Preserve its existing recording feedback there.
    #[cfg(target_os = "linux")]
    if crate::linux::session::LinuxSession::detect().is_wayland()
        && !crate::linux::paste::wayland_offers(crate::linux::rune_hud::LAYER_SHELL)
    {
        return OverlayInput::None;
    }
    OverlayInput::Regions
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
