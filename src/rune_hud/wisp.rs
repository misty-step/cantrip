//! Space reserved around the transparent indicator. No backing surface is
//! drawn. The extremes of the trails must clear the camera and Live Text.
use crate::dictation::indicator::{DotFrame, ListeningOutput, Readout};

pub(super) const WIDTH: f32 = 288.0;
pub(super) const HEIGHT: f32 = 62.0;

/// Wisp and Glass are mutually exclusive. Reuse Glass's material slots.
pub(super) fn motion(frame: &DotFrame) -> [f32; 4] {
    // Gather during the existing fade. The stage clock stays at zero
    // with Reduce Motion, so show the finished spark on the first frame.
    let gather = match frame.readout {
        Readout::Done if frame.flow_seconds < 0. => 1.,
        Readout::Done => (frame.pose.clock / 0.19).clamp(0., 1.),
        _ => 0.,
    };
    [
        // Non-Mac overlays have no passive pointer signal. Preserve their
        // existing long-take clock until the host can reveal it on demand.
        if frame.no_audio
            || !cfg!(target_os = "macos") && matches!(frame.readout, Readout::Recording(5..))
        {
            1.
        } else {
            frame.caption_alpha
        },
        frame.work_mix,
        gather,
        f32::from(frame.saving),
    ]
}

/// The shader's readout slot contains whole seconds or a negative stage code.
pub(super) fn readout(frame: &DotFrame) -> f32 {
    match frame.readout {
        Readout::Recording(seconds) | Readout::HandsFree(seconds, _) => seconds as f32,
        Readout::Transcribing => -1.0,
        Readout::Editing => -2.0,
        Readout::Done => -3.0,
        Readout::Failed => -4.0,
        Readout::Saving => -9.0,
    }
}

/// A negative field marker selects the freeform overlay. Hands-free takes
/// use the same caption codes as wisp.wgsl, outside the processing range.
pub(super) fn field_marker(frame: &DotFrame) -> f32 {
    if frame.no_audio {
        return -10.;
    }
    match frame.readout {
        Readout::HandsFree(_, ListeningOutput::Audio) => -5.,
        Readout::HandsFree(_, ListeningOutput::Raw) => -6.,
        Readout::HandsFree(_, ListeningOutput::Clean) => -7.,
        Readout::HandsFree(_, ListeningOutput::Elevate) => -8.,
        _ => -1.,
    }
}
