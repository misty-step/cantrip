//! Desktop setup has one worker, shared across settings changes and captures.
//! A capture can signal it without waiting for disk, network or inference.
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use super::config::{Config, PostProcMode, PostProcProvider};
use crate::app_settings::AppSettings;
use crate::transcription::models::{self, TranscriptionModelId, TranscriptionSelection};

const ON_DEMAND: u8 = 0;
const PREPARING: u8 = 1;
const READY: u8 = 2;
const INCOMPLETE: u8 = 3;

static STATUS: AtomicU8 = AtomicU8::new(ON_DEMAND);
static WORKER: OnceLock<mpsc::SyncSender<()>> = OnceLock::new();
type BackupRequest = (TranscriptionSelection, Option<PostProcMode>);
static DESIRED: Mutex<Option<BackupRequest>> = Mutex::new(None);

pub(crate) fn forced() -> bool {
    std::env::var_os("CANTRIP_OFFLINE").is_some_and(|v| v == "1")
}

/// File and stdin commands have no desktop worker. Only provision an editor
/// if recovery actually needs it. Never make a live capture wait on a pull.
pub(super) fn prepare_inline() -> bool {
    !cfg!(test) && WORKER.get().is_none() && !forced()
}

pub(crate) fn status() -> &'static str {
    match STATUS.load(Ordering::Acquire) {
        PREPARING => "Preparing offline backup…",
        READY => "Offline backup ready",
        INCOMPLETE => "Offline backup incomplete",
        _ => "Offline backup on demand",
    }
}

pub(crate) fn start(settings: &AppSettings) {
    if cfg!(test) || !crate::app_paths::is_cantrip_build() {
        return;
    }
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel(1);
        if std::thread::Builder::new()
            .name("cantrip-offline".into())
            .spawn(move || run(rx))
            .is_err()
        {
            STATUS.store(INCOMPLETE, Ordering::Release);
        }
        tx
    });
    settings_changed(settings);
}

pub(crate) fn settings_changed(settings: &AppSettings) {
    if WORKER.get().is_none() {
        return;
    }
    let edit = if settings.elevate_dictation_hotkey.is_some() {
        Some(PostProcMode::Elevate)
    } else {
        settings
            .clean_dictation_hotkey
            .as_ref()
            .map(|_| PostProcMode::Clean)
    };
    *DESIRED.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((settings.transcription.clone(), edit));
    refresh();
}

pub(crate) fn refresh() {
    if let Some(tx) = WORKER.get() {
        let _ = tx.try_send(());
    }
}

fn active(config: &Config) -> bool {
    let edit = &config.post_processing;
    edit.enabled && edit.provider != PostProcProvider::None && edit.mode != PostProcMode::Raw
}

fn run(rx: mpsc::Receiver<()>) {
    let mut previous = None;
    let mut retry = Instant::now();
    loop {
        let wait = if STATUS.load(Ordering::Acquire) == INCOMPLETE {
            Duration::from_secs(120)
        } else {
            Duration::from_secs(900)
        };
        if matches!(
            rx.recv_timeout(wait),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ) || crate::desktop::process_exit::quitting()
        {
            return;
        }
        super::audio_file::remove_old_exports();
        let Some((selection, shortcut)) = DESIRED.lock().unwrap_or_else(|e| e.into_inner()).clone()
        else {
            continue;
        };
        let config = Config::load_for_runtime_hook();
        let edit = config
            .as_ref()
            .filter(|cfg| active(cfg))
            .map(|cfg| cfg.post_processing.mode);
        // Elevate needs a generative editor. Preparing it covers Clean too.
        let edit = match (shortcut, edit) {
            (Some(PostProcMode::Elevate), _) => shortcut,
            _ => edit.or(shortcut),
        };
        let desired = (selection, edit);
        if previous.as_ref() == Some(&desired) && Instant::now() < retry {
            continue;
        }
        STATUS.store(PREPARING, Ordering::Release);
        let speech = prepare_speech(&desired.0);
        let editing = edit.is_none_or(|mode| prepare_editing(&desired.0.language, mode));
        let ready = speech && editing;
        STATUS.store(if ready { READY } else { INCOMPLETE }, Ordering::Release);
        previous = Some(desired);
        retry = Instant::now() + Duration::from_secs(if ready { 600 } else { 60 });
    }
}

fn prepare_speech(selection: &TranscriptionSelection) -> bool {
    use TranscriptionModelId::*;
    if matches!(
        selection.model,
        GeminiTranscribe1 | OpenRouterAudio | AppleSpeech
    ) {
        return super::transcribe::prepare_local_backup(&selection.language);
    }
    let Ok(model) = models::validate(selection) else {
        return false;
    };
    let cancel = AtomicBool::new(false);
    if models::verify_installed(&model, &cancel).is_ok() {
        return true;
    }
    !forced()
        && !selection.model.is_custom()
        && models::download_with_progress(&model, &cancel, &AtomicU64::new(0)).is_ok()
}

fn prepare_editing(language: &str, mode: PostProcMode) -> bool {
    let native = crate::dictation::cleanup::applies_to(language)
        && crate::dictation::cleanup::prepare_backup();
    let generative = super::postproc::local::prepare();
    generative || (native && mode == PostProcMode::Clean)
}

pub(super) fn prepare_cli(language: &str, config: &Config) -> color_eyre::Result<()> {
    let speech = super::transcribe::prepare_local_backup(language);
    println!(
        "Local speech: {}",
        if speech { "ready" } else { "unavailable" }
    );
    let edit = !active(config) || prepare_editing(language, config.post_processing.mode);
    println!(
        "Local editing: {}",
        if !active(config) {
            "disabled"
        } else if edit {
            "ready"
        } else {
            "unavailable"
        }
    );
    if !speech || !edit {
        color_eyre::eyre::bail!(
            "Offline preparation incomplete. Check disk space and connectivity."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_active_cleanup_requires_an_editor() {
        let mut cfg = Config::default();
        assert!(active(&cfg));
        cfg.post_processing.mode = PostProcMode::Raw;
        assert!(!active(&cfg));
        cfg.post_processing.mode = PostProcMode::Elevate;
        assert!(active(&cfg));
        cfg.post_processing.provider = PostProcProvider::None;
        assert!(!active(&cfg));
        cfg.post_processing.provider = PostProcProvider::Openrouter;
        cfg.post_processing.enabled = false;
        assert!(!active(&cfg));
    }
}
