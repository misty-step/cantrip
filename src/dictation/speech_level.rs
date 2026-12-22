//! Brings a quiet microphone up to a normal speaking level for recognition.
//!
//! Linux leaves the capture level to the system mixer, and many microphones
//! sit 20 dB or more below what speech models expect. The lift is measured
//! from the speech itself: one gain for the whole take, so nothing pumps, no
//! word is louder than its neighbor and the room keeps its distance. Audio at
//! a normal level is left bit for bit alone. The archive always keeps the
//! microphone's own samples; only recognition and its speech gate hear this.

use std::borrow::Cow;

use super::{
    LevelGate, PARAKEET_SAMPLE_RATE, SILENCE_RELATIVE_FLOOR_DBFS, SILENCE_RELATIVE_MARGIN_DB,
    SILENCE_WINDOW_SAMPLES, longest_run_windows, noise_floor_dbfs, window_levels_dbfs,
};

/// Where the upper-quartile 30 ms speech window lands: ordinary close speech.
const TARGET_DBFS: f32 = -22.0;
/// Enough for speech at -46 dBFS to reach the target. Fainter speech still
/// rises by this much without turning a silent room into a loud one.
const MAX_GAIN_DB: f32 = 24.0;
/// A smaller correction is inaudible to a model, so normal speech is untouched.
const MIN_GAIN_DB: f32 = 3.0;
/// The soft knee and ceiling AirPods audio uses: a plosive never clips.
const KNEE: f32 = 0.501_187_2; // -6 dBFS
const CEILING: f32 = 0.707_945_76; // -3 dBFS
/// A live stream measures the last minute, which bounds the work per chunk.
const LIVE_WINDOWS: usize = 60 * PARAKEET_SAMPLE_RATE as usize / SILENCE_WINDOW_SAMPLES;
/// A live gain change glides over 20 ms instead of clicking.
const GLIDE_SAMPLES: usize = PARAKEET_SAMPLE_RATE as usize / 50;

/// How much louder recognition hears a take, and the DC offset removed first
/// so the lift never amplifies it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Lift {
    gain_db: f32,
    offset: f32,
}

impl Lift {
    /// The lift for a finished take, measured on what was said before release.
    pub(super) fn measure(samples: &[f32]) -> Self {
        let levels: Vec<f32> = window_levels_dbfs(samples).collect();
        let gain_db = gain_db(&levels);
        if gain_db == 0.0 {
            return Self::default();
        }
        let sum: f64 = samples.iter().map(|&sample| f64::from(sample)).sum();
        Self {
            gain_db,
            offset: (sum / samples.len() as f64) as f32,
        }
    }

    pub(super) fn gain_db(self) -> f32 {
        self.gain_db
    }

    fn gain(self) -> f32 {
        10.0_f32.powf(self.gain_db / 20.0)
    }

    /// `samples` as recognition hears them, copied only when lifted.
    pub(super) fn heard(self, samples: &[f32]) -> Cow<'_, [f32]> {
        if self.gain_db == 0.0 {
            return Cow::Borrowed(samples);
        }
        let mut lifted = samples.to_vec();
        self.apply(&mut lifted);
        Cow::Owned(lifted)
    }

    pub(super) fn apply(self, samples: &mut [f32]) {
        if self.gain_db == 0.0 {
            return;
        }
        let gain = self.gain();
        for sample in samples {
            *sample = limit((*sample - self.offset) * gain);
        }
    }
}

/// The lift that keeps speech at the target. Zero without a sustained run of
/// speech over the take's own noise floor: a quiet room, a hum, scattered key
/// clicks and digital silence are never raised.
fn gain_db(levels: &[f32]) -> f32 {
    let Some(floor) = noise_floor_dbfs(levels) else {
        return 0.0;
    };
    let threshold = (floor + SILENCE_RELATIVE_MARGIN_DB).max(SILENCE_RELATIVE_FLOOR_DBFS);
    if longest_run_windows(levels, threshold) < LevelGate::sustained_windows_needed() {
        return 0.0;
    }
    // A lone loud window is a click, not a syllable.
    let mut speech: Vec<f32> = levels
        .chunk_by(|a, b| (*a >= threshold) == (*b >= threshold))
        .filter(|run| run.len() > 1 && run[0] >= threshold)
        .flatten()
        .copied()
        .collect();
    if speech.is_empty() {
        return 0.0;
    }
    speech.sort_by(f32::total_cmp);
    let gain = TARGET_DBFS - speech[(speech.len() - 1) * 3 / 4];
    if gain < MIN_GAIN_DB {
        0.0
    } else {
        gain.min(MAX_GAIN_DB)
    }
}

/// Unchanged through -6 dBFS, then bent smoothly toward a -3 dBFS ceiling.
fn limit(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    let level = sample.abs();
    if level <= KNEE {
        return sample;
    }
    let (headroom, excess) = (CEILING - KNEE, level - KNEE);
    (KNEE + headroom * (excess / (excess + headroom)))
        .min(CEILING)
        .copysign(sample)
}

/// The same lift while a take is still being spoken, for a live stream. It
/// settles as soon as speech stands out from the room.
#[derive(Default)]
pub(super) struct LiveLift {
    levels: Vec<f32>,
    /// Samples whose windows are in `levels`.
    measured: usize,
    sum: f64,
    current: Lift,
}

impl LiveLift {
    /// `recorded[from..]` as the stream should hear it. `recorded` only grows.
    pub(super) fn heard<'a>(&mut self, recorded: &'a [f32], from: usize) -> Cow<'a, [f32]> {
        let through = recorded.len() / SILENCE_WINDOW_SAMPLES * SILENCE_WINDOW_SAMPLES;
        if through > self.measured {
            let fresh = &recorded[self.measured..through];
            self.sum += fresh.iter().map(|&sample| f64::from(sample)).sum::<f64>();
            self.levels.extend(window_levels_dbfs(fresh));
            self.measured = through;
        }
        let gain_db = gain_db(&self.levels[self.levels.len().saturating_sub(LIVE_WINDOWS)..]);
        let next = if gain_db == 0.0 {
            Lift::default()
        } else {
            Lift {
                gain_db,
                offset: (self.sum / self.measured as f64) as f32,
            }
        };
        let previous = std::mem::replace(&mut self.current, next);
        let fresh = &recorded[from..];
        if previous == next {
            return next.heard(fresh);
        }
        let (from_gain, to_gain) = (previous.gain(), next.gain());
        let glided = fresh.iter().enumerate().map(|(index, &sample)| {
            let mix = ((index + 1) as f32 / GLIDE_SAMPLES as f32).min(1.0);
            let offset = previous.offset + (next.offset - previous.offset) * mix;
            limit((sample - offset) * (from_gain + (to_gain - from_gain) * mix))
        });
        Cow::Owned(glided.collect())
    }
}

#[cfg(target_os = "linux")]
impl super::DictationClip {
    /// The samples as the microphone delivered them.
    pub fn captured(&self) -> &[f32] {
        &self.samples
    }

    /// The samples recognition hears.
    pub fn into_transcription_samples(self) -> Vec<f32> {
        let mut samples = self.samples;
        self.lift.apply(&mut samples);
        samples
    }
}

#[cfg(test)]
#[path = "speech_level_tests.rs"]
mod tests;
