//! Design variants only run in the offscreen frame fixture. Reuse the real
//! caption atlas, particle seeds, microphone envelope and stage transitions.
use super::*;
use crate::dictation::DictationFlavour::{Audio, Clean, Elevate, Raw};

pub(super) fn shader(variant: &str) -> String {
    let index = match variant {
        "a" => 0,
        "b" => 1,
        "c" => 2,
        _ => panic!("Choose CANTRIP_STREAM_STUDY=a, b or c"),
    };
    let patch = std::fs::read_to_string("design/stream-studies/current.wgsl").unwrap();
    // Reserve the timer's space as work starts so showing it at five
    // seconds won't suddenly change the length of a moving stream.
    let source = Painter::SHADER.replace(
        "let clock = recording || (working && u.field.w >= 5.0);",
        "let clock = recording || working;",
    );
    let begin = source.find("    // Blend two flows").unwrap();
    let end = source.find("    // Reflow the composition").unwrap();
    format!(
        "const STUDY: u32 = {index}u;\n{}{}\n{}",
        &source[..begin],
        patch,
        &source[end..]
    )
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

/// The existing Wisp shader doesn't use the plate's base color. Reserve
/// its four components for the mix of Audio, Raw, Clean and Elevate.
pub(super) fn mode(n: usize, reduce: bool) -> [f32; 4] {
    let i = MODES.partition_point(|&at| at <= n) - 1;
    let mut weights = [0.; 4];
    if reduce || i == 0 || i == 4 {
        weights[i % 4] = 1.;
    } else {
        let t = ((n - MODES[i]) as f32 / 17.).min(1.);
        weights[i] = t * t * (3. - 2. * t);
        weights[i - 1] = 1. - weights[i];
    }
    weights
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
                let rms = 10_f32.powf(dot_scope::demo_loudness((n % 180) as f32 / 60.) / 20.);
                model.handle(
                    HudEvent::Meter {
                        average: rms,
                        peak: (rms * 3.).min(1.),
                    },
                    now,
                    reduce,
                );
            }
            let mut frame = model.step(now, 1. / 60., reduce);
            // Ease both ends inward as a changed mode's caption appears.
            if !reduce && (MODES[1]..ENDS[0]).contains(&n) {
                let changed = MODES[MODES.partition_point(|&at| at <= n) - 1];
                frame.caption_alpha *= ((n - changed) as f32 / 13.).min(1.);
            }
            frame
        })
        .collect()
}

#[test]
fn study_weights_survive_submit_and_reset_on_new_take() {
    assert_eq!(mode(0, false), [1., 0., 0., 0.]);
    assert_eq!(mode(180, true), [0., 1., 0., 0.]);
    assert!(mode(188, false)[1] > 0. && mode(188, false)[0] > 0.);
    assert_eq!(mode(960, false), [0., 0., 0., 1.]);
    assert_eq!(mode(1260, false), [1., 0., 0., 0.]);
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
            assert!(matches!(frames[at].readout, Readout::HandsFree(_, m) if m == mode));
            assert_eq!(frames[at + 17].caption_alpha, 1.);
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
        assert_eq!(frames[1020].work_seconds, 5);
    }
}
