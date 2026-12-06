//! Signal and transcript checks shared by capture, previews and recognition.
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const DEAD_MIC_THRESHOLD: Duration = Duration::from_millis(1500);
pub const SILENCE_FLOOR: f32 = 0.001;

/// Count flat PCM even when callbacks arrive in bursts. When they stop, the
/// monotonic clock continues from the end of the last callback.
pub struct InputSignal {
    last: Instant,
    last_live: Instant,
    pub waveform: [u8; 5],
    bucket_peak: u16,
    flat: Duration,
    pub level: f32,
    pub warned: bool,
    pub samples: u64,
}

impl Default for InputSignal {
    fn default() -> Self {
        Self {
            last: Instant::now(),
            last_live: Instant::now(),
            waveform: [0; 5],
            bucket_peak: 0,
            flat: Duration::ZERO,
            level: 0.0,
            warned: false,
            samples: 0,
        }
    }
}

impl InputSignal {
    pub fn dead(&self) -> bool {
        (self.flat + self.last.elapsed()).max(self.last_live.elapsed()) >= DEAD_MIC_THRESHOLD
    }
    pub fn observe(&mut self, pcm: &[u8]) {
        self.warned |= self.dead();
        let mut flat_samples = (self.flat.as_nanos() / 62_500) as u64;
        let mut peak = 0;
        let mut live = false;
        for bytes in pcm.as_chunks::<2>().0 {
            let absolute = i16::from_le_bytes(*bytes).unsigned_abs();
            peak = peak.max(absolute);
            self.bucket_peak = self.bucket_peak.max(absolute);
            self.samples += 1;
            if self.samples.is_multiple_of(320) {
                self.waveform.rotate_left(1);
                self.waveform[4] = ((self.bucket_peak as f32 / 32768.0).sqrt() * 255.0) as u8;
                self.bucket_peak = 0;
            }
            if absolute as f32 / 32768.0 > SILENCE_FLOOR {
                live = true;
                flat_samples = 0;
            } else {
                flat_samples += 1;
                self.warned |= flat_samples >= 24_000;
            }
        }
        let now = Instant::now();
        self.flat = Duration::from_nanos(flat_samples * 62_500);
        if live {
            self.last_live = now;
        }
        self.level = peak as f32 / 32768.0;
        self.last = now;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MangleError {
    UnderWordCount,
    RepetitionLoop,
    GarbageOutput,
}

impl std::fmt::Display for MangleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::RepetitionLoop => "repeated phrase",
            Self::UnderWordCount => "too few words for recorded speech",
            Self::GarbageOutput => "unreadable transcript",
        })
    }
}

pub(crate) fn normalized(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

pub fn check_transcript(text: &str, active_speech_secs: f64) -> Result<(), MangleError> {
    let words: Vec<_> = text
        .split_whitespace()
        .map(normalized)
        .filter(|w| !w.is_empty())
        .collect();
    if text.trim().is_empty() {
        return Err(MangleError::UnderWordCount);
    }
    let printable = text.chars().filter(|c| !c.is_whitespace()).count();
    let letters = text.chars().filter(|c| c.is_alphanumeric()).count();
    let cues_only = text.split_whitespace().all(|word| {
        matches!(
            word.to_ascii_lowercase().as_str(),
            "[music]" | "[silence]" | "[applause]" | "[blank_audio]" | "(music)" | "(silence)"
        )
    });
    if words.is_empty()
        || cues_only
        || letters * 3 < printable
        || text
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
    {
        return Err(MangleError::GarbageOutput);
    }
    if active_speech_secs >= 30.0 && words.len() < 5 {
        return Err(MangleError::UnderWordCount);
    }
    for n in 2..=8 {
        // Count disjoint occurrences per phrase, so overlapping matches
        // cannot inflate the fraction of a transcript they cover.
        let mut counts = HashMap::new();
        for (i, phrase) in words.windows(n).enumerate() {
            if words
                .get(i..i + 4 * n)
                .is_some_and(|run| run.chunks(n).all(|p| p == phrase))
            {
                return Err(MangleError::RepetitionLoop);
            }
            let (end, count) = counts.entry(phrase).or_insert((0, 0));
            if i >= *end {
                *end = i + n;
                *count += 1;
                if words.len() >= 20 && *count >= 2 && *count * n * 100 >= words.len() * 55 {
                    return Err(MangleError::RepetitionLoop);
                }
            }
        }
    }
    Ok(())
}
