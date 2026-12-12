//! Offer a WAV as a native file URL, without publishing a text fallback.

use super::{
    CLIPBOARD_MANAGER_MARKERS, Paster, capture_clipboard, ensure_keystroke_access, recent,
    restore_clipboard, schedule_restore, write_items,
};
use crate::paste::{AudioDelivery, audio::check_audio};
use color_eyre::eyre::{Result, ensure, eyre};
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboardItem, NSPasteboardTypeFileURL};
use objc2_foundation::{NSData, NSString, NSURL};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Clones identify the same press. The underlying AX objects can be moved
/// between workers, but may only be queried by one worker at a time.
#[derive(Clone)]
pub(crate) struct AudioTarget(Arc<Mutex<recent::Target>>);

impl AudioTarget {
    pub(crate) fn capture() -> Option<Self> {
        recent::Target::capture().map(|target| Self(Arc::new(Mutex::new(target))))
    }

    fn unchanged(&self) -> bool {
        self.0.lock().is_ok_and(|target| target.unchanged())
    }
}

impl std::fmt::Debug for AudioTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AudioTarget")
    }
}
impl PartialEq for AudioTarget {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for AudioTarget {}

fn file_item(path: &Path, transient: bool) -> Result<Retained<NSPasteboardItem>> {
    let url = NSURL::from_file_path(path)
        .and_then(|url| url.absoluteString())
        .ok_or_else(|| eyre!("Could not prepare the recording's file URL"))?;
    let item = NSPasteboardItem::new();
    ensure!(
        item.setString_forType(&url, unsafe { NSPasteboardTypeFileURL })
            && (!transient
                || CLIPBOARD_MANAGER_MARKERS.iter().all(|marker| {
                    item.setData_forType(&NSData::new(), &NSString::from_str(marker))
                })),
        "Could not prepare the recording for the clipboard"
    );
    Ok(item)
}

impl Paster {
    pub(crate) fn paste_audio(
        &mut self,
        path: &Path,
        target: Option<&AudioTarget>,
    ) -> Result<AudioDelivery> {
        let can_post = target.is_some() && ensure_keystroke_access().is_ok();
        let (delivery, generation) = self.offer_audio(
            path,
            || can_post && target.is_some_and(AudioTarget::unchanged),
            crate::labs::keep_on_clipboard(),
            || {
                super::note_paste();
                let bundle = crate::dictation::context::frontmost_bundle_id();
                let gap = crate::paste::pacing::shortcut_gap(bundle.as_deref());
                crate::keyboard::post_command_paced('v', gap)
            },
        )?;
        if let Some(generation) = generation {
            schedule_restore(self.clipboard_restore.clone(), generation, true, None);
        }
        Ok(delivery)
    }

    /// Complete one pasteboard transaction before arming its restore timer.
    /// The poster is the only step that can send keys to another app.
    pub(super) fn offer_audio(
        &mut self,
        path: &Path,
        focused: impl Fn() -> bool,
        keep: bool,
        post: impl FnOnce() -> Result<()>,
    ) -> Result<(AudioDelivery, Option<u64>)> {
        check_audio(path)?;
        self.settle.wait();
        self.continuation.clear();
        let prepared = self.prepared_clipboard.take();
        let revision = self.activity.revision();
        let can_post = focused();
        let keep = !can_post || keep;
        let item = file_item(path, !keep)?;
        let mut pending = self
            .clipboard_restore
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let board = &self.clipboard;
        let initial = board.changeCount();
        let previous = if keep || pending.holds(&initial) {
            None
        } else if let Some(prepared) = prepared.filter(|p| p.change_count == initial) {
            Some(prepared.snapshot)
        } else {
            capture_clipboard(board).ok()
        };
        ensure!(
            board.changeCount() == initial,
            "The clipboard changed while preparing audio"
        );
        let ours = board.clearContents();
        ensure!(
            board.changeCount() == ours,
            "The clipboard changed before copying audio"
        );
        if let Err(error) = write_items(board, &[item]) {
            let original = previous.or_else(|| pending.take_pending(|&count| count == initial));
            if board.changeCount() == ours
                && let Some(original) = original
            {
                restore_clipboard(board, &original)?;
            }
            return Err(error);
        }
        if can_post {
            // Let apps observe the new file types before receiving ⌘V.
            std::thread::sleep(Duration::from_millis(20));
        }
        let delivered = AudioDelivery::post(
            can_post && focused() && self.activity.revision() == revision,
            || board.changeCount() == ours,
            || {
                let result = post();
                self.settle.posted(Instant::now());
                result
            },
        )?;
        let generation = if keep || delivered == AudioDelivery::Copied {
            pending.keep();
            None
        } else {
            Some(pending.register(previous, initial, ours))
        };
        Ok((delivered, generation))
    }
}
