//! State carried between a hotkey press, microphone startup and release.
use super::{CaptureInstant, CaptureMarker};

#[derive(Clone, Copy)]
pub(super) enum CaptureKind {
    Hotkey,
    AudioFile,
    Programmatic,
}

pub(super) enum CaptureSlot {
    Idle,
    /// Press taken while the stream is closed: the capture starts when the
    /// stream opens.
    Pending(PendingCapture),
    /// A live recording is running inside `Owner::capture`.
    Recording {
        kind: CaptureKind,
    },
}

pub(super) struct PendingCapture {
    pub(super) at: CaptureInstant,
    pub(super) kind: CaptureKind,
    pub(super) intentional_at: Option<CaptureInstant>,
    /// Defers background work while the microphone opens; the recording
    /// takes over with its own.
    pub(super) _capture: CaptureMarker,
}

impl PendingCapture {
    pub(super) fn mark_intentional(&mut self, at: CaptureInstant) {
        let became_intentional = self.intentional_at.is_none()
            && at.duration_since(self.at) >= crate::dictation::MINIMUM_HOLD_DURATION;
        if became_intentional {
            self.intentional_at = Some(at);
        }
    }
}
