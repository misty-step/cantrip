use super::*;
use crate::paste::{AudioDelivery, audio::check_audio};

/// X11 exposes the focused window ID. On Wayland use the same compositor
/// window information as dictation modes. If it is absent, only copy.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum AudioTarget {
    X11(u32),
    Wayland { application: String, title: String },
}

impl std::fmt::Debug for AudioTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AudioTarget")
    }
}

impl AudioTarget {
    pub(crate) fn capture() -> Option<Self> {
        match LinuxSession::detect() {
            LinuxSession::X11 => {
                let (connection, _) = x11rb::connect(None).ok()?;
                let id = connection.get_input_focus().ok()?.reply().ok()?.focus;
                // The two special focus IDs None and PointerRoot cannot
                // identify a destination.
                (id > 1).then_some(Self::X11(id))
            }
            LinuxSession::Wayland => {
                let (application, title) = crate::linux::context::wayland_audio_target()?;
                Some(Self::Wayland { application, title })
            }
        }
    }

    fn unchanged(&self) -> bool {
        Self::capture().as_ref() == Some(self)
    }
}

impl LinuxPaster {
    pub(crate) fn paste_audio(
        &mut self,
        path: &Path,
        target: Option<&AudioTarget>,
    ) -> Result<AudioDelivery> {
        check_audio(path)?;
        self.continuation.clear();
        let selection = self.selection.current();
        let Some(target) = target.filter(|t| {
            !(selection == Selection::Wayland
                && crate::linux::clipboard::wayland_without_data_control())
                && t.unchanged()
        }) else {
            self.copy_file_uri(path)?;
            return Ok(AudioDelivery::Copied);
        };
        let uri = file_uri(path)?;
        self.settle.wait();
        let restore = self.restore.clone();
        let mut state = restore.lock().unwrap_or_else(PoisonError::into_inner);
        let keep = crate::labs::keep_on_clipboard();
        if keep {
            state.keep();
        } else {
            state.prepare(
                None,
                |(mime, bytes)| selection.holds(mime.wayland(), bytes),
                || selection.snapshot().ok(),
            );
        }
        self.write_file_uri(&uri)?;
        if matches!(selection, Selection::X11 { .. }) {
            thread::sleep(X11_CLIPBOARD_SETTLE);
        }
        let ours = || selection.holds(Mime::File.wayland(), uri.as_bytes());
        let delivered = AudioDelivery::post(target.unchanged(), ours, || {
            self.send_checked_chord(Chord::Paste, || {
                // A portal prompt or the shortcut release may have taken
                // seconds. Recheck immediately before the actual keystroke.
                if !ours() || !target.unchanged() {
                    return Err(eyre!("Audio paste target or clipboard changed"));
                }
                Ok(())
            })
        })?;
        self.settle.posted(Instant::now());
        if keep || delivered == AudioDelivery::Copied {
            state.keep();
        } else {
            let generation = state.commit((Mime::File, uri.into_bytes()));
            schedule_restore(restore.clone(), generation, selection);
        }
        Ok(delivered)
    }
}
