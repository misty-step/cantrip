//! History clipboard actions. A recording is copied as a file on a worker,
//! since another app can hold it for a while, and its answer lands back
//! through the window's waker.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use super::super::Ui;
use super::{HistoryEntry, HistoryPane, Paint, cantrip, ld};
use crate::desktop::i18n::tr;
use rune::{El, Tx};

/// One entry's kept recording going to the clipboard, on a worker: the copy
/// can wait on another app's clipboard, so the window never does.
pub(crate) struct AudioCopy {
    pub(super) id: u64,
    pub(super) worker: Option<Receiver<Result<(), String>>>,
    /// The worker's answer: `Ok` once the file is on the clipboard.
    pub(super) result: Option<Result<(), String>>,
}

impl AudioCopy {
    /// A finished copy, as if its worker had answered.
    pub(super) fn finished(id: u64, result: Result<(), String>) -> Self {
        Self {
            id,
            worker: None,
            result: Some(result),
        }
    }

    /// A copy still running, with its worker `receiver`, for tests.
    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn pending(id: u64, worker: Receiver<Result<(), String>>) -> Self {
        Self {
            id,
            worker: Some(worker),
            result: None,
        }
    }
}

impl HistoryPane {
    /// Whether Copy audio is still running for its entry: a text Copy waits
    /// for it, since that worker still lands the WAV on the clipboard.
    pub(super) fn audio_copy_pending(&self) -> bool {
        self.audio
            .as_ref()
            .is_some_and(|audio| audio.worker.is_some())
    }

    /// Takes Copy audio's answer once its worker sends it.
    pub(super) fn poll_audio(&mut self) -> bool {
        let Some(audio) = &mut self.audio else {
            return false;
        };
        let result = match audio.worker.as_ref().map(Receiver::try_recv) {
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Disconnected)) => Err(tr("The clipboard copy stopped.").into()),
            Some(Err(TryRecvError::Empty)) | None => return false,
        };
        audio.worker = None;
        if let Err(error) = &result {
            tracing::warn!(%error, id = audio.id, "could not copy a dictation recording");
        }
        audio.result = Some(result);
        true
    }
}

/// Archive users can copy a saved WAV without enabling the legacy Labs.
/// Keep the explicit Labs path available when the archive is disabled.
pub(super) fn can_copy(ui: &Ui) -> bool {
    (ui.cantrip_shell() && ui.cantrip_config().recording.keep_audio)
        || crate::labs::copy_dictation_audio_enabled(&ui.settings)
}

/// Entry `id`'s kept WAV goes on the clipboard
/// as a file, on a worker, since another app can hold the clipboard for a
/// while. A missing file or a refused clipboard says so under the row, as a
/// failed Play does; nothing is copied without a recording.
pub(super) fn copy_audio(ui: &mut Ui, id: u64) {
    if !can_copy(ui) {
        return;
    }
    if ui.history.audio_copy_pending() {
        return;
    }
    // One "Copied" at a time: this replaces the text Copy's check.
    ui.history.copied = None;
    let Some(path) = ui
        .history
        .store
        .as_ref()
        .and_then(|store| store.saved_recording(id))
    else {
        ui.history.audio = Some(AudioCopy::finished(
            id,
            Err(tr("The recording is gone.").into()),
        ));
        return;
    };
    let (sender, receiver) = channel();
    let waker = ui.modes.waker.clone();
    let started = std::thread::Builder::new()
        .name("cantrip-copy-audio".into())
        .spawn(move || {
            // History may hard-link the archive. Editing an attachment in
            // another app must never alter the user's original recording.
            let copied = crate::cantrip::audio_file::export_saved(&path)
                .map_err(|error| error.to_string())
                .and_then(|file| {
                    crate::history::recordings::copy_to_clipboard(&file)
                        .map_err(|error| format!("{error:#}"))
                });
            let _ = sender.send(copied);
            if let Some(waker) = &waker {
                waker();
            }
        });
    ui.history.audio = Some(AudioCopy {
        id,
        worker: started.is_ok().then_some(receiver),
        result: started.err().map(|error| Err(error.to_string())),
    });
}

pub(super) fn row_copy_actions(ui: &Ui, p: Paint, entry: &HistoryEntry) -> Vec<El> {
    let id = entry.id;
    if cantrip::audio_only(entry) && can_copy(ui) {
        return vec![ld::row_action(
            p,
            "row-copy-audio",
            ld::COPY_ICON,
            tr("Copy audio"),
            move |ui: &mut Ui, _| copy_audio(ui, id),
        )];
    }
    if entry.final_text.trim().is_empty() {
        return Vec::new();
    }
    vec![copy_action(ui, p, id, true)]
}

/// Copy as an icon: a row's hover action, or the card's.
pub(super) fn copy_action(ui: &Ui, p: Paint, id: u64, in_row: bool) -> El {
    let glyph = if ui.history.copied == Some(id) {
        p.k.glyph.check_small
    } else {
        ld::COPY_ICON
    };
    let press = move |ui: &mut Ui, tx: &mut Tx| {
        // A pending Copy audio still lands on the clipboard when it
        // finishes, so it wins over a text Copy until then.
        if ui.history.audio_copy_pending() {
            return;
        }
        if let Some(entry) = ui.history.entry(id)
            && !entry.final_text.trim().is_empty()
        {
            tx.copy(entry.final_text.clone());
            ui.history.copied = Some(id);
            // One "Copied" at a time: this replaces Copy audio's check.
            ui.history.audio = None;
            ui.history.error = None;
        }
    };
    if in_row {
        ld::row_action(p, "row-copy", glyph, tr("Copy"), press)
    } else {
        ld::ghost_icon(p, "history-copy", glyph, tr("Copy"), press)
    }
}
