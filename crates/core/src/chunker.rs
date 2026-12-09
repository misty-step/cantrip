//! Bounded overlapping reads from immutable sample intervals.
use crate::{guards::normalized, wav};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub const CHUNK_THRESHOLD_SECS: u64 = 180;
pub const OVERLAP_SECS: u64 = 4;
/// Most rewrite requests in flight at once: the bound on callers here
/// ([`map_ordered`] workers) and, enforced by `OpenRouter::rewrite`, on
/// outstanding transport calls, counting ones whose caller already timed out.
/// A 36-minute take (13 windows) cleans in three rounds, not thirteen.
pub const REWRITE_CONCURRENCY: usize = 6;
const RATE: u64 = wav::SAMPLE_RATE as u64;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AcceptedChunk {
    pub start: u64,
    pub end: u64,
    pub text: String,
    #[serde(default)]
    pub active_ms: u64,
    #[serde(default)]
    pub on_device: bool,
}

pub struct Tape {
    file: File,
    offset: u64,
    pub samples: u64,
}

impl Tape {
    pub fn open(path: &Path) -> io::Result<Self> {
        let mut file = File::open(path)?;
        let (offset, samples) = wav::tape_layout(&mut file)?;
        Ok(Self {
            file,
            offset,
            samples,
        })
    }
    pub fn next_bounds(&self, cursor: u64) -> Option<(u64, u64)> {
        if cursor >= self.samples {
            return None;
        }
        let start = cursor.saturating_sub(OVERLAP_SECS * RATE);
        Some((
            start,
            (start + CHUNK_THRESHOLD_SECS * RATE).min(self.samples),
        ))
    }
    pub fn window(&mut self, start: u64, end: u64) -> io::Result<Vec<u8>> {
        if end <= start || end > self.samples || end - start > CHUNK_THRESHOLD_SECS * RATE {
            return Err(io::Error::other("invalid tape interval"));
        }
        let mut bytes = wav::tape_header(end - start)?;
        bytes.resize(44 + (end - start) as usize * 2, 0);
        self.file.seek(SeekFrom::Start(self.offset + 2 * start))?;
        self.file.read_exact(&mut bytes[44..])?;
        Ok(bytes)
    }
}

pub fn active_speech_secs(wav: &[u8]) -> f64 {
    wav[44..]
        .chunks(640)
        .filter(|frame| {
            let samples = frame.as_chunks::<2>().0;
            let energy: f64 = samples
                .iter()
                .map(|b| (i16::from_le_bytes(*b) as f64 / 32768.0).powi(2))
                .sum();
            energy >= samples.len() as f64 * (wav::VOICE_RMS as f64).powi(2)
        })
        .map(|f| f.len() / 2)
        .sum::<usize>() as f64
        / RATE as f64
}

/// Keep the original punctuation and spacing outside the aligned boundary.
pub(crate) fn unique_parts(
    chunks: &[AcceptedChunk],
) -> impl Iterator<Item = (&AcceptedChunk, &str)> {
    let mut previous_end = 0u64;
    let mut last = "";
    chunks.iter().map(move |chunk| {
        let overlap = previous_end
            .saturating_sub(chunk.start)
            .min(OVERLAP_SECS * RATE);
        // Eight words per second bounds alignment to the spoken overlap.
        let word_limit = (overlap * 8).div_ceil(RATE) as usize;
        let tail: Vec<_> = last
            .split_whitespace()
            .rev()
            .take(word_limit)
            .map(normalized)
            .collect();
        let mut words = chunk.text.split_whitespace();
        let prefix: Vec<_> = words.clone().take(tail.len()).map(normalized).collect();
        let shared = (1..=prefix.len())
            .rev()
            .find(|&n| tail[..n].iter().rev().eq(prefix[..n].iter()))
            .unwrap_or(0);
        let unique = if let Some(first) = words.nth(shared) {
            let offset = first.as_ptr() as usize - chunk.text.as_ptr() as usize;
            chunk.text[offset..].trim_end()
        } else {
            ""
        };
        last = &chunk.text;
        previous_end = chunk.end;
        (chunk, unique)
    })
}
pub fn stitch_chunks(chunks: &[AcceptedChunk]) -> String {
    unique_parts(chunks)
        .map(|(_, text)| text)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `f` over every item on at most `workers` scoped threads, results in input
/// order. Each worker takes the next unstarted item, so one slow item never
/// holds back the rest. A single item (or worker) runs inline.
pub fn map_ordered<T: Sync, R: Send>(
    items: &[T],
    workers: usize,
    f: impl Fn(&T) -> R + Sync,
) -> Vec<R> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Mutex, PoisonError};
    let workers = workers.clamp(1, items.len().max(1));
    if workers == 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(i) else { break };
                let r = f(item);
                *slots[i].lock().unwrap_or_else(PoisonError::into_inner) = Some(r);
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .unwrap_or_else(PoisonError::into_inner)
                .expect("every item mapped")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn map_ordered_keeps_input_order_whatever_finishes_first() {
        let items: Vec<u64> = (0..12).collect();
        // Earlier items are slower, so completion order is reversed.
        let out = map_ordered(&items, 6, |&i| {
            std::thread::sleep(Duration::from_millis(5 * (12 - i)));
            i * 10
        });
        assert_eq!(out, (0..12).map(|i| i * 10).collect::<Vec<_>>());
    }

    #[test]
    fn map_ordered_never_exceeds_its_worker_bound() {
        let (live, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let items = [(); 40];
        let out = map_ordered(&items, REWRITE_CONCURRENCY, |_| {
            let n = live.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(n, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(10));
            live.fetch_sub(1, Ordering::SeqCst);
        });
        assert_eq!(out.len(), 40);
        let peak = peak.into_inner();
        assert!(peak <= REWRITE_CONCURRENCY, "peak {peak}");
        assert!(peak > 1, "ran in parallel");
    }

    #[test]
    fn map_ordered_runs_twelve_half_second_items_in_two_rounds() {
        let items: Vec<usize> = (0..12).collect();
        let t = Instant::now();
        let out = map_ordered(&items, REWRITE_CONCURRENCY, |&i| {
            std::thread::sleep(Duration::from_millis(500));
            i
        });
        let took = t.elapsed();
        assert_eq!(out, items);
        assert!(took < Duration::from_millis(1_500), "{took:?}, not 6 s");
    }

    #[test]
    fn map_ordered_handles_empty_single_and_zero_workers() {
        assert!(map_ordered(&[] as &[u8], 6, |&b| b).is_empty());
        assert_eq!(map_ordered(&[7u8], 6, |&b| b + 1), vec![8]);
        assert_eq!(map_ordered(&[1u8, 2, 3], 0, |&b| b * 2), vec![2, 4, 6]);
        // Zero-sized items still map to their own slots.
        assert_eq!(map_ordered(&[(), (), ()], 3, |_| 1).len(), 3);
    }
}
