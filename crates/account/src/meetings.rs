//! A finished meeting reaches the person's other devices as an ordinary note:
//! its readable transcript, and both sides mixed into one sound file that is
//! made while it is sent. The meeting's own files are only read.
use crate::{Map, Result, vault::STORAGE};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const RATE: usize = 16_000;
const HEADER: usize = 44;
/// A note needs a sound file, so a meeting without audio gets a tenth of a
/// second of silence.
pub const SILENCE: usize = HEADER + RATE / 10 * 2;

/// When a finished meeting started, in seconds. `None` for one that is still
/// recording, waiting for its transcript, or isn't a meeting.
pub fn started(folder: &Path) -> Option<f64> {
    let details = details(folder)?;
    let named = details["id"].as_str() == folder.file_name()?.to_str();
    let done = details["status"] == "complete" && folder.join("transcript.md").is_file();
    (named && done).then_some(details["created_at_ms"].as_f64()? / 1000.)
}
fn details(folder: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(folder.join("manifest.json")).ok()?).ok()
}

/// The title and the words, with names and times.
pub fn texts(folder: &Path) -> Result<Map> {
    let page = fs::read_to_string(folder.join("transcript.md")).map_err(|_| STORAGE)?;
    let (title, words) = page.split_once('\n').unwrap_or((&page, ""));
    let details = details(folder).unwrap_or_default();
    let notes = &details["notes"];
    if notes["written_by"]["writer"] == "helium" {
        let title = if details["title_source"] == "default" {
            &notes["title"]
        } else {
            &details["title"]
        };
        let mut texts = Map::new();
        for (name, value) in [
            ("title.txt", title.as_str()),
            ("summary.txt", notes["summary"].as_str()),
            ("final.txt", Some(words)),
        ] {
            if let Some(text) = value.map(str::trim).filter(|t| !t.is_empty()) {
                texts.insert(name.into(), text.into());
            }
        }
        return Ok(texts);
    }
    let summary = notes["summary"].as_str();
    let words = [summary.unwrap_or_default().trim(), words.trim()];
    let words = words.into_iter().filter(|part| !part.is_empty());
    let mut texts = Map::new();
    for (name, text) in [
        (
            "title.txt",
            title.trim_start_matches("# ").trim().to_owned(),
        ),
        ("final.txt", words.collect::<Vec<_>>().join("\n\n")),
    ] {
        if !text.is_empty() {
            texts.insert(name.into(), text);
        }
    }
    Ok(texts)
}

/// Both sides, lined up by when each began.
pub struct Mix(Vec<Track>);
struct Track {
    path: PathBuf,
    file: File,
    start: u64,
    samples: usize,
    float: bool,
    /// Samples of silence before it.
    lead: usize,
}
impl Mix {
    pub fn open(folder: &Path) -> Result<Self> {
        let details = details(folder).ok_or(STORAGE)?;
        let recorded = ["system", "microphone"].into_iter().filter_map(|side| {
            let track = &details[side];
            let path = folder.join(format!("{side}.wav"));
            // Recovery counts no samples in a file that it can't read, and
            // the audio can expire before the transcript does.
            let here = track["samples"].as_u64()? > 0 && path.is_file();
            here.then(|| (path, track["first_arrival_us"].as_u64().unwrap_or(0)))
        });
        let recorded: Vec<_> = recorded.collect();
        let first = recorded.iter().map(|(_, at)| *at).min().unwrap_or(0);
        let tracks = recorded.into_iter().map(|(path, at)| {
            let lead = (at - first) as usize * RATE / 1_000_000;
            Track::open(path, lead).ok_or(STORAGE)
        });
        Ok(Self(tracks.collect::<Result<_>>()?))
    }
    pub fn files(&self) -> Vec<PathBuf> {
        self.0.iter().map(|track| track.path.clone()).collect()
    }
    pub fn size(&self) -> usize {
        let ends = self.0.iter().map(|track| track.lead + track.samples);
        ends.max().map_or(SILENCE, |end| HEADER + end.max(1) * 2)
    }
    /// Part of the finished file. The header and every block have an even
    /// length, so a part never begins inside a sample.
    pub fn read(&mut self, start: usize, length: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(length);
        if start == 0 {
            out.extend(header(self.size()));
        }
        let mut sum = vec![0_i16; (length - out.len()) / 2];
        for track in &mut self.0 {
            track.add(start.saturating_sub(HEADER) / 2, &mut sum)?;
        }
        out.extend(sum.into_iter().flat_map(i16::to_le_bytes));
        Ok(out)
    }
}
impl Track {
    /// Mono at 16 kHz, 32-bit float or 16-bit: all that meetings record.
    fn open(path: PathBuf, lead: usize) -> Option<Self> {
        let mut file = File::open(&path).ok()?;
        let length = file.metadata().ok()?.len();
        let mut head = [0; 12];
        file.read_exact(&mut head).ok()?;
        if &head[..4] != b"RIFF" || &head[8..] != b"WAVE" {
            return None;
        }
        let four =
            |b: &[u8], at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
        let (mut at, mut float) = (12, None);
        loop {
            let mut part = [0; 8];
            file.seek(SeekFrom::Start(at)).ok()?;
            file.read_exact(&mut part).ok()?;
            let size = u64::from(four(&part, 4)?);
            at += 8;
            if &part[..4] == b"fmt " {
                let mut format = [0; 16];
                file.read_exact(&mut format).ok()?;
                // The kind of sample isn't checked: Cantrip's 32-bit files
                // are float and its 16-bit files aren't.
                let mono = format[2..4] == [1, 0] && four(&format, 4)? as usize == RATE;
                float = match format[14] {
                    32 if mono => Some(true),
                    16 if mono => Some(false),
                    _ => return None,
                };
            } else if &part[..4] == b"data" {
                let float = float?;
                // A crash leaves the size at zero. The samples are there.
                let room = length - at;
                let size = if size == 0 || size > room { room } else { size };
                let samples = size as usize / if float { 4 } else { 2 };
                return Some(Self {
                    path,
                    file,
                    start: at,
                    samples,
                    float,
                    lead,
                });
            }
            at += size + size % 2;
        }
    }
    fn add(&mut self, at: usize, sum: &mut [i16]) -> Result<()> {
        let from = at.max(self.lead);
        let to = (at + sum.len()).min(self.lead + self.samples);
        if from >= to {
            return Ok(());
        }
        let width = if self.float { 4 } else { 2 };
        let mut raw = vec![0; (to - from) * width];
        let place = self.start + ((from - self.lead) * width) as u64;
        self.file
            .seek(SeekFrom::Start(place))
            .map_err(|_| STORAGE)?;
        self.file.read_exact(&mut raw).map_err(|_| STORAGE)?;
        for (sum, raw) in sum[from - at..].iter_mut().zip(raw.chunks_exact(width)) {
            let sample = if self.float {
                let loud = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                (loud.clamp(-1., 1.) * f32::from(i16::MAX)).round() as i16
            } else {
                i16::from_le_bytes([raw[0], raw[1]])
            };
            *sum = sum.saturating_add(sample);
        }
        Ok(())
    }
}
fn header(size: usize) -> Vec<u8> {
    let mut out = b"RIFF".to_vec();
    out.extend((size as u32 - 8).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend((RATE as u32).to_le_bytes());
    out.extend((RATE as u32 * 2).to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend((size as u32 - HEADER as u32).to_le_bytes());
    out
}
