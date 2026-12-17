//! Local backup weights are prepared off the UI thread. Inference stays on
//! the engine that owns the selected model, never an HTTP request worker.
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::{Duration, Instant};

use color_eyre::eyre::{Result, bail, eyre};

use crate::transcription::{
    engine::{self, HeldModel, TranscriptionEngine},
    models::{self, TranscriptionModelId as Id, TranscriptionSelection as Selection},
};

/// The cloud accepts locale tags. GGUF definitions expect a language code.
/// An unknown tag must never silently force an English-only model.
pub(super) fn language(tag: &str) -> &'static str {
    let value = tag.trim().split(['-', '_']).next().unwrap_or_default();
    models::known_language(&value.to_ascii_lowercase()).unwrap_or(models::AUTO_LANGUAGE)
}

fn preferred(language: &str) -> Id {
    if models::definition(Id::ParakeetV3).supports_language(language) {
        Id::ParakeetV3
    } else {
        Id::WhisperLargeV3Turbo
    }
}

fn candidates(language: &str) -> impl Iterator<Item = models::ModelRef> + '_ {
    let favorite = preferred(language);
    std::iter::once(models::definition(favorite))
        .chain(
            models::all_models()
                .into_iter()
                .filter(move |m| m.id != favorite),
        )
        .filter(move |m| m.runtime.is_gguf() && m.available() && m.supports_language(language))
}

fn installed(tag: &str) -> Option<(Selection, String)> {
    let language = language(tag);
    let model = candidates(language).find(|m| models::is_ready(m, language))?;
    Some((
        Selection {
            model: model.id,
            language: language.to_owned(),
        },
        model.name.to_string(),
    ))
}

/// Must be called from a background thread. Use the same pinned artifacts,
/// digest receipts, resumable partials and cross-process lock as the picker.
/// Applying the backup never sets the user's primary speech model.
pub(crate) fn prepare_local_backup(tag: &str) -> bool {
    let language = language(tag);
    let canceled = AtomicBool::new(false);
    if candidates(language).any(|m| {
        models::is_ready(&m, language)
            || (models::is_installed(&m, language)
                && models::verify_installed(&m, &canceled).is_ok())
    }) {
        return true;
    }
    if cfg!(test) || crate::cantrip::offline::forced() {
        return false;
    }
    let model = models::definition(preferred(language));
    tracing::info!(model = model.id.as_str(), "preparing local speech backup");
    let ok = models::download_with_progress(&model, &canceled, &AtomicU64::new(0)).is_ok()
        && models::is_ready(&model, language);
    if !ok {
        tracing::warn!(
            model = model.id.as_str(),
            "local speech backup unavailable; retained download progress"
        );
    }
    ok
}

/// A missing model at first use (or one removed after startup) gets the
/// same automatic setup. A slow download can keep going after a foreground
/// job returns so it cannot wedge the only dictation thread.
fn ensure(language: &'static str) -> Result<()> {
    if cfg!(test) {
        bail!("No verified speech model in this test profile");
    }
    if installed(language).is_some() {
        return Ok(());
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("cantrip-local-speech".into())
        .spawn(move || {
            let _ = sender.send(prepare_local_backup(language));
        })?;
    match receiver.recv_timeout(Duration::from_secs(90)) {
        Ok(true) => Ok(()),
        Ok(false) => bail!(
            "Local speech model unavailable. Reconnect to finish setup, then retry transcription."
        ),
        Err(_) => {
            bail!("Local speech model is still preparing. Retry transcription when setup finishes.")
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LocalTask {
    RecoverWords,
    ConfirmSilence,
}

#[derive(Default)]
pub(crate) struct LocalBackup {
    active: Option<(Selection, Box<HeldModel>)>,
}

/// Only an already prepared fast recognizer is eligible. A slow fallback,
/// a different warm model or a pending download must not hold up a check.
pub(super) fn can_check_names(tag: &str, backup: &LocalBackup) -> bool {
    let language = language(tag);
    let model = models::definition(Id::ParakeetV3);
    model.available()
        && model.supports_language(language)
        && backup
            .active
            .as_ref()
            .is_none_or(|(s, _)| s.model == model.id && s.language == language)
        && models::is_ready(&model, language)
}

impl LocalBackup {
    pub(super) fn check_names(&mut self, tag: &str, audio: &[f32]) -> Result<(String, String)> {
        let selection = Selection {
            model: Id::ParakeetV3,
            language: language(tag).to_owned(),
        };
        self.decode(&selection, audio)
            .map(|text| (text, String::new()))
    }

    /// Keep a single warm model beside the lightweight cloud selection.
    /// Drop the old weights before switching to a different model.
    fn decode(&mut self, selection: &Selection, samples: &[f32]) -> Result<String> {
        if self
            .active
            .as_ref()
            .is_none_or(|(active, _)| active != selection)
        {
            self.active = None;
            #[cfg(target_os = "macos")]
            let model = HeldModel::load_selection(selection)?;
            #[cfg(not(target_os = "macos"))]
            let model = HeldModel::load(selection)?;
            self.active = Some((selection.clone(), Box::new(model)));
        }
        let (_, model) = self.active.as_mut().expect("loaded local model");
        engine::transcribe_clip(model, samples.to_vec())
    }

    pub(super) fn recognize(&mut self, tag: &str, samples: &[f32]) -> Result<(String, String)> {
        self.run(tag, samples, LocalTask::RecoverWords)
    }

    fn run(&mut self, tag: &str, samples: &[f32], task: LocalTask) -> Result<(String, String)> {
        let language = language(tag);
        ensure(language)?;
        for model in candidates(language).filter(|m| models::is_ready(m, language)) {
            let selection = Selection {
                model: model.id,
                language: language.to_owned(),
            };
            // Only a successful inference can confirm silence. Keep that
            // model warm even on an empty result, and propagate decode errors.
            if task == LocalTask::ConfirmSilence {
                return self
                    .decode(&selection, samples)
                    .map(|text| (text, model.name.to_string()));
            }
            match self.decode(&selection, samples) {
                Ok(text) if !text.trim().is_empty() => return Ok((text, model.name.to_string())),
                _ => {
                    self.active = None;
                    tracing::warn!(
                        model = model.id.as_str(),
                        "local speech model failed or produced no words"
                    );
                }
            }
        }
        bail!(
            "Local recognition produced no usable transcript. Retry with a different speech model."
        )
    }

    /// On Mac, meeting HTTP runs outside the dictation engine. Queue only
    /// local inference there, sharing the same weights as History. Other
    /// platforms already run this call on the engine and must never reenter.
    pub(super) fn meeting(
        &mut self,
        tag: &str,
        samples: &[f32],
        task: LocalTask,
    ) -> Result<(String, String)> {
        #[cfg(target_os = "macos")]
        return self.background(tag, samples, task);
        #[cfg(not(target_os = "macos"))]
        self.run(tag, samples, task)
    }

    /// History can share the running app's local weights, including those
    /// behind a cloud selection. Standalone CLI calls own one file session.
    pub(super) fn replay(&mut self, tag: &str, samples: &[f32]) -> Result<(String, String)> {
        self.background(tag, samples, LocalTask::RecoverWords)
    }

    fn background(
        &mut self,
        tag: &str,
        samples: &[f32],
        task: LocalTask,
    ) -> Result<(String, String)> {
        let Some(shared) = TranscriptionEngine::shared() else {
            return self.run(tag, samples, task);
        };
        // The app may have started sharing an engine between file sections.
        // Once shared, only its owner may load or run a model.
        self.active = None;
        let language = language(tag);
        if shared.held_selection().is_none() {
            ensure(language)?;
        }
        let mut parts = Vec::new();
        let mut models = Vec::new();
        let mut remaining = samples;
        while !remaining.is_empty() {
            let size = crate::transcription::service::SHARED_MAX_SAMPLES;
            let cut = if remaining.len() <= size {
                remaining.len()
            } else {
                // Do not leave an unrecognizably small final fragment.
                let end = size.min(remaining.len() - size / 4);
                crate::transcription::gguf_session::quiet_cut(remaining, end)
            };
            let (piece, tail) = remaining.split_at(cut);
            // Do not acquire or hold the model while foreground dictation
            // has priority. A preempted request can reuse the same piece.
            let waiting = Instant::now();
            let result = loop {
                if crate::desktop::process_exit::quitting() {
                    bail!("Cantrip is closing. Retry transcription after restart.");
                }
                if waiting.elapsed() >= Duration::from_secs(20) {
                    bail!("Dictation is using the speech model. Retry after it finishes.");
                }
                if engine::dictation_busy() {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                let clip = piece.to_vec();
                let reply = shared.background_pending(move |model| {
                    if let Some(selected) = model.gguf_selection().cloned() {
                        let definition = models::definition(selected.model);
                        if !definition.supports_language(language) {
                            bail!("The active offline model cannot recognize this language. Choose a compatible speech model and retry.");
                        }
                        let held = engine::held(model, &selected).ok_or_else(|| eyre!("Speech model changed. Retry transcription."))?;
                        let text = if selected.language == language {
                            engine::transcribe_clip(held, clip)?
                        } else {
                            held.transcribe_segments_in(clip, language)?.text
                        };
                        return Ok((text, definition.name.to_string()));
                    }
                    #[cfg(target_os = "macos")]
                    let cloud = match model.active() {
                        Some(crate::transcription::Transcriber::Cloud(cloud)) => Some(cloud),
                        _ => None,
                    };
                    #[cfg(not(target_os = "macos"))]
                    let cloud = model.cloud_backup();
                    let cloud = cloud.ok_or_else(|| eyre!("Speech model unavailable. Choose a compatible speech model and retry."))?;
                    cloud.local.borrow_mut().run(language, &clip, task)
                })?;
                // Bound a stalled command too. Once a job started it might
                // still own the model, so never resubmit after a timeout.
                match reply.recv_timeout(Duration::from_secs(120)) {
                    Ok(Some(result)) => break result,
                    Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                    Err(_) => {
                        bail!("Local speech recognition stopped responding. Retry transcription.")
                    }
                }
            };
            let (text, model) = result?;
            if !text.trim().is_empty() {
                parts.push(text);
            } else if task == LocalTask::RecoverWords {
                bail!("A local speech section returned no words. Retry transcription.");
            }
            if !models.contains(&model) {
                models.push(model);
            }
            remaining = tail;
        }
        Ok((parts.join(" "), models.join(" + ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selects_a_compatible_model_without_coercing_the_recording_to_english() {
        assert_eq!(language("en-US"), "en");
        assert_eq!(language("zh_Hant_TW"), "zh");
        assert_eq!(language("UNKNOWN"), models::AUTO_LANGUAGE);
        assert_eq!(preferred(language("en")), Id::ParakeetV3);
        assert_eq!(preferred(language("ja-JP")), Id::WhisperLargeV3Turbo);
        for tag in ["fr", "ja", "auto"] {
            assert!(candidates(tag).all(|m| m.supports_language(tag) && m.runtime.is_gguf()));
            assert!(!candidates(tag).any(|m| m.id == Id::ParakeetUnifiedEnglish));
        }
    }
}
