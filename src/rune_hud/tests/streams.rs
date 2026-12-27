//! Design variants only run in the offscreen frame fixture. Reuse the real
//! particle seeds, microphone envelope and stage transitions.
use super::*;
use crate::dictation::DictationFlavour::{self, Audio, Clean, Elevate, Raw};

pub(super) fn shader(variant: &str) -> String {
    let index = match variant {
        "a" => return Painter::SHADER.to_owned(),
        "b" => 1,
        "c" => 2,
        _ => panic!("Choose CANTRIP_STREAM_STUDY=a, b or c"),
    };
    let patch = std::fs::read_to_string("design/stream-studies/current.wgsl").unwrap();
    let (before, tail) = Painter::SHADER
        .split_once("// Begin stream treatment")
        .unwrap();
    let (_, after) = tail.split_once("// End stream treatment").unwrap();
    format!("const STUDY: u32 = {index}u;\n{before}\n{patch}{after}")
}

const MODES: [usize; 5] = [0, 180, 360, 540, 1260];
const ENDS: [usize; 5] = [720, 960, 1200, 1380, 1572];

pub(super) fn still(n: usize) -> bool {
    n.is_multiple_of(20)
        || MODES
            .into_iter()
            .chain(ENDS)
            .any(|at| matches!(n.checked_sub(at), Some(0 | 1 | 8 | 17)))
}

pub(super) fn timeline(model: &mut IndicatorModel, start: Instant, reduce: bool) -> Vec<DotFrame> {
    (0..1620)
        .map(|n| {
            let now = start + Duration::from_secs_f64(n as f64 / 60.);
            if n == 0 || n == 1260 {
                model.handle(HudEvent::Started, now, reduce);
            }
            if let Some(i) = MODES.iter().position(|&at| at == n) {
                model.handle(
                    HudEvent::ListeningOutput([Audio, Raw, Clean, Elevate, Audio][i]),
                    now,
                    reduce,
                );
            }
            let event = match n {
                720 => Some(HudEvent::Submitted { job_id: 1 }),
                960 => Some(HudEvent::Processing { job_id: 1 }),
                1200 => Some(HudEvent::JobCompleted { job_id: 1 }),
                1380 => Some(HudEvent::AudioSubmitted { job_id: 2 }),
                1572 => Some(HudEvent::JobCompleted { job_id: 2 }),
                _ => None,
            };
            if let Some(event) = event {
                model.handle(event, now, reduce);
            }
            if n < 720 || (1260..1380).contains(&n) {
                let rms = 10_f32.powf(signal::demo_loudness((n % 180) as f32 / 60.) / 20.);
                model.handle(
                    HudEvent::Meter {
                        average: rms,
                        peak: (rms * 3.).min(1.),
                    },
                    now,
                    reduce,
                );
            }
            model.step(now, 1. / 60., reduce)
        })
        .collect()
}

#[test]
fn comparison_chapters_match_the_indicator() {
    use crate::dictation::indicator::Readout;
    for reduce in [false, true] {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        let frames = timeline(&mut model, start, reduce);
        assert_eq!(frames.len(), 27 * 60);
        for (at, output) in MODES.into_iter().zip([Audio, Raw, Clean, Elevate, Audio]) {
            let mode = crate::dictation::indicator::ListeningOutput::resolve(output);
            assert!(matches!(frames[at].readout, Readout::HandsFree(m) if m == mode));
        }
        for (at, expected) in ENDS.into_iter().zip([
            Readout::Transcribing,
            Readout::Editing,
            Readout::Done,
            Readout::Saving,
            Readout::Done,
        ]) {
            assert_eq!(frames[at].readout, expected);
        }
    }
}

// Compare the same instant after one second of synthetic input. A keyboard
// switch, if present, arrives halfway through the take.
fn listening_frame(
    reduce: bool,
    initial: Option<DictationFlavour>,
    switch: Option<DictationFlavour>,
) -> DotFrame {
    let start = Instant::now();
    let mut model = IndicatorModel::new(Tuning::default(), start);
    model.handle(HudEvent::Started, start, reduce);
    if let Some(mode) = initial {
        model.handle(HudEvent::ListeningOutput(mode), start, reduce);
    }
    for n in 0..60 {
        let now = start + Duration::from_secs_f64(n as f64 / 60.);
        if n == 30
            && let Some(mode) = switch
        {
            model.handle(HudEvent::ListeningOutput(mode), now, reduce);
        }
        model.handle(HudEvent::meter(&[0.25, -0.25]).unwrap(), now, reduce);
        model.step(now, 1. / 60., reduce);
    }
    model.frame()
}

#[test]
fn every_pigment_blends_and_reduced_motion_settles_all_three() {
    use crate::rune_ui::cantrip_theme::listening_palette;
    let start = Instant::now();
    for dark in [false, true] {
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(HudEvent::Started, start, false);
        let palette = |frame: DotFrame| listening_palette(dark, frame.ink_mix);
        let mut now = start;
        model.handle(HudEvent::ListeningOutput(Audio), now, false);
        for mode in [Raw, Clean, Elevate, Audio] {
            let from = palette(model.frame());
            model.handle(HudEvent::ListeningOutput(mode), now, false);
            assert_eq!(palette(model.frame()), from);
            now += Duration::from_millis(142);
            let halfway = model.step(now, 0.016, false);
            assert_eq!(halfway.output_mix, [1., 0., 0., 0.]);
            let mid = palette(halfway);
            let to = palette(model.step(now, 0.016, true));
            assert_eq!(
                to,
                palette(model.step(now + Duration::from_secs(1), 0.016, false))
            );
            for i in 0..3 {
                assert_ne!(from[i], to[i]);
                assert_ne!(to[i], to[(i + 1) % 3]);
                assert_eq!(to[i][3], 1.);
                for c in 0..3 {
                    assert!((mid[i][c] - (from[i][c] + to[i][c]) * 0.5).abs() < 0.005);
                }
            }
            now += Duration::from_secs(1);
        }
    }
}

#[test]
fn listening_ink_goldens_keep_the_same_coverage() {
    use crate::rune_ui::offscreen;
    use rune::render::Gpu;

    let Ok(gpu) = Gpu::try_new(Gpu::instance(), None) else {
        assert!(std::env::var_os("HEX_REQUIRE_GPU").is_none());
        return;
    };
    let (w, h) = (320, 80);
    let target = offscreen::target(&gpu.device, w, h);
    // Omit the Linux-only desktop veil so the goldens also apply on Mac and Windows.
    let painter = Painter::with_color_space(&gpu.device, target.format(), false);
    for (theme, dark) in [("dark", true), ("light", false)] {
        let mut sheet = Vec::new();
        for style in IndicatorStyle::ALL {
            let render = |frame: &DotFrame| {
                let uniforms = painter.write_preview(
                    frame,
                    Layout::default(),
                    Target::whole((w, h), 1.),
                    style,
                    dark,
                    |buffer, data| gpu.queue.write_buffer(buffer, 0, data),
                );
                let mut encoder = gpu.device.create_command_encoder(&Default::default());
                painter.draw(&mut encoder, &target.view, &uniforms);
                target.copy(&mut encoder);
                gpu.queue.submit([encoder.finish()]);
                target.read(&gpu.device)
            };
            for reduce in [true, false] {
                let signature = listening_frame(reduce, None, None);
                let original = render(&signature);
                for mode in [Raw, Clean, Elevate, Audio] {
                    // Elevated starts with the preview's signature geometry.
                    let frame = listening_frame(reduce, Some(Elevate), Some(mode));
                    assert_eq!(frame.pose, signature.pose);
                    assert_eq!(frame.flow_seconds, signature.flow_seconds);
                    assert_eq!(frame.output_mix, signature.output_mix);
                    let pixels = render(&frame);
                    if reduce {
                        // The stationary print is independent of the starting mode.
                        let direct = listening_frame(true, Some(mode), None);
                        assert!(pixels == render(&direct), "{style:?}, {theme}, {mode:?}");
                    }
                    assert_eq!(pixels.len(), original.len());
                    assert_ne!(pixels, original);
                    assert!(
                        pixels
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .zip(original.as_chunks::<4>().0)
                            .all(|(a, b)| a[3] == b[3]),
                        "{style:?}, {theme}, reduce={reduce}, {mode:?}"
                    );
                    sheet.extend(pixels);
                }
            }
        }
        let name = format!("listening-ink-{theme}");
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("tests/golden/rune-{name}.png"));
        offscreen::compare_golden(&name, &path, w, 16 * h, &sheet).unwrap();
    }
}
