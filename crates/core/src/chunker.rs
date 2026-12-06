//! Bounded overlapping reads from immutable sample intervals.
use crate::{guards::normalized, wav};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub const CHUNK_THRESHOLD_SECS: u64 = 180;
pub const OVERLAP_SECS: u64 = 4;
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
    #[serde(default)]
    pub engine: String,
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
