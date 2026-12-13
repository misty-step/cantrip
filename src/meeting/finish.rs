//! The final pass of a meeting whose audio is complete: its transcript and
//! the user's Markdown copy, or `final.pending` recovery when Cantrip is
//! quitting. The caller publishes its finished event once it is kept.

use std::fs;
use std::path::Path;

use color_eyre::eyre::Result;

use super::{FINAL_PENDING_FILE, MeetingManifest, MeetingStatus, transcribe, write_manifest};

/// Transcribes a meeting whose audio is complete, with the folder's lock
/// held. A failure while quitting keeps `final.pending` and
/// leaves it Interrupted for the next launch; any other failure keeps the
/// meeting Interrupted with its error.
pub(crate) fn finish_transcription(
    directory: &Path,
    mut manifest: MeetingManifest,
    selection: &crate::transcription::models::TranscriptionSelection,
) -> Result<MeetingManifest> {
    let result = transcribe(directory, &mut manifest, selection, None);
    super::keep_rename(directory, &mut manifest);
    match result {
        Ok(()) => {
            manifest.status = MeetingStatus::Complete;
            manifest.error = None;
            write_manifest(directory, &manifest)?;
            Ok(manifest)
        }
        Err(error) if crate::desktop::process_exit::quitting() => {
            // Quitting cut the final pass short: like quitting while
            // recording, the transcript finishes at the next launch.
            manifest.status = MeetingStatus::Interrupted;
            manifest.error = None;
            fs::write(directory.join(FINAL_PENDING_FILE), b"")?;
            write_manifest(directory, &manifest)?;
            tracing::info!(
                meeting = manifest.id,
                %error,
                "Hex quit during final transcription; the transcript finishes at the next launch"
            );
            Ok(manifest)
        }
        Err(error) => {
            manifest.status = MeetingStatus::Interrupted;
            manifest.error = Some(format!("{error:#}"));
            write_manifest(directory, &manifest)?;
            let _ = fs::remove_file(directory.join(FINAL_PENDING_FILE));
            Err(error)
        }
    }
}
