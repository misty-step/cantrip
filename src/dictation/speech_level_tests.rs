use super::*;
use crate::audio::CaptureInstant;
use crate::dictation::{DictationCapture, DictationClip, Finish};
use std::time::Duration;

/// Real speech with a second of room before it, scaled so its loud syllables
/// sit at `speech_dbfs`, over steady room noise at `noise_dbfs`.
fn take(speech_dbfs: f32, noise_dbfs: f32) -> Vec<f32> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/samples/jfk.wav");
    let speech: Vec<f32> = hound::WavReader::open(path)
        .unwrap()
        .samples::<i16>()
        .map(|sample| f32::from(sample.unwrap()) / 32_768.0)
        .collect();
    let scale = db(speech_dbfs - loud(&speech));
    let mut samples = room(noise_dbfs, 16_000 + speech.len());
    for (sample, spoken) in samples[16_000..].iter_mut().zip(&speech) {
        *sample += spoken * scale;
    }
    samples
}

/// Uniform pseudo-random room noise at `dbfs` RMS.
fn room(dbfs: f32, samples: usize) -> Vec<f32> {
    let mut state = 0x2545_f491_u32;
    (0..samples)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32 * 2.0 - 1.0) * 3.0_f32.sqrt() * db(dbfs)
        })
        .collect()
}

fn db(value: f32) -> f32 {
    10.0_f32.powf(value / 20.0)
}

/// The upper-quartile window among those within 25 dB of the loudest.
fn loud(samples: &[f32]) -> f32 {
    let mut levels: Vec<f32> = window_levels_dbfs(samples).collect();
    levels.sort_by(f32::total_cmp);
    let peak = levels[levels.len() - 1];
    levels.retain(|level| *level > peak - 25.0);
    levels[(levels.len() - 1) * 3 / 4]
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
}

fn capture(samples: &[f32], rate: u32, chunk: usize) -> DictationClip {
    let origin = CaptureInstant::ZERO + Duration::from_secs(1);
    let mut capture = DictationCapture::new(rate);
    capture.start_hotkey_at(origin, Duration::ZERO);
    let mut through = origin;
    for (index, block) in samples.chunks(chunk).enumerate() {
        through = origin + crate::audio::duration_for_frames(index * chunk + block.len(), rate);
        capture.ingest(block, through);
    }
    let Finish::Transcribe(clip) = capture.finish(through) else {
        panic!("a take this long transcribes");
    };
    clip
}

#[test]
fn quiet_speech_reaches_a_normal_level() {
    for dbfs in [-46.0, -40.0, -35.0, -30.0] {
        let samples = take(dbfs, dbfs - 30.0);
        let lift = Lift::measure(&samples);
        let level = loud(&lift.heard(&samples));
        assert!(
            (level - TARGET_DBFS).abs() < 3.0,
            "{dbfs} dBFS speech is heard at {level}"
        );
    }
    // Fainter speech rises by the full, bounded lift.
    let faint = take(-54.0, -80.0);
    assert_eq!(Lift::measure(&faint).gain_db(), MAX_GAIN_DB);
    assert!((loud(&Lift::measure(&faint).heard(&faint)) - -30.0).abs() < 1.5);
}

#[test]
fn normal_loud_and_clipped_speech_is_untouched() {
    for dbfs in [-22.0, -16.0, -8.0] {
        let samples: Vec<f32> = take(dbfs, -60.0)
            .into_iter()
            .map(|sample| sample.clamp(-1.0, 1.0))
            .collect();
        let lift = Lift::measure(&samples);
        assert_eq!(lift.gain_db(), 0.0, "{dbfs} dBFS");
        assert!(matches!(lift.heard(&samples), Cow::Borrowed(_)));
    }
}

#[test]
fn a_plosive_in_quiet_speech_bends_instead_of_clipping() {
    let mut samples = take(-44.0, -74.0);
    for (index, sample) in samples[60_000..60_400].iter_mut().enumerate() {
        *sample = 0.8 * (index as f32 * 0.09).sin();
    }
    let lift = Lift::measure(&samples);
    assert!(lift.gain_db() > 15.0, "one bump does not set the level");
    let heard = lift.heard(&samples);
    assert!(peak(&heard) <= CEILING);
    // Louder in always means louder out, so the wave keeps its shape.
    let bent: Vec<f32> = (0..200).map(|step| limit(step as f32 * 0.05)).collect();
    assert!(bent.is_sorted() && bent[199] <= CEILING);
    assert_eq!(limit(f32::NAN), 0.0);
}

#[test]
fn rooms_hums_clicks_and_silence_are_never_raised() {
    let mut clicks = room(-66.0, 48_000);
    for start in (4_000..44_000).step_by(6_000) {
        for (index, sample) in clicks[start..start + 160].iter_mut().enumerate() {
            *sample += 0.03 * (index as f32 * 0.7).sin();
        }
    }
    let hum: Vec<f32> = (0..48_000)
        .map(|index| 0.004 * (index as f32 * 0.02).sin())
        .collect();
    for (name, samples) in [
        ("silence", vec![0.0; 48_000]),
        ("offset", vec![0.2; 48_000]),
        ("quiet room", room(-70.0, 48_000)),
        ("noisy room", room(-45.0, 48_000)),
        ("clicks", clicks),
        ("hum", hum),
        ("empty", Vec::new()),
    ] {
        assert_eq!(Lift::measure(&samples), Lift::default(), "{name}");
        let mut live = LiveLift::default();
        assert_eq!(live.heard(&samples, 0), samples, "{name}, live");
    }
}

#[test]
fn an_offset_is_removed_rather_than_amplified() {
    let clean = take(-44.0, -74.0);
    let shifted: Vec<f32> = clean.iter().map(|sample| sample + 0.2).collect();
    let lift = Lift::measure(&shifted);
    let heard = lift.heard(&shifted);
    let mean = heard.iter().sum::<f32>() / heard.len() as f32;
    assert!(lift.gain_db() > 15.0 && mean.abs() < 0.01, "mean {mean}");
    assert!((loud(&heard) - TARGET_DBFS).abs() < 3.0);
}

/// Only Linux lifts: the other captures reach recognition as recorded.
#[cfg(target_os = "linux")]
#[test]
fn recognition_hears_the_lift_and_the_recording_keeps_the_original() {
    let samples = take(-44.0, -74.0);
    let mut takes = [160, 480, 4_096].map(|chunk| capture(&samples, 16_000, chunk));
    for clip in &takes {
        assert_eq!(clip.captured(), samples, "the microphone's own samples");
        let _detector = crate::transcription::speech_detector::override_for_test(None);
        assert!(!clip.is_near_silent());
    }
    let heard = std::mem::replace(&mut takes[0], capture(&samples, 16_000, 333))
        .into_transcription_samples();
    assert!((loud(&heard) - TARGET_DBFS).abs() < 3.0);
    // Delivery size never changes what recognition hears.
    for clip in takes {
        assert_eq!(clip.into_transcription_samples(), heard);
    }
}

/// Without a lift, speech this faint still needs a detector to vouch for it.
#[cfg(target_os = "linux")]
#[test]
fn faint_speech_is_kept_without_a_detector() {
    let _detector = crate::transcription::speech_detector::override_for_test(None);
    // Loud syllables at -56 dBFS: under the fixed -50 dBFS cutoff throughout.
    let faint = capture(&take(-56.0, -82.0), 16_000, 480);
    assert!(super::super::loudest_window_dbfs(&faint.samples) < -50.0);
    assert!(!faint.is_near_silent());
}

#[test]
fn a_dead_input_and_an_empty_room_are_discarded() {
    let _detector = crate::transcription::speech_detector::override_for_test(None);
    let dead = capture(&vec![0.0; 48_000], 16_000, 480);
    assert!(dead.is_near_silent() && dead.is_digital_silence());
    let room = capture(&room(-62.0, 48_000), 16_000, 480);
    assert!(room.is_near_silent() && !room.is_digital_silence());
}

/// A live stream hears one continuous signal: no step where the lift
/// arrives, and the same level the finished take settles on.
#[test]
fn a_live_stream_glides_to_the_level_of_the_finished_take() {
    let samples = take(-44.0, -74.0);
    let lift = Lift::measure(&samples);
    let mut live = LiveLift::default();
    let (mut heard, mut fed) = (Vec::new(), 0);
    while samples.len() - fed >= 2_560 {
        let end = fed + 2_560;
        heard.extend_from_slice(&live.heard(&samples[..end], fed));
        fed = end;
    }
    assert!((live.current.gain_db - lift.gain_db()).abs() < 2.0);
    let step = |samples: &[f32]| {
        samples
            .windows(2)
            .fold(0.0_f32, |most, pair| most.max((pair[1] - pair[0]).abs()))
    };
    assert!(step(&heard) <= step(&lift.heard(&samples)) * 1.5);
    assert!((loud(&heard) - TARGET_DBFS).abs() < 3.0);
    assert!(peak(&heard) <= CEILING);
}
