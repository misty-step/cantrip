//! A recording travels as a file. Only the OS can offer it to another app,
//! and a successful paste keystroke cannot tell us if that app accepts WAVs.

use color_eyre::eyre::{Result, ensure};
use std::io::Seek;
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AudioDelivery {
    Pasted,
    Copied,
}

/// Never claim the clipboard for a vanished or unfinished recording. The
/// archive/export writer is responsible for finalizing it before handoff.
pub(crate) fn check_audio(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && path.symlink_metadata().is_ok_and(|m| m.is_file())
            && hound::WavReader::open(path).is_ok_and(|wav| {
                let bytes =
                    u64::from(wav.len()) * u64::from(wav.spec().bits_per_sample.div_ceil(8));
                let mut file = wav.into_inner();
                bytes > 0
                    && file.stream_position().is_ok_and(|start| {
                        file.get_ref()
                            .metadata()
                            .is_ok_and(|m| m.len() >= start + bytes)
                    })
            }),
        "The recording is missing or incomplete"
    );
    Ok(())
}

impl AudioDelivery {
    /// Recheck the clipboard *after* any wait for focus, modifiers or an OS
    /// permission dialog. Never paste a newer copy, or retry an uncertain
    /// keystroke. A declined or blocked paste leaves the WAV available.
    pub(crate) fn post(
        focused: bool,
        mut still_ours: impl FnMut() -> bool,
        paste: impl FnOnce() -> Result<()>,
    ) -> Result<Self> {
        ensure!(
            still_ours(),
            "The clipboard changed before audio could be pasted"
        );
        if !focused {
            return Ok(Self::Copied);
        }
        if paste().is_err() {
            ensure!(still_ours(), "The clipboard changed during audio paste");
            tracing::warn!("Automatic file paste was unavailable. The recording was copied.");
            return Ok(Self::Copied);
        }
        Ok(Self::Pasted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_never_posts_after_focus_or_clipboard_changes() {
        assert_eq!(
            AudioDelivery::post(false, || true, || panic!("focus changed")).unwrap(),
            AudioDelivery::Copied
        );
        assert!(AudioDelivery::post(true, || false, || panic!("later copy")).is_err());
        let mut ours = true;
        assert!(
            AudioDelivery::post(
                true,
                || std::mem::take(&mut ours),
                || Err(color_eyre::eyre::eyre!("clipboard replaced while waiting")),
            )
            .is_err()
        );
    }

    #[test]
    fn audio_attempts_one_paste_even_when_the_os_refuses_it() {
        let mut posted = 0;
        let result = AudioDelivery::post(
            true,
            || true,
            || {
                posted += 1;
                Err(color_eyre::eyre::eyre!("denied"))
            },
        );
        assert_eq!(result.unwrap(), AudioDelivery::Copied);
        assert_eq!(posted, 1);
        assert_eq!(
            AudioDelivery::post(true, || true, || Ok(())).unwrap(),
            AudioDelivery::Pasted
        );
    }
}
