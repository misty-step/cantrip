//! One live status, spoken at all times and printed outside the signal
//! only while the pointer is over it. Never take focus for a tooltip.
use super::{Hud, WINDOW, radial};
use crate::app_settings::IndicatorPosition;
use crate::desktop::i18n::tr;
use rune::{Cx, El, el, row, text};

const LABEL_HEIGHT: f32 = 24.;
const GAP: f32 = 4.;

pub(super) fn view(hud: &Hud, cx: &mut Cx<Hud>) -> El {
    let label = hud.model.status().map_or("", tr);
    let status = el()
        .key("hud")
        // The text and its backing must change together, even for
        // short-lived jobs. Only the particle compositor animates.
        .instant_changes()
        .w_full()
        .h_full()
        .role("status")
        .label(label)
        .description(tr("Dictation"))
        .live_region(rune::LiveRegion::Polite);
    if label.is_empty() {
        return status;
    }

    let fit = hud.layout.fit;
    let [dx, dy] = hud.layout.signal_center();
    let x = WINDOW.0 / 2. + dx;
    let y = WINDOW.1 / 2. + dy;
    let width = 280. * fit;
    let height = 48. * fit;
    let signal = el()
        .key("pick-cleanup")
        .absolute(x - width / 2., y - height / 2.)
        .size(width, height)
        .on_hover_change(|hud: &mut Hud, inside, _| hud.hovered = inside);
    // Native Linux input regions gate motion as well as clicks. The
    // input-free XWayland fallback stays input-free (radial::input).
    #[cfg(target_os = "linux")]
    let signal = signal.hit();
    let status = status.child(radial::trigger(hud, signal));
    if !hud.hovered {
        return status;
    }

    let dark = crate::app_settings::indicator_dark(super::system_dark(cx.system_dark()));
    let kit = crate::rune_ui::cantrip_theme::kit(dark);
    let offset = height / 2. + GAP;
    let top = if (hud.position == IndicatorPosition::Bottom || y + offset + LABEL_HEIGHT > WINDOW.1)
        && y >= offset + LABEL_HEIGHT
    {
        y - offset - LABEL_HEIGHT
    } else {
        y + offset
    };
    // A menu-bar signal can be anchored beside the camera; keep long
    // translations inside the window even when the signal is scaled down.
    let half = x.min(WINDOW.0 - x).max(0.);
    status.child(
        row()
            .absolute(x - half, top)
            .size(half * 2., LABEL_HEIGHT)
            .center()
            .child(
                row()
                    .key("hud-readout")
                    .h(LABEL_HEIGHT)
                    .px(12.)
                    .center()
                    .radius(kit.radius.lg)
                    .fill(kit.c.bg_base)
                    .border(1., kit.c.border_strong)
                    .child(text(label).font(kit.ty.ui_medium).color(kit.c.text_strong)),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_hud::{HudEvent as E, tests::hud};
    use crate::rune_ui::offscreen;
    use rune::{Env, Runtime};

    fn fixture(dark: bool, position: IndicatorPosition) -> Runtime<Hud> {
        let mut state = hud(true);
        state.position = position;
        #[cfg(target_os = "linux")]
        {
            state.layout = crate::rune_hud::floating::edge_layout(position);
        }
        state.handle(E::Started);
        let mut rt = offscreen::runtime(
            state,
            view,
            WINDOW,
            Env {
                system_dark: dark,
                scale: 2.,
            },
            offscreen::overlay_text(),
        );
        rt.frame(0.);
        assert!(rt.find("hud-readout").is_none());
        rt.pointer_move(WINDOW.0 / 2., WINDOW.1 / 2.);
        rt.frame(0.016);
        rt
    }

    #[test]
    fn stationary_pointer_follows_failure_recovery_and_audio_delivery() {
        for position in [IndicatorPosition::Top, IndicatorPosition::Bottom] {
            let mut rt = fixture(true, position);
            let (_, y) = rt.find("hud-readout").unwrap();
            assert_eq!(y > WINDOW.1 / 2., position == IndicatorPosition::Top);
            assert_eq!(rt.state.model.status(), Some("Recording"));
            for (event, expected) in [
                (E::Submitted { job_id: 1 }, "Transcribing"),
                (E::Processing { job_id: 1 }, "Processing"),
                (
                    E::JobFailed {
                        job_id: 1,
                        message: None,
                    },
                    "Failed",
                ),
                (E::Started, "Recording"),
                (E::AudioSubmitted { job_id: 2 }, "Saving…"),
            ] {
                rt.state.handle(event);
                rt.invalidate();
                rt.frame(0.016);
                assert!(rt.find("hud-readout").is_some());
                assert_eq!(rt.state.model.status(), Some(expected));
                assert!(rt.accessibility_json().to_string().contains(tr(expected)));
            }
            rt.pointer_move(1., 1.);
            rt.frame(0.016);
            assert!(rt.find("hud-readout").is_none());
            rt.pointer_move(WINDOW.0 / 2., WINDOW.1 / 2.);
            rt.frame(0.016);
            assert!(rt.find("hud-readout").is_some());
            rt.state.handle(E::JobCompleted { job_id: 2 });
            rt.invalidate();
            rt.frame(0.016);
            assert!(rt.find("hud-readout").is_none());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn hover_goldens() {
        use crate::rune_hud::{Frame, Painter, Target, paint};
        use rune::render::Gpu;
        let Ok(gpu) = Gpu::try_new(Gpu::instance(), None) else {
            assert!(std::env::var_os("HEX_REQUIRE_GPU").is_none());
            return;
        };
        let (w, h) = ((WINDOW.0 * 2.) as u32, (WINDOW.1 * 2.) as u32);
        let target = offscreen::target(&gpu.device, w, h);
        let painter = Painter::new(&gpu.device, target.format());
        let start = std::time::Instant::now();
        for (theme, dark) in [("dark", true), ("light", false)] {
            let mut rt = fixture(dark, IndicatorPosition::Top);
            let mut ui = offscreen::renderer(&gpu.device);
            let mut sheet = Vec::new();
            for (n, event) in [
                E::Started,
                E::ListeningOutput(crate::dictation::DictationFlavour::Clean),
                E::Submitted { job_id: 1 },
                E::Processing { job_id: 1 },
                E::JobFailed {
                    job_id: 1,
                    message: None,
                },
                E::Started,
                E::AudioSubmitted { job_id: 2 },
            ]
            .into_iter()
            .enumerate()
            {
                let now = start + std::time::Duration::from_millis(n as u64 * 100);
                rt.state.model.handle(event, now, true);
                for _ in 0..24 {
                    rt.state.model.step(now, 0.016, true);
                }
                let frame = rt.state.model.frame();
                if n == 0 || n == 5 {
                    continue;
                }
                rt.invalidate();
                rt.frame(0.016);
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                let layout = rt.state.layout;
                paint(
                    &painter,
                    &mut Frame {
                        device: &gpu.device,
                        queue: &gpu.queue,
                        encoder: &mut encoder,
                        target: &target.view,
                        format: target.format(),
                        size: (w, h),
                        dt: 0.016,
                        update_ms: 0.,
                        rt: &mut rt,
                        ui: &mut ui,
                    },
                    &frame,
                    layout,
                    Target::whole((w, h), 2.),
                );
                target.copy(&mut encoder);
                ui.submit(&gpu.queue, encoder);
                sheet.extend(target.read(&gpu.device));
            }
            let name = format!("hud-hover-{theme}");
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("tests/golden/rune-{name}.png"));
            offscreen::compare_golden(&name, &path, w, 5 * h, &sheet).unwrap();
        }
    }
}
