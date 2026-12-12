use super::*;
use crate::paste::{AudioDelivery, audio::check_audio};
use std::path::Path;

/// Pin both the foreground window (including its owning process) and the
/// focused control. An unrelated app must never receive a file attachment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AudioTarget {
    window: CaptureWindow,
    focus: isize,
}

impl AudioTarget {
    pub(crate) fn capture() -> Option<Self> {
        let window = CaptureWindow::read()?;
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: info is a writable buffer with its Win32 size set above.
        if unsafe { GetGUIThreadInfo(0, &mut info) } == 0
            || info.hwndActive as isize != window.window
            || info.hwndFocus.is_null()
        {
            return None;
        }
        Some(Self {
            window,
            focus: info.hwndFocus as isize,
        })
    }

    fn unchanged(&self) -> bool {
        let current = Foreground::read();
        !conflicting_modifiers()
            && !current.is_shell()
            && !is_remote_desktop(current.application.as_deref())
            && Self::capture().as_ref() == Some(self)
    }
}

impl WindowsPaster {
    pub(crate) fn paste_audio(
        &mut self,
        path: &Path,
        target: Option<&AudioTarget>,
    ) -> Result<AudioDelivery> {
        check_audio(path)?;
        self.continuation.clear();
        if target.is_some() {
            wait_for_conflicting_modifiers();
        }
        let target = target.filter(|t| t.unchanged());
        let keep = target.is_none() || crate::labs::keep_on_clipboard();
        let mut pending = self
            .clipboard_restore
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let initial = clipboard_sequence();
        let previous = if keep || pending.holds(&initial) {
            None
        } else {
            ClipboardSnapshot::read(&mut self.clipboard).ok()
        };
        if clipboard_sequence() != initial {
            return Err(eyre!("The clipboard changed while preparing audio"));
        }
        let setter = self.clipboard.set();
        let setter = if keep {
            setter
        } else {
            setter.exclude_from_history().exclude_from_cloud()
        };
        setter
            .file_list(&[path])
            .wrap_err("Could not copy the recording as a file")?;
        let ours = clipboard_sequence();
        let delivered = AudioDelivery::post(
            target.is_some_and(AudioTarget::unchanged),
            || {
                self.clipboard
                    .get()
                    .file_list()
                    .is_ok_and(|files| files.len() == 1 && files[0] == path)
                    && clipboard_sequence() == ours
            },
            || send_paste_shortcut(false),
        )?;
        if keep || delivered == AudioDelivery::Copied {
            pending.keep();
        } else {
            let generation = pending.register(previous, initial, ours);
            let clipboard_restore = self.clipboard_restore.clone();
            thread::spawn(move || {
                thread::sleep(CLIPBOARD_RESTORE_DELAY);
                restore_clipboard_generation(&clipboard_restore, generation);
            });
        }
        Ok(delivered)
    }
}
