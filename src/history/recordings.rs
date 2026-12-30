//! History links to private Cantrip WAVs, or encodes in-memory audio kept by
//! the older Keep recordings setting. Its age and size limits affect the
//! History links only. The independent archive owns the original takes.

use std::fs;
use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::Duration;

use hound::{SampleFormat, WavSpec, WavWriter};

use super::HistoryEntry;
use crate::transcription::models::TranscriptionSelection;
use crate::transcription::service::{
    AudioClip, AudioError, TranscriptionService, TranscriptionServiceError,
};

/// Every recording together stays under this; about 4.5 hours of audio.
pub const MAX_RECORDING_BYTES: u64 = 512 * 1024 * 1024;
const SAMPLE_RATE: u32 = 16_000;
const DIRECTORY: &str = "history-audio";
/// How long one Transcribe again may run, model load included.
const RETRANSCRIBE_DEADLINE: Duration = Duration::from_secs(10 * 60);

/// One dictation's 16 kHz mono audio, kept for History.
#[derive(Clone, Debug)]
pub enum Recording {
    Memory(Vec<f32>),
    Archived(crate::cantrip::archive::Take),
}

impl Recording {
    pub(super) fn memory_bytes(&self) -> usize {
        match self {
            Self::Memory(audio) => audio.capacity() * std::mem::size_of::<f32>(),
            Self::Archived(_) => std::mem::size_of::<Self>(),
        }
    }

    pub(super) fn wav_bytes(&self) -> u64 {
        let len = match self {
            Self::Memory(audio) => audio.len(),
            Self::Archived(take) => take.samples,
        };
        44 + len as u64 * 2
    }

    pub fn dir(recording: &Option<Self>) -> Option<&Path> {
        match recording {
            Some(Self::Archived(take)) => Some(&take.dir),
            _ => None,
        }
    }

    pub fn save_text(recording: &Option<Self>, name: &str, text: &str) {
        if let Some(Self::Archived(take)) = recording {
            take.save(name, text);
        }
    }

    /// A copy of `samples` while Labs › Keep recordings is on; nothing
    /// otherwise, so dictation audio is never kept by default. macOS submits
    /// its clip through [`Self::keep_owned`], which takes a copy it already
    /// needed.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn keep(samples: &[f32]) -> Option<Self> {
        (crate::labs::keep_recordings() && !samples.is_empty())
            .then(|| Self::Memory(samples.to_vec()))
    }

    /// [`Self::keep`] for a clip the caller already copied, taking ownership
    /// instead of copying it again.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn keep_owned(samples: Vec<f32>) -> Option<Self> {
        (crate::labs::keep_recordings() && !samples.is_empty()).then_some(Self::Memory(samples))
    }

    #[cfg(test)]
    pub fn from_samples(samples: Vec<f32>) -> Self {
        Self::Memory(samples)
    }
}

/// The recordings folder beside the history file at `history`.
pub fn directory(history: &Path) -> PathBuf {
    history.with_file_name(DIRECTORY)
}

/// The newest kept recording a person may copy from the menu bar or tray,
/// if Labs › Copy dictation audio (and Keep recordings) is on and the file
/// is still there.
pub fn newest_copyable(history: &super::History) -> Option<PathBuf> {
    crate::labs::copy_dictation_audio()
        .then(|| history.newest_recording(super::now_ms()))
        .flatten()
}

/// Copies the newest kept recording to the clipboard as a file, using the
/// one wording for "nothing to copy" across macOS, Linux, and Windows.
pub fn copy_newest(history: Option<&super::History>) -> anyhow::Result<()> {
    let path = history
        .and_then(newest_copyable)
        .ok_or_else(|| anyhow::anyhow!("no dictation with kept audio is in History"))?;
    copy_to_clipboard(&path)
}

/// Puts `path` on the clipboard as a file, so a paste into an app that takes
/// files (a chat, an agent, Finder or Explorer) attaches it (Labs › Copy
/// dictation audio). This only copies a WAV Keep recordings already wrote; it
/// never stores audio itself.
pub fn copy_to_clipboard(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    scrawl_capture::handoff::copy_file_to_clipboard(path)?;
    #[cfg(target_os = "windows")]
    scrawl_capture::win::clipboard::set_file(path)?;
    #[cfg(target_os = "linux")]
    crate::linux::paste::with_paster(|paster| paster.copy_file_uri(path))
        .map_err(|error| anyhow::anyhow!("{error:#}"))?;
    Ok(())
}

pub(super) fn path(directory: &Path, id: u64) -> PathBuf {
    directory.join(format!("{id}.wav"))
}

/// Entry `entry`'s recording in `directory` ([`directory`]), when it kept one
/// and the file is still there. Labs › Keep recordings is the caller's gate.
pub fn saved(directory: &Path, entry: &HistoryEntry) -> Option<PathBuf> {
    if !entry.has_recording() {
        return None;
    }
    let path = path(directory, entry.id);
    path.is_file().then_some(path)
}

/// Writes entry `id`'s audio atomically and owner-only; returns its size.
pub(crate) fn write(directory: &Path, id: u64, recording: &Recording) -> io::Result<u64> {
    fs::create_dir_all(directory)?;
    restrict_directory(directory)?;
    let target = path(directory, id);
    let audio = match recording {
        Recording::Memory(audio) => audio,
        Recording::Archived(take) => {
            take.link(&target)?;
            return Ok(recording.wav_bytes());
        }
    };
    let temporary = target.with_extension("wav.tmp");
    let written = (|| {
        let file = fs::File::create(&temporary)?;
        super::restrict_to_owner(&file)?;
        let spec = WavSpec {
            channels: 1,
            sample_rate: SAMPLE_RATE,
            bits_per_sample: 16,
            sample_format: SampleFormat::Int,
        };
        let mut writer = WavWriter::new(BufWriter::new(&file), spec).map_err(io::Error::other)?;
        for sample in audio {
            let sample = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
            writer.write_sample(sample).map_err(io::Error::other)?;
        }
        writer.finalize().map_err(io::Error::other)?;
        file.sync_all()?;
        drop(file);
        crate::durable::rename_atomic(&temporary, &target)?;
        Ok(fs::metadata(&target)?.len())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

/// Deletes every recording below `below` (IDs this store has handed out or
/// read) that `keep` rejects. Higher IDs belong to another process's record
/// still on its way to the file, so they are left alone.
pub(super) fn sweep(directory: &Path, below: u64, keep: impl Fn(u64) -> bool) {
    let Ok(files) = fs::read_dir(directory) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(id) = name
            .strip_suffix(".wav")
            .or_else(|| name.strip_suffix(".wav.tmp"))
            .and_then(|id| id.parse::<u64>().ok())
        else {
            continue;
        };
        if id < below
            && (name.ends_with(".tmp") || !keep(id))
            && let Err(error) = fs::remove_file(file.path())
        {
            tracing::warn!(%error, id, "could not delete a dictation recording");
        }
    }
}

/// Transcribes the recording at `path` again with `selection`, on a
/// transcription service of its own: it runs on the dictation engine's model
/// when that is the one asked for, yielding to dictation, or loads its own
/// copy for this run. Blocks; call it off the UI thread.
pub fn retranscribe(path: &Path, selection: TranscriptionSelection) -> Result<String, String> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let _activity = crate::updater::idle::enter().map_err(|error| error.to_string())?;
    use crate::cantrip::config::{Config, TranscriptionProvider};
    use crate::transcription::models::TranscriptionModelId;
    let provider = match selection.model {
        TranscriptionModelId::GeminiTranscribe1 => Some(TranscriptionProvider::Gemini),
        TranscriptionModelId::OpenRouterAudio => Some(TranscriptionProvider::Openrouter),
        _ => None,
    };
    if provider.is_some() {
        let config = Config::load().map_err(|_| "Check Cantrip config.toml.".to_string())?;
        return crate::cantrip::transcribe::transcribe_file(
            path,
            Some(&selection.language),
            &config,
            provider,
        )
        .map(|text| crate::dictation::vocabulary::spell(&text))
        .map_err(|err| format!("{err:#}"));
    }
    let file = fs::File::open(path).map_err(|_| "The recording is gone.".to_string())?;
    let clip = AudioClip::decode_saved_wav(BufReader::new(file)).map_err(|error| match error {
        AudioError::Invalid | AudioError::Unsupported => "The recording could not be read.",
        AudioError::ResourceExhausted => "The recording is too long.",
    })?;
    let (mut service, handle) =
        TranscriptionService::start().map_err(|error| format!("{error:#}"))?;
    let admission = handle
        .admit_audio()
        .ok_or_else(|| "Another transcription is running.".to_string())?;
    let result = handle
        .transcribe(
            selection,
            clip,
            admission,
            crate::transcription::transcript::TimestampLevel::None,
        )
        .map_err(describe)
        .and_then(|job| match job.wait_timeout(RETRANSCRIBE_DEADLINE) {
            Ok(Some(result)) => result.map_err(describe),
            Ok(None) => Err("Transcribing took too long.".into()),
            Err(error) => Err(describe(error)),
        });
    // The worker runs until every sender is gone; the handle holds one, so
    // keeping it would make the shutdown wait forever after the result.
    drop(handle);
    service.shutdown();
    result.map(|transcript| crate::dictation::vocabulary::spell(transcript.text.trim()))
}

fn describe(error: TranscriptionServiceError) -> String {
    match error {
        TranscriptionServiceError::QueueFull => "Another transcription is running.".into(),
        TranscriptionServiceError::Unavailable => "Transcription stopped.".into(),
        TranscriptionServiceError::Cancelled => "Transcription was cancelled.".into(),
        TranscriptionServiceError::Timestamps => "The model cannot give these timings.".into(),
        TranscriptionServiceError::Model(error) | TranscriptionServiceError::Inference(error) => {
            error
        }
    }
}

#[cfg(unix)]
fn restrict_directory(directory: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn restrict_directory(_directory: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcription::models::{CustomModelId, TranscriptionModelId};

    #[test]
    fn newest_copyable_requires_keep_recordings_and_copy_dictation_audio() {
        let directory = std::env::temp_dir().join(format!(
            "hex-copy-newest-{}-{}",
            std::process::id(),
            crate::history::now_ms()
        ));
        let path = directory.join("history.json");
        let store = crate::history::HistoryStore::open(
            path,
            crate::history::HistoryRetention::Week,
            crate::history::now_ms(),
        );
        let history = crate::history::History::new(store);
        let mut labs = crate::app_settings::LabsSettings {
            keep_recordings: true,
            copy_dictation_audio: false,
            ..Default::default()
        };
        crate::labs::apply(&labs);
        history
            .record(crate::history::HistoryDraft {
                kind: crate::history::HistoryKind::Dictation,
                raw_text: "hello".into(),
                final_text: "hello".into(),
                application: None,
                processing: None,
                audio_ms: 1_000,
                inference_ms: 50,
                total_ms: 1_050,
                recording: Some(Recording::from_samples(vec![0.1; 160])),
                model: None,
            })
            .unwrap();
        assert!(
            newest_copyable(&history).is_none(),
            "Keep recordings alone must not enable copying"
        );

        labs.keep_recordings = false;
        labs.copy_dictation_audio = true;
        crate::labs::apply(&labs);
        assert!(
            newest_copyable(&history).is_none(),
            "Copy dictation audio without Keep recordings must not enable copying"
        );
        assert!(
            copy_newest(Some(&history))
                .unwrap_err()
                .to_string()
                .contains("no dictation with kept audio is in History")
        );

        history.flush();
        labs.keep_recordings = true;
        labs.copy_dictation_audio = true;
        crate::labs::apply(&labs);
        assert!(
            newest_copyable(&history).is_some(),
            "both switches on with a kept WAV returns the path"
        );

        crate::labs::apply(&crate::app_settings::LabsSettings::default());
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn transcribe_again_returns_once_the_run_ends() {
        let directory = std::env::temp_dir().join(format!(
            "hex-retranscribe-{}-{}",
            std::process::id(),
            crate::history::now_ms()
        ));
        write(
            &directory,
            1,
            &Recording::from_samples(vec![0.0; SAMPLE_RATE as usize]),
        )
        .unwrap();
        let recording = path(&directory, 1);
        // A model that is not on this computer fails at once, without loading
        // anything; the answer must still come back (#1089).
        let selection = TranscriptionSelection {
            model: TranscriptionModelId::Custom(
                CustomModelId::parse("custom-0000000000000000").unwrap(),
            ),
            language: "en".into(),
        };
        let (sender, answer) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(retranscribe(&recording, selection));
        });
        let answered = answer.recv_timeout(Duration::from_secs(60));
        let _ = fs::remove_dir_all(&directory);
        assert!(
            answered.expect("Transcribe again never answered").is_err(),
            "a missing model cannot transcribe"
        );
    }
}
