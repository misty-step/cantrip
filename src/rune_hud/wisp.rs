//! Space reserved around the transparent indicator. No backing surface is
//! drawn. The extremes of the trails must clear the camera and Live Text.
use crate::dictation::indicator::{DotFrame, Readout};

pub(super) const WIDTH: f32 = 288.0;
pub(super) const HEIGHT: f32 = 62.0;

/// The shader's readout slot contains whole seconds or a negative stage code.
/// After 999 minutes the display switches to hours and minutes.
pub(super) fn readout(frame: &DotFrame) -> f32 {
    match frame.readout {
        Readout::Recording(seconds) => seconds as f32,
        Readout::Transcribing => -1.0,
        Readout::Editing => -2.0,
        Readout::Done => -3.0,
        Readout::Failed => -4.0,
    }
}
