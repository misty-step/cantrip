//! Fail-loud guards and long-take chunking (intent/fail-loud-guards.md,
//! intent/chunked-long-takes.md). Pure functions over samples and text, so
//! every threshold is unit-tested and matches `specs/cantrip_tape.qnt`.

use crate::wav;

/// Flat signal or missing input for this long raises the Dead-Mic Alarm.
pub const DEAD_MIC_MS: u64 = 1_500;
/// Peak magnitude at or below which audio counts as flat (≈ -72 dBFS). A live
/// microphone's noise floor in a quiet room sits well above this; a muted,
/// disconnected or silent virtual input produces digital zeros.
pub const FLAT_PEAK: i16 = 8;
/// Recognition window (Quint `windowMs`).
pub const WINDOW_MS: u64 = 300_000;
/// Overlap carried into the next window (Quint `overlapMs`).
pub const OVERLAP_MS: u64 = 5_000;
/// More than this much active speech must yield at least [`MIN_WORDS`].
pub const LONG_SPEECH_MS: u64 = 30_000;
pub const MIN_WORDS: usize = 5;
/// A window of a multi-window take with less active speech than this may come
/// back empty (noise, a cough, a long pause) without failing the take.
pub const QUIET_WINDOW_MS: u64 = 2_000;

/// Why a candidate transcript was rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rejection {
    Empty,
    TooFewWords { words: usize, speech_secs: u64 },
    RepetitionLoop,
}

impl Rejection {
    pub fn text(&self) -> String {
        match self {
            Rejection::Empty => "the recognizer returned no words".into(),
            Rejection::TooFewWords { words, speech_secs } => format!(
                "only {words} word{} for {speech_secs} s of speech",
                if *words == 1 { "" } else { "s" }
            ),
            Rejection::RepetitionLoop => "the recognizer repeated itself in a loop".into(),
        }
    }
}

/// Active (voiced) speech in `samples`, in ms: 30 ms frames above the voice
/// threshold, counted only in runs of at least 90 ms (as `wav::has_speech`).
pub fn active_speech_ms(samples: &[i16], rate: u32) -> u64 {
    let frame = (rate * 30 / 1000).max(1) as usize;
    let mut total = 0u64;
    let mut run = 0u64;
    for chunk in samples.chunks(frame) {
        if wav::rms(chunk) >= wav::VOICE_RMS {
            run += 1;
        } else {
            if run >= 3 {
                total += run;
            }
            run = 0;
        }
    }
    if run >= 3 {
        total += run;
    }
    total * 30
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        })
        .filter(|w| !w.is_empty())
        .collect()
}

/// A Whisper-style repetition loop: one word repeated 8+ times in a row, or a
/// phrase of 2–8 words repeated 4+ times in a row.
pub fn repetition_loop(text: &str) -> bool {
    let w = words(text);
    for n in 1..=8usize {
        let need = if n == 1 { 8 } else { 4 };
        if w.len() < n * need {
            continue;
        }
        for start in 0..=(w.len() - n * need) {
            let phrase = &w[start..start + n];
            let mut reps = 1;
            let mut at = start + n;
            while at + n <= w.len() && w[at..at + n] == *phrase {
                reps += 1;
                at += n;
                if reps >= need {
                    return true;
                }
            }
        }
    }
    false
}

/// Judge one candidate transcript for `active_ms` of speech.
pub fn check_transcript(text: &str, active_ms: u64) -> Result<(), Rejection> {
    let n = words(text).len();
    if n == 0 {
        return Err(Rejection::Empty);
    }
    if repetition_loop(text) {
        return Err(Rejection::RepetitionLoop);
    }
    if active_ms > LONG_SPEECH_MS && n < MIN_WORDS {
        return Err(Rejection::TooFewWords {
            words: n,
            speech_secs: active_ms / 1000,
        });
    }
    Ok(())
}

/// The next recognition window after `stitched_ms` of a `total_ms` tape:
/// the first starts at 0, later ones include the trailing [`OVERLAP_MS`];
/// none is longer than [`WINDOW_MS`]. `None` when the tape is fully stitched.
pub fn next_window(stitched_ms: u64, chunks_done: usize, total_ms: u64) -> Option<(u64, u64)> {
    if stitched_ms >= total_ms {
        return None;
    }
    let start = if chunks_done == 0 {
        0
    } else {
        stitched_ms.saturating_sub(OVERLAP_MS)
    };
    Some((start, (start + WINDOW_MS).min(total_ms)))
}

/// Number of windows a `total_ms` tape needs.
pub fn window_count(total_ms: u64) -> usize {
    let (mut stitched, mut n) = (0, 0);
    while let Some((_, end)) = next_window(stitched, n, total_ms) {
        stitched = end;
        n += 1;
    }
    n
}

/// Join chunk texts in tape order, emitting each shared overlap boundary
/// once. The overlap is the longest run of at least two (normalized) words
/// (three when an edge word is cut),
/// up to `max_overlap_words`, that ends the text so far and starts the next
/// chunk; a window edge may cut a word, so the run's first word in the next
/// chunk may be a suffix of the earlier one and its last word in the earlier
/// text may be a prefix of the next one. The fuller spelling of each shared
/// word is kept. A single shared word is not an overlap (it may be a real
/// repetition), and repetitions outside the overlap are kept.
pub fn stitch(chunks: &[&str], max_overlap_words: usize) -> String {
    let norm = |w: &str| words(w).join("");
    let mut out: Vec<(String, String)> = Vec::new();
    for chunk in chunks {
        let next: Vec<(String, String)> = chunk
            .split_whitespace()
            .map(|w| (w.to_string(), norm(w)))
            .collect();
        let limit = max_overlap_words.min(out.len()).min(next.len());
        let mut overlap = 0;
        for k in (2..=limit).rev() {
            let tail = &out[out.len() - k..];
            let head = &next[..k];
            // Exact runs need two words; a run that relies on a cut word
            // at either edge needs three, so a coincidence ("data set" /
            // "a set") is not taken for an overlap.
            let exact = (0..k).all(|i| tail[i].1 == head[i].1);
            let matches = exact
                || (k >= 3
                    && (0..k).all(|i| {
                        let (a, b) = (&tail[i].1, &head[i].1);
                        a == b
                            || (i == 0 && !b.is_empty() && a.ends_with(b.as_str()))
                            || (i == k - 1 && !a.is_empty() && b.starts_with(a.as_str()))
                    }));
            if matches {
                overlap = k;
                break;
            }
        }
        let start = out.len() - overlap;
        for i in 0..overlap {
            if next[i].1.len() > out[start + i].1.len() {
                out[start + i] = next[i].clone();
            }
        }
        out.extend(next.into_iter().skip(overlap));
    }
    out.into_iter()
        .map(|(w, _)| w)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Words that fit comfortably in [`OVERLAP_MS`] of fast speech.
pub const OVERLAP_WORDS: usize = 25;

/// Whether the newest audio is flat: every sample within ±[`FLAT_PEAK`].
pub fn is_flat(samples: &[i16]) -> bool {
    samples.iter().all(|s| s.unsigned_abs() <= FLAT_PEAK as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mangled_transcripts_are_rejected() {
        assert_eq!(check_transcript("  ", 1000), Err(Rejection::Empty));
        assert_eq!(check_transcript("Hello there.", 2000), Ok(()));
        // Quint mangled(): > 30 s speech with < 5 words.
        assert_eq!(
            check_transcript("one two three four", 30_001),
            Err(Rejection::TooFewWords {
                words: 4,
                speech_secs: 30
            })
        );
        assert_eq!(check_transcript("one two three four", 30_000), Ok(()));
        assert_eq!(check_transcript("one two three four five", 30_001), Ok(()));
        assert_eq!(
            check_transcript(&"thank you for watching ".repeat(6), 4000),
            Err(Rejection::RepetitionLoop)
        );
        assert_eq!(
            check_transcript(&"you ".repeat(9), 4000),
            Err(Rejection::RepetitionLoop)
        );
        // Ordinary emphasis is not a loop.
        assert_eq!(
            check_transcript("no no no, I said very very good", 3000),
            Ok(())
        );
    }

    #[test]
    fn active_speech_counts_voiced_runs_only() {
        let rate = 16_000;
        let tone: Vec<i16> = (0..rate * 2)
            .map(|i| ((i as f32 * 0.07).sin() * 8000.0) as i16)
            .collect();
        let mut s = vec![0i16; rate as usize];
        s.extend(&tone);
        let ms = active_speech_ms(&s, rate);
        assert!((1950..=2010).contains(&ms), "{ms}");
        assert_eq!(active_speech_ms(&vec![0; 16_000], rate), 0);
    }

    #[test]
    fn windows_match_the_quint_long_take() {
        // 35 minutes: 8 windows, the second starts 5 s before the first ends.
        let total = 35 * 60_000;
        assert_eq!(next_window(0, 0, total), Some((0, 300_000)));
        assert_eq!(next_window(300_000, 1, total), Some((295_000, 595_000)));
        assert_eq!(window_count(total), 8);
        let mut stitched = 0;
        let mut n = 0;
        let mut last = (0, 0);
        while let Some(w) = next_window(stitched, n, total) {
            assert!(w.1 - w.0 <= WINDOW_MS);
            last = w;
            stitched = w.1;
            n += 1;
        }
        assert_eq!(last.1 - last.0, 35_000, "tail is shorter");
        assert_eq!(window_count(2_000), 1);
        assert_eq!(next_window(2_000, 1, 2_000), None);
        // Two hours fit the same window bound.
        assert!(window_count(120 * 60_000) <= 25);
    }

    #[test]
    fn stitching_emits_the_overlap_once_and_keeps_real_repetition() {
        let a = "we agreed to ship on Friday. The plan is";
        let b = "the plan is to test on Thursday";
        assert_eq!(
            stitch(&[a, b], OVERLAP_WORDS),
            "we agreed to ship on Friday. The plan is to test on Thursday"
        );
        // A repetition with nothing shared at the boundary stays.
        assert_eq!(stitch(&["go go", "team"], OVERLAP_WORDS), "go go team");
        assert_eq!(stitch(&["one"], OVERLAP_WORDS), "one");
        // One shared word is not an overlap: a real "no no" survives.
        assert_eq!(
            stitch(&["I said no", "no I will not"], OVERLAP_WORDS),
            "I said no no I will not"
        );
        // A window edge cutting a word on either side.
        assert_eq!(
            stitch(
                &[
                    "the plan is to test on Thurs",
                    "plan is to test on Thursday at noon"
                ],
                OVERLAP_WORDS
            ),
            "the plan is to test on Thursday at noon"
        );
        assert_eq!(
            stitch(&["ship the plan is to", "lan is to test"], OVERLAP_WORDS),
            "ship the plan is to test"
        );
        // A coincidental two-word near-match is not an overlap.
        assert_eq!(
            stitch(
                &["we looked at the data set", "a set of tools helped"],
                OVERLAP_WORDS
            ),
            "we looked at the data set a set of tools helped"
        );
    }

    #[test]
    fn flat_means_digital_silence_not_a_quiet_room() {
        assert!(is_flat(&[0, 1, -2, 8, -8]));
        assert!(!is_flat(&[0, 30, -40]));
        assert!(is_flat(&[]));
    }
}
