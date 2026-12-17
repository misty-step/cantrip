//! Space reserved around the transparent indicator. No backing surface is
//! drawn. The extremes of the trails must clear the camera and Live Text.
use crate::dictation::indicator::{DotFrame, ListeningOutput, Readout};

pub(super) const WIDTH: f32 = 288.0;
pub(super) const HEIGHT: f32 = 62.0;

/// Wisp and Glass are mutually exclusive. Reuse Glass's material slots.
pub(super) fn motion(frame: &DotFrame) -> [f32; 4] {
    // Gather during the existing fade. The stage clock stays at zero
    // with Reduce Motion, so show the check mark on the first frame.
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
        // Negative marks an actionable mode. Positive still selects WAV delivery.
        if cfg!(target_os = "macos")
            && !frame.no_audio
            && matches!(frame.readout, Readout::HandsFree(..))
        {
            -1.
        } else {
            f32::from(frame.saving)
        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::{
        DictationFlavour,
        indicator::{DictationIndicatorEvent as Event, IndicatorModel},
    };
    use std::time::{Duration, Instant};

    #[test]
    fn the_mode_affordance_disappears_on_silence_and_submission() {
        let now = Instant::now();
        let mut model = IndicatorModel::new(Default::default(), now);
        model.handle(Event::Started, now, true);
        assert_eq!(motion(&model.step(now, 0.016, true))[3], 0.);
        model.handle(Event::ListeningOutput(DictationFlavour::Elevate), now, true);
        let active = model.step(now, 0.016, true);
        assert_eq!(motion(&active)[3] < 0., cfg!(target_os = "macos"));
        let late = now + Duration::from_secs(3);
        let silent = model.step(late, 0.016, true);
        assert_eq!(field_marker(&silent), -10.);
        assert_eq!(motion(&silent)[3], 0.);
        model.handle(Event::AudioSubmitted { job_id: 1 }, late, true);
        let saving = model.step(late, 0.016, true);
        assert_eq!(motion(&saving)[3], 1.);
    }

    #[test]
    fn stage_label_fades_in_at_two_seconds_or_immediately_under_reduce_motion() {
        for reduce in [false, true] {
            let now = Instant::now();
            let mut model = IndicatorModel::new(Default::default(), now);
            model.handle(Event::Started, now, reduce);
            model.handle(Event::Submitted { job_id: 1 }, now, reduce);
            let mut alpha = |ms| {
                let frame = model.step(now + Duration::from_millis(ms), 0.016, reduce);
                motion(&frame)[0]
            };
            assert_eq!(alpha(0), f32::from(reduce));
            assert_eq!(alpha(1750), f32::from(reduce));
            assert_eq!(alpha(1875), if reduce { 1. } else { 0.5 });
            assert_eq!(alpha(2000), 1.);
        }
    }
}
