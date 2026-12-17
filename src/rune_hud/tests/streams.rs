//! Design variants only run in the offscreen frame fixture. Reuse the real
//! caption atlas, particle seeds, microphone envelope and stage transitions.
use super::*;
use crate::dictation::DictationFlavour::{Audio, Clean, Elevate, Raw};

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
