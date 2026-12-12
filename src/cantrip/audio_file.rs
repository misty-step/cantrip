//! A file is a delivery, never input to the speech or editing providers.
//! The receiving app can move or edit it without touching the archive.
use crate::dictation::DictationClip;
use crate::history::{History, HistoryDraft, HistoryKind, Recording, recordings};
use crate::paste::{AudioDelivery, AudioTarget};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

pub(crate) struct AudioJob {
    audio: Recording,
    archive: Option<crate::cantrip::archive::Take>,
    target: Option<AudioTarget>,
    audio_ms: u64,
}

impl AudioJob {
    pub(crate) fn from_clip(mut clip: DictationClip, target: Option<AudioTarget>) -> Self {
        let audio_ms = clip.duration_ms();
        let archive = clip.archive.take();
        // Keep the captured samples until export completes. Even a failed or
        // stalled archive writer should never prevent delivery.
        let audio = Recording::Memory(clip.into_transcription_samples());
        Self {
            audio,
            archive,
            target,
            audio_ms,
        }
    }

    pub(crate) fn deliver(
        self,
        history: Option<&History>,
        paste: impl FnOnce(&Path, Option<&AudioTarget>) -> color_eyre::Result<AudioDelivery>,
    ) -> color_eyre::Result<AudioDelivery> {
        let started = std::time::Instant::now();
        let result = prepare(&self.audio)
            .map_err(|_| color_eyre::eyre::eyre!("Could not save the WAV. Check free disk space."))
            .and_then(|path| {
                paste(
                    &path,
                    self.target.as_ref().filter(|_| !crate::labs::copy_only()),
                )
            });
        // An attachment is searchable by time and playable in History without
        // inventing a transcript, overwriting Paste last, or inflating word counts.
        if let (Some(history), Some(take)) = (history, self.archive) {
            let draft = HistoryDraft {
                kind: HistoryKind::Raw,
                raw_text: String::new(),
                final_text: String::new(),
                application: None,
                processing: None,
                audio_ms: self.audio_ms,
                inference_ms: 0,
                total_ms: started.elapsed().as_millis() as u64,
                recording: Some(Recording::Archived(take)),
                model: None,
            };
            if let Err(error) = history.record(draft) {
                crate::cantrip::archive::warn(&error);
            }
        }
        #[cfg(not(test))]
        if matches!(result, Ok(AudioDelivery::Copied)) {
            crate::rune_ui::live_text::show_notice(
                "Audio file copied. Paste it into an app that accepts WAV files.".into(),
                Duration::from_millis(4000),
            );
        }
        result
    }
}

pub(super) fn remove_old_exports() {
    if let Ok(dir) = crate::app_paths::support_dir() {
        expire(&dir.join("attachments"));
    }
}

fn directory() -> io::Result<PathBuf> {
    let root = crate::app_paths::support_dir()
        .map_err(|_| io::Error::other("Application data directory unavailable"))?
        .join("attachments");
    crate::app_paths::create_private_dir(&root)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!(
        "take-{}-{}-{}",
        crate::history::now_ms(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let dir = root.join(name);
    crate::app_paths::create_new_private_dir(&dir)?;
    Ok(dir)
}

// Clipboard consumers read asynchronously. Collect only our own old exports,
// never an archive or a file the recipient added to the same directory.
fn expire(root: &Path) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("take-")
            || !entry.file_type().is_ok_and(|t| t.is_dir())
        {
            continue;
        }
        let path = entry.path().join("Cantrip.wav");
        if fs::symlink_metadata(&path).is_ok_and(|m| {
            m.is_file()
                && m.modified()
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(86400))
        }) {
            let _ = fs::remove_file(path);
            let _ = fs::remove_dir(entry.path());
        }
    }
}

fn prepare(audio: &Recording) -> io::Result<PathBuf> {
    write_audio(&directory()?, audio)
}

fn write_audio(dir: &Path, audio: &Recording) -> io::Result<PathBuf> {
    let path = dir.join("Cantrip.wav");
    recordings::write(dir, 0, audio)?;
    fs::rename(dir.join("0.wav"), &path)?;
    Ok(path)
}

pub(crate) fn export_saved(original: &Path) -> io::Result<PathBuf> {
    copy_saved(original, &directory()?)
}

fn copy_saved(original: &Path, dir: &Path) -> io::Result<PathBuf> {
    let path = dir.join("Cantrip.wav");
    fs::copy(original, &path)?;
    fs::File::options()
        .write(true)
        .open(&path)?
        .set_modified(std::time::SystemTime::now())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachments_keep_pauses_and_preserve_the_original_when_edited_or_expired() {
        let root = std::env::temp_dir().join(format!(
            "cantrip-wav-{}-{}",
            std::process::id(),
            crate::history::now_ms()
        ));
        let original = root.join("take-original");
        let copy = root.join("take-copy");
        crate::app_paths::create_new_private_dir(&root).unwrap();
        crate::app_paths::create_new_private_dir(&original).unwrap();
        crate::app_paths::create_new_private_dir(&copy).unwrap();
        let mut samples = vec![0.0; 16_007];
        samples[0] = 0.5;
        samples[16_006] = -0.5;
        let job = AudioJob::from_clip(DictationClip::for_test(samples), None);
        assert!(job.archive.is_none());
        let wav = write_audio(&original, &job.audio).unwrap();
        let mut reader = hound::WavReader::open(&wav).unwrap();
        assert_eq!(reader.spec().channels, 1);
        assert_eq!(reader.spec().sample_rate, 16000);
        assert_eq!(reader.duration(), 16_007);
        let pcm = reader
            .samples::<i16>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!((pcm[0], pcm[8000], pcm[16006]), (16384, 0, -16384));
        drop(reader);
        let file = copy_saved(&wav, &copy).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o077, 0);
        }
        fs::write(&file, b"recipient changed the file").unwrap();
        assert_eq!(hound::WavReader::open(&wav).unwrap().duration(), 16_007);
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - Duration::from_secs(86401))
            .unwrap();
        expire(&root);
        assert!(!file.exists());
        assert!(wav.exists());
        fs::remove_dir_all(&root).unwrap();
    }
}
