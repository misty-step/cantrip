//! One independent, owner-only folder per intentional dictation. A bounded
//! writer checkpoints playable PCM while the microphone is still open.
//! History can rotate its own links without expiring these originals.
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::{app_paths, durable};

const BLOCK: usize = 8_000; // half a second of mono audio
static NEXT: AtomicU64 = AtomicU64::new(0);

pub fn root() -> io::Result<PathBuf> {
    app_paths::support_dir()
        .map(|dir| dir.join("archive"))
        .map_err(|_| io::Error::other("Application data directory unavailable"))
}

pub fn enabled() -> bool {
    !cfg!(test)
        && super::config::Config::load_cached_for_ui()
            .recording
            .keep_audio
}

pub(crate) fn warn(error: &io::Error) {
    tracing::error!(kind = ?error.kind(), "Cantrip archive write failed");
    super::health::record_fallback(
        "Archive",
        "Recording may be incomplete",
        "Check free space and folder permissions. Save a copy from History.",
    );
    #[cfg(not(test))]
    crate::rune_ui::notices::show_warning(
        "Archive write failed. Check disk space.".into(),
        std::time::Duration::from_secs(8),
    );
}

#[derive(Clone, Debug)]
pub struct Take {
    pub dir: PathBuf,
    writer: Arc<Mutex<Option<JoinHandle<io::Result<()>>>>>,
    pub samples: usize,
}

impl Take {
    pub fn save(&self, name: &str, text: &str) {
        // A short take can finish inference before the writer was scheduled.
        // Only wait in this exceptional case, never on the capture thread.
        if !self.dir.is_dir()
            && let Err(error) = self.wait_for_audio()
        {
            warn(&error);
        }
        if let Err(error) = durable::write_private(&self.dir.join(name), text.as_bytes()) {
            warn(&error);
        }
    }

    fn wait_for_audio(&self) -> io::Result<()> {
        let mut writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(handle) = writer.take() {
            handle
                .join()
                .map_err(|_| io::Error::other("Audio writer stopped"))??;
        }
        Ok(())
    }

    pub fn link(&self, dest: &Path) -> io::Result<()> {
        self.wait_for_audio()?;
        let original = self.dir.join("audio.wav");
        if original.metadata()?.len() != 44 + self.samples as u64 * 2 {
            return Err(io::Error::other("Incomplete archived recording"));
        }
        link_audio(&original, dest)
    }
}

enum Message {
    Audio(Vec<f32>),
    Finish(Vec<f32>, usize),
}

pub struct Tape {
    take: Take,
    tx: SyncSender<Message>,
    sent: usize,
}

impl Tape {
    #[cfg(test)]
    pub(crate) fn fixture(dir: PathBuf) -> (Self, Take) {
        let tape = Self::at(dir).unwrap();
        let take = tape.take.clone();
        (tape, take)
    }

    pub fn start() -> Option<Self> {
        if !enabled() {
            return None;
        }
        match Self::open() {
            Ok(tape) => Some(tape),
            Err(error) => {
                warn(&error);
                None
            }
        }
    }

    fn open() -> io::Result<Self> {
        let id = format!(
            "{}-{}-{}",
            crate::history::now_ms(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        Self::at(root()?.join(id))
    }

    fn at(dir: PathBuf) -> io::Result<Self> {
        let (tx, rx) = sync_channel(32);
        let path = dir.clone();
        let writer = std::thread::Builder::new()
            .name("cantrip-archive".into())
            .spawn(move || {
                let result = write_tape(&path, rx);
                if let Err(error) = &result {
                    warn(error);
                }
                result
            })?;
        Ok(Self {
            take: Take {
                dir,
                writer: Arc::new(Mutex::new(Some(writer))),
                samples: 0,
            },
            tx,
            sent: 0,
        })
    }

    pub fn feed(&mut self, samples: &[f32]) {
        // A full queue never drops a block. It remains in the capture buffer
        // until the next callback or final tail delivery.
        while samples.len().saturating_sub(self.sent) >= BLOCK {
            let end = self.sent + BLOCK;
            if self
                .tx
                .try_send(Message::Audio(samples[self.sent..end].to_vec()))
                .is_err()
            {
                break;
            }
            self.sent = end;
        }
    }

    pub fn finish(mut self, samples: &[f32]) -> Option<Take> {
        let tail = samples[self.sent.min(samples.len())..].to_vec();
        self.take.samples = samples.len();
        match self.tx.try_send(Message::Finish(tail, samples.len())) {
            Ok(()) => (),
            Err(std::sync::mpsc::TrySendError::Full(msg)) => {
                let tx = self.tx;
                if let Err(error) = std::thread::Builder::new()
                    .name("cantrip-tail".into())
                    .spawn(move || {
                        let _ = tx.send(msg);
                    })
                {
                    warn(&error);
                    return None;
                }
            }
            Err(_) => return None,
        }
        Some(self.take)
    }
}

fn write_tape(dir: &Path, rx: Receiver<Message>) -> io::Result<()> {
    let parent = dir
        .parent()
        .ok_or_else(|| io::Error::other("Missing archive root"))?;
    app_paths::create_private_dir(parent)?;
    app_paths::create_new_private_dir(dir)?;
    durable::sync_directory(parent)?;
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(dir.join("audio.wav"))?;
    durable::sync_directory(dir)?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 16_000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut wav = hound::WavWriter::new(BufWriter::new(&file), spec).map_err(io::Error::other)?;
    for message in rx {
        let (samples, end) = match message {
            Message::Audio(samples) => (samples, None),
            Message::Finish(samples, len) => (samples, Some(len)),
        };
        for sample in samples {
            wav.write_sample((sample.clamp(-1., 1.) * 32767.).round() as i16)
                .map_err(io::Error::other)?;
        }
        if let Some(count) = end {
            wav.finalize().map_err(io::Error::other)?;
            // The hotkey release may precede the most recent input callback.
            trim_tail(&file, count)?;
            file.sync_all()?;
            return durable::write_private(&dir.join("captured"), b"");
        }
        wav.flush().map_err(io::Error::other)?;
        file.sync_data()?;
    }
    // Cancellation or interruption leaves the last playable checkpoint.
    wav.finalize().map_err(io::Error::other)?;
    file.sync_all()
}

fn trim_tail(mut file: &File, samples: usize) -> io::Result<()> {
    let bytes = u32::try_from(samples * 2).map_err(io::Error::other)?;
    if file.metadata()?.len() > 44 + u64::from(bytes) {
        file.seek(SeekFrom::Start(4))?;
        file.write_all(&(bytes + 36).to_le_bytes())?;
        file.seek(SeekFrom::Start(40))?;
        file.write_all(&bytes.to_le_bytes())?;
        file.set_len(44 + u64::from(bytes))?;
    }
    Ok(())
}

/// Preserve existing Forever entries once, before the first index rotation.
/// Recording links are cheap even for a large existing collection. Only the
/// explicit Forever setting authorizes importing older, retained material.
pub fn preserve_history(
    history: &Path,
    entries: &[crate::history::HistoryEntry],
) -> io::Result<()> {
    let parent = history
        .parent()
        .ok_or_else(|| io::Error::other("Missing History directory"))?;
    let marker = parent.join("archive-import-v1");
    if marker.exists() {
        return Ok(());
    }
    let archive = parent.join("archive");
    app_paths::create_private_dir(&archive)?;
    let recordings = crate::history::recordings::directory(history);
    for entry in entries {
        let dir = archive.join(format!("history-{}-{}", entry.timestamp_ms, entry.id));
        app_paths::create_private_dir(&dir)?;
        let original = dir.join("history.json");
        if !original.exists() {
            durable::write_private(&original, &serde_json::to_vec(entry)?)?;
        }
        if !dir.join("raw.txt").exists() {
            durable::write_private(&dir.join("raw.txt"), entry.raw_text.as_bytes())?;
        }
        if !dir.join("final.txt").exists() {
            durable::write_private(&dir.join("final.txt"), entry.final_text.as_bytes())?;
        }
        let audio = dir.join("audio.wav");
        if let Some(old) = crate::history::recordings::saved(&recordings, entry)
            && !audio.exists()
        {
            link_audio(&old, &audio)?;
        }
        if audio.exists() && !dir.join("captured").exists() {
            durable::write_private(&dir.join("captured"), b"")?;
        }
    }
    durable::write_private(&marker, b"1")
}

fn link_audio(original: &Path, dest: &Path) -> io::Result<()> {
    if let Err(error) = fs::hard_link(original, dest) {
        if error.kind() == io::ErrorKind::AlreadyExists {
            return Err(error);
        }
        let tmp = dest.with_extension("wav.tmp");
        fs::copy(original, &tmp)?;
        durable::sync_file(&tmp)?;
        durable::rename_atomic(&tmp, dest)?;
    }
    Ok(())
}

/// A dictation's original folder and its attempts, as History knows them.
pub struct Original {
    dir: PathBuf,
    id: u64,
    recorded: u64,
}

/// Finds the originals of History entries, given as ID, time and kept audio.
/// History's audio is a link to the original, so only the same file counts.
/// Without that link, such as after a copy, there is no match.
pub fn originals(history: &Path, kept: Vec<(u64, u64, PathBuf)>) -> Vec<Original> {
    let mut kept: std::collections::HashMap<_, _> = kept
        .into_iter()
        .filter_map(|(id, at, audio)| Some((same_file::Handle::from_path(audio).ok()?, (id, at))))
        .collect();
    let folders = fs::read_dir(history.with_file_name("archive"));
    let folders = folders.into_iter().flatten().flatten();
    folders
        .filter(|folder| folder.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|folder| {
            let dir = folder.path();
            let audio = same_file::Handle::from_path(dir.join("audio.wav")).ok()?;
            let (id, recorded) = kept.remove(&audio)?;
            Some(Original { dir, id, recorded })
        })
        .collect()
}

/// Deletes originals for good, once the person confirmed it, and their account
/// copies with the next sync.
pub fn erase(history: &Path, originals: Vec<Original>) -> io::Result<()> {
    if originals.is_empty() {
        return Ok(());
    }
    let retries = history.with_file_name("archive").join("retries");
    let retries: Vec<_> = fs::read_dir(retries).into_iter().flatten().collect();
    for original in originals {
        fs::remove_dir_all(&original.dir)?;
        if let (Some(base), Some(folder)) = (history.parent(), original.dir.file_name()) {
            super::account::forget_in(base, &folder.to_string_lossy());
        }
        // An older History may have used the same ID, before this recording.
        for retry in retries.iter().flatten() {
            let name = retry.file_name();
            let mut parts = name.to_str().unwrap_or_default().split('-');
            let mut number = || parts.next()?.parse::<u64>().ok();
            if number() == Some(original.id) && number() >= Some(original.recorded) {
                fs::remove_file(retry.path())?;
            }
        }
    }
    Ok(())
}

/// Re-running a stage never rotates out the original, even when the user
/// tries more versions than History displays.
pub fn save_retry(id: u64, text: &str, processing: Option<&crate::history::HistoryProcessing>) {
    if !enabled() {
        return;
    }
    let save = || -> io::Result<()> {
        let dir = root()?.join("retries");
        app_paths::create_private_dir(&dir)?;
        let path = dir.join(format!(
            "{}-{}-{}-{}.json",
            id,
            crate::history::now_ms(),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let data = serde_json::json!({"history_id":id, "text":text, "processing":processing});
        durable::write_private(&path, &serde_json::to_vec(&data)?)
    };
    if let Err(error) = save() {
        warn(&error);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn dir(label: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!(
                "cantrip-archive-{}-{}-{}",
                std::process::id(),
                crate::history::now_ms(),
                label
            ))
            .join("take")
    }

    #[test]
    fn interrupted_take_keeps_playable_audio_without_a_completion_marker() {
        let dir = dir("interrupted");
        let mut tape = Tape::at(dir.clone()).unwrap();
        tape.feed(&vec![0.25; BLOCK * 3]);
        let take = tape.take.clone();
        drop(tape);
        take.writer
            .lock()
            .unwrap()
            .take()
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert!(!dir.join("captured").exists());
        assert_eq!(
            hound::WavReader::open(dir.join("audio.wav"))
                .unwrap()
                .duration(),
            (BLOCK * 3) as u32
        );
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn history_eviction_cannot_erase_archived_audio_or_text() {
        let dir = dir("history");
        let samples = vec![0.5; BLOCK * 50 + 1];
        let mut tape = Tape::at(dir.clone()).unwrap();
        tape.feed(&samples);
        let take = tape.finish(&samples).unwrap();
        let history = dir.parent().unwrap().join("history.wav");
        take.link(&history).unwrap();
        let raw = "original transcript ".repeat(9_000);
        take.save("raw.txt", &raw);
        take.save("processed.txt", "rewritten");
        take.save("final.txt", "transformed");
        fs::remove_file(history).unwrap();
        let audio = dir.join("audio.wav");
        assert_eq!(
            hound::WavReader::open(&audio).unwrap().duration() as usize,
            samples.len()
        );
        assert!(dir.join("captured").exists());
        assert_eq!(fs::read_to_string(dir.join("raw.txt")).unwrap(), raw);
        assert_eq!(
            fs::read_to_string(dir.join("processed.txt")).unwrap(),
            "rewritten"
        );
        assert_eq!(
            fs::read_to_string(dir.join("final.txt")).unwrap(),
            "transformed"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [&dir, &audio, &dir.join("raw.txt")] {
                assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
            }
        }
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn late_release_timestamp_trims_the_checkpoint_to_the_final_clip() {
        let dir = dir("release");
        let samples = vec![0.25; BLOCK * 3];
        let mut tape = Tape::at(dir.clone()).unwrap();
        tape.feed(&samples);
        let take = tape.finish(&samples[..BLOCK + 123]).unwrap();
        let path = dir.parent().unwrap().join("link.wav");
        take.link(&path).unwrap();
        assert_eq!(
            hound::WavReader::open(path).unwrap().duration(),
            (BLOCK + 123) as u32
        );
        fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }
}
