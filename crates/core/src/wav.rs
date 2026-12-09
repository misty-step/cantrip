//! Minimal 16 kHz mono PCM16 WAV helpers: read samples (tolerating a header
//! whose sizes were never finalized after a crash), encode, and measure speech
//! energy.

use std::io::{self, Write};
use std::path::Path;

pub const SAMPLE_RATE: u32 = 16_000;

/// Frame length for energy analysis.
const FRAME_MS: u32 = 30;
/// RMS above this (≈ -36 dBFS) counts as voiced.
pub const VOICE_RMS: f32 = 0.016;
/// Consecutive voiced time needed to count as speech.
const MIN_VOICED_MS: u32 = 90;

/// Read PCM16 samples (first channel) and the file's sample rate. Accepts a
/// header with zero/garbage data length by using the file length.
pub fn read_pcm16(path: &Path) -> io::Result<(Vec<i16>, u32)> {
    decode_pcm16(&std::fs::read(path)?)
}

/// Decode a WAV byte buffer; see [`read_pcm16`].
pub fn decode_pcm16(bytes: &[u8]) -> io::Result<(Vec<i16>, u32)> {
    let pcm = pcm16_data(bytes)?;
    Ok((pcm.samples().collect(), pcm.rate))
}

/// Data-chunk size meaning "streaming: the PCM runs to end of file". Cantrip
/// writes it once a tape passes 4 GiB ([`size_fields`]), so it is never a
/// literal byte count, even when ≥ `0xFFFFFFFF` bytes follow.
pub const STREAMING_SIZE: u32 = u32::MAX;

/// The located PCM of a WAV buffer, borrowed (no copy, so it also works on a
/// memory-mapped multi-GiB file).
#[derive(Clone, Copy, Debug)]
pub struct Pcm16<'a> {
    /// Whole interleaved frames only; a torn trailing frame is dropped.
    pub data: &'a [u8],
    pub channels: u16,
    pub rate: u32,
}

impl Pcm16<'_> {
    pub fn frames(&self) -> usize {
        self.data.len() / (2 * self.channels as usize)
    }
    /// First-channel samples, in order.
    pub fn samples(&self) -> impl Iterator<Item = i16> + '_ {
        self.data
            .chunks_exact(2 * self.channels as usize)
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
    }
    /// First-channel sample of frame `i`.
    pub fn sample(&self, i: usize) -> Option<i16> {
        let at = i.checked_mul(2 * self.channels as usize)?;
        let s = self.data.get(at..at + 2)?;
        Some(i16::from_le_bytes([s[0], s[1]]))
    }
}

/// Locate the PCM16 data of a WAV buffer. The data chunk ends at its declared
/// size, except that an unfinalized size (0), a size past the buffer (crash
/// before the header caught up) and [`STREAMING_SIZE`] all mean "to EOF".
pub fn pcm16_data(bytes: &[u8]) -> io::Result<Pcm16<'_>> {
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("not a RIFF/WAVE file"));
    }
    let mut pos = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap());
        let len = size as usize;
        let body = pos + 8;
        if id == b"fmt " {
            if body + 16 > bytes.len() {
                return Err(bad("truncated fmt chunk"));
            }
            let f = &bytes[body..body + 16];
            fmt = Some((
                u16::from_le_bytes([f[0], f[1]]),
                u16::from_le_bytes([f[2], f[3]]),
                u32::from_le_bytes([f[4], f[5], f[6], f[7]]),
                u16::from_le_bytes([f[14], f[15]]),
            ));
        } else if id == b"data" {
            let (format, channels, rate, bits) = fmt.ok_or_else(|| bad("data before fmt"))?;
            if !(format == 1 || format == 0xFFFE) || bits != 16 || channels == 0 {
                return Err(bad("only PCM16 WAV is supported"));
            }
            let end = if size == 0 || size == STREAMING_SIZE || body + len > bytes.len() {
                bytes.len()
            } else {
                body + len
            };
            let frame = 2 * channels as usize;
            let whole = (end - body) / frame * frame;
            return Ok(Pcm16 {
                data: &bytes[body..body + whole],
                channels,
                rate,
            });
        }
        pos = body + len + (len & 1);
    }
    Err(bad("no data chunk"))
}

/// Encode PCM16 mono samples as a complete WAV byte buffer.
pub fn encode_pcm16(samples: &[i16], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Root-mean-square level of `samples`, 0.0..=1.0.
pub fn rms(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples
        .iter()
        .map(|&s| {
            let x = s as f64 / 32768.0;
            x * x
        })
        .sum();
    ((sum / samples.len() as f64).sqrt() as f32).min(1.0)
}

/// True when `samples` contain speech energy: voiced 30 ms frames sustained
/// for ≥ 90 ms (so a 180 ms "no" counts).
pub fn has_speech(samples: &[i16], rate: u32) -> bool {
    let frame = (rate * FRAME_MS / 1000).max(1) as usize;
    let needed = MIN_VOICED_MS.div_ceil(FRAME_MS) as usize;
    let mut run = 0;
    for chunk in samples.chunks(frame) {
        if rms(chunk) >= VOICE_RMS {
            run += 1;
            if run >= needed {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

/// Canonical PCM tape header. Only size fields change after creation.
/// There is no duration ceiling: past 4 GiB (~37 h) the size fields saturate
/// at `0xFFFFFFFF`, the streaming-WAV convention, and every Cantrip reader
/// ([`tape_layout`], [`decode_pcm16`]) takes the PCM length from the file.
pub fn tape_header(samples: u64) -> io::Result<Vec<u8>> {
    let mut header = encode_pcm16(&[], SAMPLE_RATE);
    write_sizes(&mut header, samples.saturating_mul(2));
    Ok(header)
}

/// (RIFF size, data size) for `data_bytes` of PCM, saturating instead of failing.
pub fn size_fields(data_bytes: u64) -> (u32, u32) {
    let riff = u32::try_from(data_bytes.saturating_add(36)).unwrap_or(STREAMING_SIZE);
    let data = u32::try_from(data_bytes).unwrap_or(STREAMING_SIZE);
    (riff, data)
}

fn write_sizes(header: &mut [u8], data_bytes: u64) {
    let (riff, data) = size_fields(data_bytes);
    header[4..8].copy_from_slice(&riff.to_le_bytes());
    header[40..44].copy_from_slice(&data.to_le_bytes());
}

/// Locate PCM in both canonical tapes and WAVs made by earlier OS adapters.
/// Header size fields may lag behind the last physical append.
pub fn tape_layout(file: &mut std::fs::File) -> io::Result<(u64, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "invalid Cantrip PCM tape");
    let len = file.metadata()?.len();
    file.rewind()?;
    let mut riff = [0; 12];
    file.read_exact(&mut riff)?;
    if &riff[..4] != b"RIFF" || &riff[8..] != b"WAVE" {
        return Err(bad());
    }
    let mut format_ok = false;
    loop {
        let mut chunk = [0; 8];
        file.read_exact(&mut chunk)?;
        let size = u32::from_le_bytes(chunk[4..].try_into().unwrap()) as u64;
        let start = file.stream_position()?;
        match &chunk[..4] {
            b"fmt " if size >= 16 => {
                let mut fmt = [0; 16];
                file.read_exact(&mut fmt)?;
                format_ok = matches!(u16::from_le_bytes([fmt[0], fmt[1]]), 1 | 0xfffe)
                    && fmt[2..8] == [1, 0, 0x80, 0x3e, 0, 0]
                    && fmt[12..] == [2, 0, 16, 0];
            }
            b"data" if format_ok => return Ok((start, (len - start) / 2)),
            _ => {}
        }
        if start + size + (size & 1) > len {
            return Err(bad());
        }
        file.seek(SeekFrom::Start(start + size + (size & 1)))?;
    }
}

pub fn repair_tape(path: &Path) -> io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    if file.metadata()?.len() < 44 {
        file.write_all(&tape_header(0)?)?;
    }
    let (offset, samples) = tape_layout(&mut file)?;
    let len = offset + samples * 2;
    let size = u32::try_from(len - 8).unwrap_or(u32::MAX);
    file.set_len(len)?;
    file.seek(SeekFrom::Start(4))?;
    file.write_all(&size.to_le_bytes())?;
    file.seek(SeekFrom::Start(offset - 4))?;
    file.write_all(&size_fields(samples * 2).1.to_le_bytes())?;
    file.sync_all()
}

/// The recorder appends interleaved little-endian mono PCM here. A sample is
/// exposed to live recognition only after its write reaches durable storage.
pub struct TapeWriter {
    file: std::fs::File,
    data_len: u64,
    pub signal: std::sync::Arc<std::sync::Mutex<crate::guards::InputSignal>>,
}

impl TapeWriter {
    pub fn open(path: &Path) -> io::Result<Self> {
        use std::io::{Seek, SeekFrom};
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .truncate(false)
            .create(true)
            .mode(0o600)
            .open(path)?;
        if file.metadata()?.len() == 0 {
            file.write_all(&tape_header(0)?)?;
            file.sync_all()?;
        }
        if file.metadata()?.len() != 44 {
            return Err(io::Error::other("tape already contains audio"));
        }
        file.seek(SeekFrom::End(0))?;
        Ok(Self {
            data_len: 0,
            file,
            signal: Default::default(),
        })
    }
    pub fn append(&mut self, pcm: &[u8]) -> io::Result<()> {
        if !pcm.len().is_multiple_of(2) {
            return Err(io::Error::other("incomplete PCM16 sample"));
        }
        use std::os::unix::fs::FileExt;
        let size = self.data_len + pcm.len() as u64;
        let (riff, data) = size_fields(size);
        self.file.write_all(pcm)?;
        self.file.write_all_at(&riff.to_le_bytes(), 4)?;
        self.file.write_all_at(&data.to_le_bytes(), 40)?;
        self.data_len = size;
        self.file.sync_data()?;
        self.signal.lock().unwrap().observe(pcm);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: u32, amp: f32) -> Vec<i16> {
        let n = SAMPLE_RATE * ms / 1000;
        (0..n)
            .map(|i| ((i as f32 * 0.07).sin() * amp * 32767.0) as i16)
            .collect()
    }

    #[test]
    fn encode_then_decode_round_trips() {
        let s = tone(100, 0.5);
        let (back, rate) = decode_pcm16(&encode_pcm16(&s, SAMPLE_RATE)).unwrap();
        assert_eq!(rate, SAMPLE_RATE);
        assert_eq!(back, s);
    }

    #[test]
    fn unfinalized_header_uses_file_length() {
        let s = tone(50, 0.3);
        let mut bytes = encode_pcm16(&s, SAMPLE_RATE);
        bytes[40..44].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(decode_pcm16(&bytes).unwrap().0, s);
        bytes[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(decode_pcm16(&bytes).unwrap().0, s);
    }

    #[test]
    fn silence_is_not_speech_but_a_180ms_word_is() {
        assert!(!has_speech(&vec![0; 16_000], SAMPLE_RATE));
        assert!(!has_speech(&tone(1000, 0.005), SAMPLE_RATE));
        let mut s = vec![0i16; 8000];
        s.extend(tone(180, 0.2));
        s.extend(vec![0i16; 8000]);
        assert!(has_speech(&s, SAMPLE_RATE));
    }

    #[test]
    fn rejects_non_wav() {
        assert!(decode_pcm16(b"hello world!").is_err());
    }

    /// A sparse tape whose PCM runs past 4 GiB: a canonical header with
    /// saturated (streaming) sizes, holes for the body, and `tail` written
    /// so its first sample sits past byte `u32::MAX` of PCM.
    pub(crate) fn sparse_tape_past_4gib(dir: &Path, tail: &[i16]) -> (std::path::PathBuf, u64) {
        use std::os::unix::fs::FileExt;
        let head = (1u64 << 31) + 3; // samples before the tail: 4 GiB + 6 bytes
        let samples = head + tail.len() as u64;
        let path = dir.join("long.wav");
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(44 + samples * 2).unwrap();
        let header = tape_header(samples).unwrap();
        assert_eq!(header[40..44], STREAMING_SIZE.to_le_bytes());
        file.write_all_at(&header, 0).unwrap();
        let bytes: Vec<u8> = tail.iter().flat_map(|s| s.to_le_bytes()).collect();
        file.write_all_at(&bytes, 44 + head * 2).unwrap();
        (path, head)
    }

    /// Read-only private mapping (the sparse body costs no RAM).
    struct Map(*mut libc::c_void, usize);
    impl Map {
        fn open(path: &Path) -> Map {
            use std::os::fd::AsRawFd;
            let file = std::fs::File::open(path).unwrap();
            let len = file.metadata().unwrap().len() as usize;
            // SAFETY: a fresh read-only private mapping of a file we own.
            let ptr = unsafe {
                libc::mmap(
                    std::ptr::null_mut(),
                    len,
                    libc::PROT_READ,
                    libc::MAP_PRIVATE,
                    file.as_raw_fd(),
                    0,
                )
            };
            assert_ne!(ptr, libc::MAP_FAILED);
            Map(ptr, len)
        }
        fn bytes(&self) -> &[u8] {
            // SAFETY: the mapping lives as long as `self` and is never written.
            unsafe { std::slice::from_raw_parts(self.0 as *const u8, self.1) }
        }
    }
    impl Drop for Map {
        fn drop(&mut self) {
            // SAFETY: unmaps exactly what `open` mapped.
            unsafe { libc::munmap(self.0, self.1) };
        }
    }

    #[test]
    fn streaming_size_is_never_a_literal_length() {
        // Exactly `0xFFFFFFFF` bytes cannot be whole PCM16 frames, so the
        // sentinel is unambiguous: it always means "to EOF".
        let s = tone(20, 0.4);
        let mut bytes = encode_pcm16(&s, SAMPLE_RATE);
        bytes[40..44].copy_from_slice(&STREAMING_SIZE.to_le_bytes());
        bytes.extend_from_slice(&[7, 0, 9]); // one more sample + a torn byte
        let pcm = pcm16_data(&bytes).unwrap();
        assert_eq!(pcm.frames(), s.len() + 1);
        assert_eq!(pcm.sample(s.len()), Some(7));
        assert_eq!(size_fields(u64::from(u32::MAX) + 1).1, STREAMING_SIZE);
    }

    /// Regression for the cold-verification finding: with more than
    /// `0xFFFFFFFF` PCM bytes on disk, the decoder used to read the sentinel
    /// as a byte count and drop every sample after 4 GiB.
    #[test]
    fn decoder_keeps_samples_past_4_gib_of_a_streaming_tape() {
        let dir = tempfile::tempdir().unwrap();
        let tail: Vec<i16> = (1..=4096).map(|i| (i * 7 - 9000) as i16).collect();
        let (path, head) = sparse_tape_past_4gib(dir.path(), &tail);
        let map = Map::open(&path);
        let pcm = pcm16_data(map.bytes()).unwrap();
        assert_eq!(pcm.rate, SAMPLE_RATE);
        assert_eq!(pcm.frames() as u64, head + tail.len() as u64);
        assert!(
            pcm.data.len() as u64 > u32::MAX as u64,
            "nothing past 4 GiB dropped"
        );
        for (i, want) in tail.iter().enumerate() {
            assert_eq!(pcm.sample(head as usize + i), Some(*want), "sample {i}");
        }
        assert_eq!(
            pcm.sample(head as usize - 1),
            Some(0),
            "sparse body is silence"
        );
        assert_eq!(pcm.sample(head as usize + tail.len()), None);

        // The streaming reader (tape layout → recognition windows) agrees.
        let mut file = std::fs::File::open(&path).unwrap();
        assert_eq!(
            tape_layout(&mut file).unwrap(),
            (44, head + tail.len() as u64)
        );
        let mut tape = crate::chunker::Tape::open(&path).unwrap();
        let window = tape.window(head - 10, head + tail.len() as u64).unwrap();
        let back = pcm16_data(&window).unwrap();
        assert_eq!(back.samples().skip(10).collect::<Vec<_>>(), tail);

        // Repair keeps every byte and the streaming sizes.
        repair_tape(&path).unwrap();
        let map = Map::open(&path);
        assert_eq!(map.bytes()[40..44], STREAMING_SIZE.to_le_bytes());
        assert_eq!(map.bytes()[4..8], STREAMING_SIZE.to_le_bytes());
        let pcm = pcm16_data(map.bytes()).unwrap();
        assert_eq!(
            pcm.sample(head as usize + tail.len() - 1),
            tail.last().copied()
        );
    }

    /// The full owned decode of a > 4 GiB tape. Needs ~9 GiB of free memory,
    /// so it is opt-in: `cargo test -p cantrip-core -- --ignored past_4_gib`.
    #[test]
    #[ignore]
    fn read_pcm16_returns_every_sample_past_4_gib() {
        let dir = tempfile::tempdir().unwrap();
        let tail = [1i16, -2, 3, -4];
        let (path, head) = sparse_tape_past_4gib(dir.path(), &tail);
        let (samples, rate) = read_pcm16(&path).unwrap();
        assert_eq!(rate, SAMPLE_RATE);
        assert_eq!(samples.len() as u64, head + 4);
        assert_eq!(samples[head as usize..], tail);
    }
}
