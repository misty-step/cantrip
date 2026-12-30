//! The dictation HUD's lifecycle and animation, the same on every OS: the
//! event vocabulary the listener reports, the phase and job bookkeeping, and
//! shared motion and microphone response. Both GPU styles consume the
//! same frame, with no text, geometry or per-pixel buffers.
//!
//! Time is passed in, never read, so a recorded schedule replays exactly
//! (`rune_hud`'s frame captures).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::rune_hud::signal::{self, Motion, Pose, Tuning};

/// The loudness before any meter arrives, dBFS.
const SILENT: f32 = -120.0;
/// Start fading during the delivery glint, not after it.
const COMPLETED_VISIBLE_DURATION: Duration = Duration::from_millis(100);
const FAILED_VISIBLE_DURATION: Duration = Duration::from_millis(600);

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Debug)]
pub enum DictationIndicatorEvent {
    Reset,
    /// A known output at capture start colors the signal even on a held key.
    InitialOutput(ListeningOutput),
    /// The selected output of a hands-free keyboard take. Starts and switches
    /// arrive on the same channel as the end of that take.
    ListeningOutput(super::DictationFlavour),
    Started,
    Meter {
        average: f32,
        // The indicator follows `average`; the window's meters read
        // `input_level` instead.
        #[allow(dead_code)]
        peak: f32,
    },
    Submitted {
        job_id: u64,
    },
    /// Direct WAV delivery never enters transcription.
    AudioSubmitted {
        job_id: u64,
    },
    Transcribing {
        job_id: u64,
    },
    Processing {
        job_id: u64,
    },
    Discarded,
    Cancelled,
    JobCompleted {
        job_id: u64,
    },
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    JobCancelled {
        job_id: u64,
    },
    JobFailed {
        job_id: u64,
        /// Why it failed, for Labs › Failure notices; the HUD ignores it.
        message: Option<String>,
    },
    Failed {
        /// Why it failed, for Labs › Failure notices; the HUD ignores it.
        message: Option<String>,
    },
}

impl DictationIndicatorEvent {
    /// The final delivery choice wins, including when recording was held,
    /// switched mid-take, or cut short by a device loss.
    pub(crate) fn submitted(job_id: u64, flavour: super::DictationFlavour) -> Self {
        if flavour == super::DictationFlavour::Audio {
            Self::AudioSubmitted { job_id }
        } else {
            Self::Submitted { job_id }
        }
    }

    /// A `Meter` event from captured samples: their RMS and absolute peak
    /// around the chunk's mean, so a microphone's DC offset never reads as
    /// loudness; `None` for no samples.
    pub fn meter(samples: &[f32]) -> Option<Self> {
        if samples.is_empty() {
            return None;
        }
        let count = samples.len() as f32;
        let mean = samples.iter().sum::<f32>() / count;
        let mut sum_of_squares = 0.0;
        let mut peak = 0.0_f32;
        for sample in samples {
            let centered = sample - mean;
            sum_of_squares += centered * centered;
            peak = peak.max(centered.abs());
        }
        Some(Self::Meter {
            average: (sum_of_squares / count).sqrt(),
            peak,
        })
    }
}

#[cfg(target_os = "macos")]
pub use macos::*;

/// macOS reports through a channel the main thread's pump drains into the
/// HUD (`rune_hud::macos`).
#[cfg(target_os = "macos")]
mod macos {
    use std::sync::mpsc::{self, Receiver, Sender};

    use super::DictationIndicatorEvent;

    #[derive(Clone)]
    pub struct DictationIndicatorSender(Sender<DictationIndicatorEvent>);

    impl DictationIndicatorSender {
        pub fn send(&self, event: DictationIndicatorEvent) {
            if self.0.send(event).is_ok() {
                // The pump idles between events; this wakes it at once.
                crate::macos_rune::wake_pump();
            }
        }
    }

    pub fn channel() -> (DictationIndicatorSender, Receiver<DictationIndicatorEvent>) {
        let (sender, receiver) = mpsc::channel();
        (DictationIndicatorSender(sender), receiver)
    }
}

#[derive(Debug, Eq, PartialEq)]
struct PendingJob {
    submitted: Instant,
    step: Work,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(crate) enum Work {
    Transcribing,
    Editing,
    Saving,
}

/// The HUD's explicit lifecycle state: active capture, pending jobs,
/// and terminal outcomes live in one variant so illegal
/// combinations are unrepresentable.
#[derive(Debug, Eq, PartialEq)]
enum HudState {
    /// Idle and hidden; the indicator may still be fading out its last look.
    Hidden,
    /// Actively capturing audio; earlier accepted jobs may still be running.
    Recording {
        jobs: BTreeMap<u64, PendingJob>,
        output: Option<ListeningOutput>,
    },
    /// No active capture, with at least one output in flight.
    Working { jobs: BTreeMap<u64, PendingJob> },
    /// Showing the done look until its visible duration elapses, then hidden.
    Completed { started: Instant },
    /// Showing the failed look until [`FAILED_VISIBLE_DURATION`] elapses, then
    /// hidden.
    Failed { started: Instant },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum JobOutcome {
    Completed,
    Cancelled,
    Failed,
}

impl HudState {
    fn take_jobs(&mut self) -> BTreeMap<u64, PendingJob> {
        match self {
            Self::Recording { jobs, .. } | Self::Working { jobs } => std::mem::take(jobs),
            Self::Hidden | Self::Completed { .. } | Self::Failed { .. } => BTreeMap::new(),
        }
    }

    // Display the most recent take. Queued callbacks for an earlier job
    // cannot change the step of the current one.
    fn current_job(&self) -> Option<&PendingJob> {
        let Self::Working { jobs } = self else {
            return None;
        };
        // Job IDs are assigned in submission order.
        jobs.last_key_value().map(|(_, job)| job)
    }

    fn update_job(&mut self, id: u64, step: Work) {
        if let Self::Working { jobs } | Self::Recording { jobs, .. } = self
            && let Some(job) = jobs.get_mut(&id)
            && job.step != Work::Saving
        {
            job.step = step;
        }
    }

    fn status(&self) -> Option<&'static str> {
        match self {
            Self::Recording { .. } => Some("Recording"),
            Self::Working { .. } => Some(match self.current_job()?.step {
                Work::Editing => "Processing",
                Work::Transcribing => "Transcribing",
                Work::Saving => "Saving…",
            }),
            Self::Failed { .. } => Some("Failed"),
            Self::Hidden | Self::Completed { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListeningOutput {
    Audio,
    Raw,
    Clean,
    Elevate,
}

impl ListeningOutput {
    /// This path also runs on shortcut presses. Never consult settings there.
    pub(crate) fn explicit(flavour: super::DictationFlavour) -> Option<Self> {
        use super::DictationFlavour;
        Some(match flavour {
            DictationFlavour::Audio => Self::Audio,
            DictationFlavour::Raw => Self::Raw,
            DictationFlavour::Clean => Self::Clean,
            DictationFlavour::Elevate => Self::Elevate,
            _ => return None,
        })
    }

    pub(crate) fn resolve(flavour: super::DictationFlavour) -> Self {
        // Snapshot the normal choice once in the UI, never on the audio
        // or keyboard thread and never once per frame.
        Self::explicit(flavour).unwrap_or_else(|| {
            Self::configured(&crate::cantrip::config::Config::load_cached_for_ui().post_processing)
        })
    }

    fn weights(self) -> [f32; 4] {
        match self {
            Self::Audio => [1., 0., 0., 0.],
            Self::Raw => [0., 1., 0., 0.],
            Self::Clean => [0., 0., 1., 0.],
            Self::Elevate => SIGNATURE,
        }
    }

    fn configured(config: &crate::cantrip::config::PostProcessingConfig) -> Self {
        use crate::cantrip::config::{PostProcMode, PostProcProvider};
        if !config.enabled || config.provider == PostProcProvider::None {
            return Self::Raw;
        }
        match config.mode {
            PostProcMode::Clean => Self::Clean,
            PostProcMode::Elevate => Self::Elevate,
            PostProcMode::Raw => Self::Raw,
        }
    }
}

/// The original unlabelled signal uses the same trajectories as Elevate.
const SIGNATURE: [f32; 4] = [0., 0., 0., 1.];

struct OutputTransition {
    started: Instant,
    from: [f32; 4],
    to: [f32; 4],
}

/// Cross-fade only the ink, using the original 17-frame easing.
struct Blend {
    value: [f32; 4],
    transition: Option<OutputTransition>,
}

impl Blend {
    fn new(value: [f32; 4]) -> Self {
        Self {
            value,
            transition: None,
        }
    }

    fn select(&mut self, mode: ListeningOutput, now: Instant, instant: bool) {
        let to = mode.weights();
        if instant {
            *self = Self::new(to);
        } else if self.transition.as_ref().map_or(self.value, |t| t.to) != to {
            self.transition = Some(OutputTransition {
                started: now,
                from: self.value,
                to,
            });
        }
    }

    fn step(&mut self, now: Instant, reduce: bool) {
        let Some(change) = &self.transition else {
            return;
        };
        let t = now.saturating_duration_since(change.started).as_secs_f32() / (17. / 60.);
        if reduce || t >= 1. {
            *self = Self::new(change.to);
        } else {
            let ease = t * t * (3. - 2. * t);
            self.value =
                std::array::from_fn(|i| change.from[i] * (1. - ease) + change.to[i] * ease);
        }
    }
}

/// Symbolic state for the indicator. No text or display durations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readout {
    Recording,
    HandsFree(ListeningOutput),
    Transcribing,
    Editing,
    Saving,
    Done,
    Failed,
}

/// Uniform inputs for one frame of either style.
#[derive(Clone, Debug, PartialEq)]
pub struct DotFrame {
    pub readout: Readout,
    pub no_audio: bool,
    /// Starting strand geometry in Audio, Raw, Clean, Elevate order.
    pub(crate) output_mix: [f32; 4],
    /// Listening ink only. Work phases have their own palettes.
    pub(crate) ink_mix: [f32; 4],
    /// How far the listening strands have changed into the working texture.
    pub work_mix: f32,
    /// Last non-terminal work state, retained through the delivery glint.
    pub(crate) work: Option<Work>,
    /// Time from the start of this take, continuous across stage changes.
    /// A negative time requests a stationary composition.
    pub flow_seconds: f32,
    /// How far the transcription trails have blended into the editing stream.
    pub edit_mix: f32,
    pub pose: Pose,
}

/// State shared by both GPU styles.
pub struct IndicatorModel {
    state: HudState,
    last_chunk: Instant,
    last_signal: Option<Instant>,
    no_audio: bool,
    started: Instant,
    strands: [f32; 4],
    ink: Blend,
    work_mix: f32,
    work: Option<Work>,
    flow_seconds: f32,
    edit_mix: f32,
    readout: Readout,
    motion: Motion,
    /// The microphone's loudness, dBFS.
    loudness: f32,
    /// Since an event, until a step finds everything settled out of sight.
    active: bool,
}

impl IndicatorModel {
    pub fn new(tuning: Tuning, now: Instant) -> Self {
        Self {
            state: HudState::Hidden,
            last_chunk: now,
            last_signal: None,
            no_audio: false,
            started: now,
            strands: SIGNATURE,
            ink: Blend::new([0.; 4]),
            work_mix: 0.,
            work: None,
            flow_seconds: 0.,
            edit_mix: 0.,
            readout: Readout::Recording,
            motion: Motion::new(tuning),
            loudness: SILENT,
            active: false,
        }
    }

    /// Whether the HUD wants frames: from an event until a step finds it
    /// settled out of sight.
    pub fn active(&self) -> bool {
        self.active
    }

    /// Whether the HUD is recording a capture: the one phase whose only events
    /// are meters, so the only one a recovery re-ask may act on (#1793).
    pub fn recording(&self) -> bool {
        matches!(self.state, HudState::Recording { .. })
    }

    /// The meter's loudness, dBFS: tests check that a meter still updates it
    /// when the update draws no frame of its own.
    #[cfg(test)]
    pub fn loudness(&self) -> f32 {
        self.loudness
    }

    /// Assistive technology receives the active stage even without a caption.
    pub fn status(&self) -> Option<&'static str> {
        if self.no_audio && matches!(self.state, HudState::Recording { .. }) {
            Some("No audio detected")
        } else {
            self.state.status()
        }
    }

    /// The frame as it stands, without advancing.
    pub fn frame(&self) -> DotFrame {
        DotFrame {
            readout: self.readout,
            no_audio: self.no_audio && matches!(self.state, HudState::Recording { .. }),
            output_mix: self.strands,
            ink_mix: self.ink.value,
            work_mix: self.work_mix,
            work: self.work,
            flow_seconds: self.flow_seconds,
            edit_mix: self.edit_mix,
            pose: self.motion.pose(),
        }
    }

    pub(crate) fn set_ink(&mut self, mode: ListeningOutput, now: Instant, reduce: bool) {
        if self.recording() {
            self.ink
                .select(mode, now, reduce || self.ink.value == [0.; 4]);
        }
    }

    // A keyboard take can start with its own strand pattern. Once the
    // signal has ink, even a held-key picker change is color only.
    fn keyboard_output(&mut self, mode: ListeningOutput, now: Instant, reduce: bool) {
        if self.ink.value == [0.; 4] {
            self.strands = mode.weights();
        }
        self.set_ink(mode, now, reduce);
    }

    pub fn handle(&mut self, event: DictationIndicatorEvent, now: Instant, reduce: bool) {
        self.active = true;
        match event {
            DictationIndicatorEvent::InitialOutput(mode) => {
                if matches!(self.state, HudState::Recording { output: None, .. }) {
                    self.keyboard_output(mode, now, reduce);
                }
            }
            DictationIndicatorEvent::ListeningOutput(flavour) => {
                if let HudState::Recording { output, .. } = &mut self.state {
                    let next = ListeningOutput::resolve(flavour);
                    *output = Some(next);
                    self.keyboard_output(next, now, reduce);
                }
            }
            DictationIndicatorEvent::Reset => {
                self.state = HudState::Hidden;
                self.loudness = SILENT;
            }
            DictationIndicatorEvent::Started => {
                let jobs = self.state.take_jobs();
                self.state = HudState::Recording { jobs, output: None };
                self.started = now;
                self.strands = SIGNATURE;
                self.ink = Blend::new([0.; 4]);
                self.last_chunk = now;
                self.last_signal = None;
                self.no_audio = false;
                self.work_mix = 0.;
                self.work = None;
                self.edit_mix = 0.;
                self.loudness = SILENT;
                self.motion.restart();
            }
            DictationIndicatorEvent::Meter { average, .. } => {
                self.loudness = signal::loudness(average);
                self.last_chunk = now;
                // Use DC-corrected RMS before the display's automatic gain.
                if average.is_finite() && average >= 0.000_5 {
                    self.last_signal = Some(now);
                    self.no_audio = false;
                }
            }
            DictationIndicatorEvent::Submitted { job_id }
            | DictationIndicatorEvent::AudioSubmitted { job_id } => {
                let mut jobs = self.state.take_jobs();
                let step = if matches!(event, DictationIndicatorEvent::AudioSubmitted { .. }) {
                    Work::Saving
                } else {
                    Work::Transcribing
                };
                jobs.insert(
                    job_id,
                    PendingJob {
                        submitted: now,
                        step,
                    },
                );
                self.state = HudState::Working { jobs };
            }
            DictationIndicatorEvent::Transcribing { job_id } => {
                self.state.update_job(job_id, Work::Transcribing);
            }
            DictationIndicatorEvent::Processing { job_id } => {
                self.state.update_job(job_id, Work::Editing);
            }
            DictationIndicatorEvent::Discarded | DictationIndicatorEvent::Cancelled => {
                self.finish_capture(now, false);
            }
            DictationIndicatorEvent::JobCompleted { job_id } => {
                self.finish_job(job_id, now, JobOutcome::Completed);
            }
            DictationIndicatorEvent::JobCancelled { job_id } => {
                self.finish_job(job_id, now, JobOutcome::Cancelled);
            }
            DictationIndicatorEvent::JobFailed { job_id, .. } => {
                self.finish_job(job_id, now, JobOutcome::Failed);
            }
            DictationIndicatorEvent::Failed { .. } => {
                self.finish_capture(now, true);
            }
        }
    }

    fn finish_capture(&mut self, now: Instant, failed: bool) {
        match std::mem::replace(&mut self.state, HudState::Hidden) {
            HudState::Recording { jobs, .. } if !jobs.is_empty() => {
                self.state = HudState::Working { jobs };
            }
            HudState::Working { jobs } => {
                self.state = HudState::Working { jobs };
            }
            _ => {
                self.state = if failed {
                    HudState::Failed { started: now }
                } else {
                    HudState::Hidden
                };
            }
        }
    }

    fn finish_job(&mut self, job_id: u64, now: Instant, outcome: JobOutcome) {
        match &mut self.state {
            HudState::Recording { jobs, .. } => {
                jobs.remove(&job_id);
            }
            HudState::Working { jobs } => {
                if jobs.remove(&job_id).is_none() || !jobs.is_empty() {
                    return;
                }
                self.state = match outcome {
                    JobOutcome::Completed => HudState::Completed { started: now },
                    JobOutcome::Cancelled => HudState::Hidden,
                    JobOutcome::Failed => HudState::Failed { started: now },
                };
            }
            HudState::Hidden | HudState::Completed { .. } | HudState::Failed { .. } => {}
        }
    }

    /// Keep both the stage and its shape when hidden. Successful delivery
    /// fades the last visible strands, even for a very quick job.
    fn advance_readout(&mut self, now: Instant, dt: f32, reduce: bool) {
        match self.state {
            HudState::Recording { output, .. } => {
                // A dead stream deserves prompt feedback. Give a speaker
                // more time to pause once we've heard actual input.
                let stalled =
                    now.saturating_duration_since(self.last_chunk) >= Duration::from_secs(2);
                let quiet = self.last_signal.map_or(
                    now.saturating_duration_since(self.started) >= Duration::from_secs(2),
                    |last| now.saturating_duration_since(last) >= Duration::from_secs(6),
                );
                self.no_audio = stalled || quiet;
                self.readout = output.map_or(Readout::Recording, Readout::HandsFree);
            }
            HudState::Working { .. } => {
                let Some(job) = self.state.current_job() else {
                    return;
                };
                let age = now.saturating_duration_since(job.submitted);
                self.work_mix = if reduce {
                    1.
                } else {
                    (age.as_secs_f32() / 0.16).min(1.)
                };
                self.work = Some(job.step);
                let editing = f32::from(job.step == Work::Editing);
                if reduce {
                    self.edit_mix = editing;
                } else {
                    self.edit_mix += (editing - self.edit_mix) * (1. - (-dt / 0.06).exp());
                }
                self.readout = match job.step {
                    Work::Editing => Readout::Editing,
                    Work::Transcribing => Readout::Transcribing,
                    Work::Saving => Readout::Saving,
                };
            }
            HudState::Completed { .. } => {
                self.readout = Readout::Done;
            }
            HudState::Failed { .. } => {
                self.readout = Readout::Failed;
            }
            HudState::Hidden => {}
        }
    }

    /// A held normal shortcut on Mac only sends Started. Resolve the default
    /// once, after any explicit start events and before the first live frame.
    #[cfg(target_os = "macos")]
    pub(crate) fn ensure_ink(&mut self) {
        if self.recording() && self.ink.value == [0.; 4] {
            let mode = ListeningOutput::resolve(super::DictationFlavour::Normal);
            self.ink = Blend::new(mode.weights());
        }
    }

    /// Advances `dt` seconds to `now` and returns what to draw. Once
    /// everything has settled out of sight, [`Self::active`] turns false.
    pub fn step(&mut self, now: Instant, dt: f32, reduce: bool) -> DotFrame {
        let dt = dt.clamp(1.0 / 240.0, 1.0 / 20.0);
        match self.state {
            HudState::Completed { started }
                if now.saturating_duration_since(started) >= COMPLETED_VISIBLE_DURATION =>
            {
                self.state = HudState::Hidden;
            }
            HudState::Failed { started }
                if now.saturating_duration_since(started) >= FAILED_VISIBLE_DURATION =>
            {
                self.state = HudState::Hidden;
            }
            _ => {}
        }
        let visible = !matches!(self.state, HudState::Hidden);
        let previous = self.readout;
        self.advance_readout(now, dt, reduce);
        // Keep the blend running across release, independent of frame rate.
        self.ink.step(now, reduce);
        self.flow_seconds = if reduce {
            -1.
        } else {
            now.saturating_duration_since(self.started).as_secs_f32()
        };
        let recording = matches!(self.state, HudState::Recording { .. });
        let input = (recording && !self.no_audio).then_some(self.loudness);
        // Started already restarts the clock. A new hands-free choice
        // changes the readout within the same recording stage.
        let stage_changed = !recording && previous != self.readout;
        self.motion
            .advance(dt, visible, input, reduce, stage_changed);
        self.active = visible || !self.motion.settled();
        self.frame()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_output_colors_the_stream_without_making_it_hands_free() {
        use DictationIndicatorEvent as E;
        let now = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), now);
        m.handle(E::Started, now, false);
        m.handle(E::InitialOutput(ListeningOutput::Clean), now, false);
        let held = m.step(now, 0.016, false);
        assert_eq!(held.output_mix, [0., 0., 1., 0.]);
        assert_eq!(held.readout, Readout::Recording);
    }

    #[test]
    fn changing_ink_preserves_motion_and_retargets_from_the_visible_color() {
        use ListeningOutput::{Clean, Elevate, Raw};
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(DictationIndicatorEvent::Started, start, false);
        model.set_ink(Raw, start, false);
        assert_eq!(model.frame().ink_mix, Raw.weights());
        model.set_ink(Clean, at(100), false);
        let mid = model.step(at(242), 0.016, false);
        assert!((mid.ink_mix[1] - 0.5).abs() < 0.01);
        assert!((mid.ink_mix[2] - 0.5).abs() < 0.01);
        assert_eq!(mid.output_mix, SIGNATURE);
        assert_eq!(mid.readout, Readout::Recording);
        model.set_ink(Elevate, at(242), false);
        assert_eq!(model.frame(), mid);
        let end = model.step(at(550), 0.016, false);
        assert_eq!(end.ink_mix, Elevate.weights());
        assert_eq!(end.flow_seconds, 0.55);
        model.set_ink(Clean, at(600), true);
        assert_eq!(model.frame().ink_mix, Clean.weights());
        model.handle(DictationIndicatorEvent::Started, at(700), false);
        assert_eq!(model.frame().ink_mix, [0.; 4]);
    }

    #[test]
    fn held_shortcut_keeps_its_starting_shape_while_color_fades() {
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, false);
        m.handle(E::InitialOutput(ListeningOutput::Clean), start, false);
        m.handle(E::InitialOutput(ListeningOutput::Elevate), start, false);
        assert_eq!(m.frame().ink_mix, ListeningOutput::Clean.weights());
        assert_eq!(m.frame().output_mix, ListeningOutput::Clean.weights());
        let still = m.step(start, 0.016, true);
        assert_eq!(still.ink_mix, ListeningOutput::Elevate.weights());
        assert_eq!(still.readout, Readout::Recording);
    }

    #[test]
    fn output_changes_blend_from_the_visible_colors_through_submission() {
        use super::super::DictationFlavour::{Audio, Clean, Raw};
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, false);
        m.handle(E::ListeningOutput(Audio), start, false);
        assert_eq!(m.step(start, 0.016, false).ink_mix, [1., 0., 0., 0.]);
        m.handle(E::ListeningOutput(Raw), at(100), false);
        let midway = m.step(at(242), 0.016, false);
        assert_eq!(midway.output_mix, ListeningOutput::Audio.weights());
        assert_eq!(midway.pose.clock, 0.032);
        let middle = midway.ink_mix;
        assert!((middle[0] - 0.5).abs() < 0.01 && (middle[1] - 0.5).abs() < 0.01);
        m.handle(E::ListeningOutput(Clean), at(242), false);
        assert_eq!(m.step(at(242), 0.016, false).ink_mix, middle);
        m.handle(E::Submitted { job_id: 1 }, at(243), false);
        let mix = m.step(at(360), 0.016, false).ink_mix;
        assert!(mix[0] > 0. && mix[1] > 0. && mix[2] > 0.);
        assert!((mix.iter().sum::<f32>() - 1.).abs() < 0.001);
        m.handle(E::Processing { job_id: 1 }, at(600), false);
        assert_eq!(m.step(at(650), 0.016, false).ink_mix, [0., 0., 1., 0.]);
        m.handle(E::JobCompleted { job_id: 1 }, at(700), false);
        assert_eq!(m.step(at(750), 0.016, false).ink_mix, [0., 0., 1., 0.]);
        m.handle(E::Started, at(760), false);
        let fresh = m.step(at(765), 0.016, false);
        assert_eq!(fresh.ink_mix, [0.; 4]);
        assert_eq!(fresh.output_mix, SIGNATURE);
        m.handle(E::ListeningOutput(Audio), at(770), true);
        m.handle(E::ListeningOutput(Raw), at(780), true);
        let reduced = m.step(at(780), 0.016, true);
        assert_eq!(reduced.ink_mix, ListeningOutput::Raw.weights());
        assert_eq!(reduced.output_mix, ListeningOutput::Audio.weights());
    }

    #[test]
    fn silence_warning_tracks_input_without_ending_or_restarting_the_take() {
        for reduce in [false, true] {
            let start = Instant::now();
            let mut m = IndicatorModel::new(Tuning::default(), start);
            use DictationIndicatorEvent as E;
            let time = |s| start + Duration::from_secs(s);
            let silent = E::meter(&[0.1; 64]).unwrap();
            m.handle(E::Started, start, reduce);
            assert!(!m.step(time(1), 0.016, reduce).no_audio);
            m.handle(silent, time(2), reduce);
            let warning = m.step(time(2), 0.016, reduce);
            assert!(warning.no_audio);
            assert_eq!(m.status(), Some("No audio detected"));
            m.handle(
                E::ListeningOutput(super::super::DictationFlavour::Audio),
                time(2),
                reduce,
            );
            assert!(m.step(time(2), 0.016, reduce).no_audio);
            m.handle(E::meter(&[0.003, -0.003]).unwrap(), time(3), reduce);
            assert!(!m.step(time(3), 0.016, reduce).no_audio);
            assert!(m.step(time(5), 0.016, reduce).no_audio); // stalled callbacks
            m.handle(E::meter(&[0.1, -0.1]).unwrap(), time(6), reduce);
            for sec in 7..=12 {
                m.handle(E::meter(&[0.; 64]).unwrap(), time(sec), reduce);
                let f = m.step(time(sec), 0.016, reduce);
                assert_eq!(f.no_audio, sec >= 12);
                assert_eq!(f.readout, Readout::HandsFree(ListeningOutput::Audio));
            }
            m.handle(E::Submitted { job_id: 1 }, time(13), reduce);
            assert!(!m.step(time(13), 0.016, reduce).no_audio);
            m.handle(E::Started, time(14), reduce);
            assert!(!m.step(time(14), 0.016, reduce).no_audio);
        }
    }

    #[test]
    fn reduced_motion_preserves_energy_but_never_advances_geometry() {
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, true);
        let silent = m.step(start, 0.016, true);
        let later = start + Duration::from_secs(3600);
        m.handle(E::meter(&[0.1, -0.1]).unwrap(), later, true);
        let voiced = m.step(later, 0.016, true);
        assert!(voiced.pose.level > silent.pose.level);
        for f in [silent, voiced] {
            assert_eq!(f.readout, Readout::Recording);
            assert_eq!(f.flow_seconds, -1.);
            assert_eq!(f.pose.scale, 1.);
            assert_eq!(f.pose.clock, 0.);
        }
    }

    #[test]
    fn direct_file_is_a_save_even_when_queued_behind_a_long_cleanup() {
        use super::super::DictationFlavour::{Audio, Normal};
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, true);
        m.handle(E::submitted(1, Normal), start, true);
        m.handle(E::Processing { job_id: 1 }, start, true);
        let now = start + Duration::from_secs(20);
        m.handle(E::Started, now, true);
        m.handle(E::submitted(2, Audio), now, true);
        m.handle(E::Transcribing { job_id: 1 }, now, true);
        m.handle(E::Processing { job_id: 2 }, now, true);
        assert_eq!(m.status(), Some("Saving…"));
        let save = m.step(now, 0.016, true);
        assert_eq!(save.readout, Readout::Saving);
        assert_eq!(save.work, Some(Work::Saving));
        m.handle(E::JobCompleted { job_id: 1 }, now, true);
        let save = m.step(now + Duration::from_secs(6), 0.016, true);
        assert_eq!(save.readout, Readout::Saving);
    }

    #[test]
    fn completion_keeps_the_last_weave_until_the_light_has_gathered() {
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, false);
        m.handle(E::Submitted { job_id: 1 }, start, false);
        let half = m.step(start + Duration::from_millis(80), 0.016, false);
        assert!((half.work_mix - 0.5).abs() < 0.001);
        m.handle(
            E::Processing { job_id: 1 },
            start + Duration::from_secs(1),
            false,
        );
        for i in 1..60 {
            m.step(start + Duration::from_millis(1000 + i * 16), 0.016, false);
        }
        let edit = m.frame();
        assert!(edit.edit_mix > 0.99);
        let stop = start + Duration::from_secs(2);
        m.handle(E::JobCompleted { job_id: 1 }, stop, false);
        for i in 0..12 {
            let done = m.step(stop + Duration::from_millis(i * 16), 0.016, false);
            assert_eq!(done.readout, Readout::Done);
            assert_eq!(done.edit_mix, edit.edit_mix);
            assert_eq!(done.work_mix, edit.work_mix);
        }
    }

    #[test]
    fn an_older_edit_never_masks_recording() {
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, true);
        let now = start + Duration::from_secs(6_202);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Recording);
        m.handle(E::Submitted { job_id: 1 }, now, true);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Transcribing);
        let now = now + Duration::from_secs(8);
        m.handle(E::Processing { job_id: 1 }, now, true);
        assert_eq!(m.status(), Some("Processing"));
        let editing = m.step(now, 0.016, true);
        assert_eq!(editing.readout, Readout::Editing);
        m.handle(E::Started, now, true);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Recording);
        m.handle(E::Cancelled, now, true);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Editing);
        m.handle(E::JobCompleted { job_id: 1 }, now, true);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Done);
    }

    #[test]
    fn ordinary_hands_free_uses_the_configured_output_when_active() {
        use crate::cantrip::config::{Config, PostProcMode, PostProcProvider};
        let mut config = Config::default().post_processing;
        config.enabled = true;
        for (mode, expected) in [
            (PostProcMode::Raw, ListeningOutput::Raw),
            (PostProcMode::Clean, ListeningOutput::Clean),
            (PostProcMode::Elevate, ListeningOutput::Elevate),
        ] {
            config.mode = mode;
            assert_eq!(ListeningOutput::configured(&config), expected);
        }
        config.enabled = false;
        assert_eq!(ListeningOutput::configured(&config), ListeningOutput::Raw);
        config.enabled = true;
        config.provider = PostProcProvider::None;
        assert_eq!(ListeningOutput::configured(&config), ListeningOutput::Raw);
    }

    #[test]
    fn meter_reports_rms_and_peak() {
        let Some(DictationIndicatorEvent::Meter { average, peak }) =
            DictationIndicatorEvent::meter(&[-0.5, 0.5])
        else {
            panic!("expected a meter event");
        };
        assert!((average - 0.5).abs() < f32::EPSILON);
        assert!((peak - 0.5).abs() < f32::EPSILON);
        assert!(DictationIndicatorEvent::meter(&[]).is_none());
    }

    /// Some microphones (a Ryzen built-in digital microphone, #841) carry a
    /// constant DC offset louder than the speech; the meter measures around
    /// each chunk's mean, as the dictation silence gate does.
    #[test]
    fn a_dc_offset_never_reads_as_loudness() {
        let Some(DictationIndicatorEvent::Meter { average, peak }) =
            DictationIndicatorEvent::meter(&[0.2; 512])
        else {
            panic!("expected a meter event");
        };
        assert!(
            average < 1e-5,
            "a constant offset reads as silence: {average}"
        );
        assert!(peak < 1e-5, "and has no peak: {peak}");

        let Some(DictationIndicatorEvent::Meter { average, peak }) =
            DictationIndicatorEvent::meter(&[0.7, -0.3])
        else {
            panic!("expected a meter event");
        };
        assert!((average - 0.5).abs() < 1e-6);
        assert!((peak - 0.5).abs() < 1e-6);
    }

    /// The HUD's status for screen readers follows the capture and its job,
    /// and says nothing once the HUD fades out.
    #[test]
    fn the_status_says_recording_then_transcribing() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        assert_eq!(model.status(), None);
        model.handle(DictationIndicatorEvent::Started, start, false);
        assert_eq!(model.status(), Some("Recording"));
        model.handle(
            DictationIndicatorEvent::Submitted { job_id: 1 },
            start,
            false,
        );
        assert_eq!(model.status(), Some("Transcribing"));
        model.handle(
            DictationIndicatorEvent::JobFailed {
                job_id: 1,
                message: None,
            },
            start,
            false,
        );
        assert_eq!(model.status(), Some("Failed"));
        model.handle(DictationIndicatorEvent::Started, start, false);
        model.handle(DictationIndicatorEvent::Discarded, start, false);
        assert_eq!(model.status(), None);
    }

    /// Only the recording phase reports nothing but meters, so it is the only
    /// phase a recovery re-ask may act on: `active` stays true through the
    /// transcribing, done and failed looks, which draw their own frames (#1793).
    #[test]
    fn only_the_recording_phase_is_recording() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        assert!(!model.recording());
        model.handle(DictationIndicatorEvent::Started, start, false);
        assert!(model.recording());
        model.handle(
            DictationIndicatorEvent::Submitted { job_id: 1 },
            start,
            false,
        );
        assert!(!model.recording(), "transcribing draws its own frames");
        model.handle(
            DictationIndicatorEvent::JobFailed {
                job_id: 1,
                message: None,
            },
            start,
            false,
        );
        assert!(!model.recording());
        model.handle(DictationIndicatorEvent::Started, start, false);
        assert!(model.recording());
        model.handle(
            DictationIndicatorEvent::Failed { message: None },
            start,
            false,
        );
        assert!(!model.recording());
        model.handle(DictationIndicatorEvent::Started, start, false);
        model.handle(DictationIndicatorEvent::Cancelled, start, false);
        assert!(!model.recording());
        model.handle(DictationIndicatorEvent::Reset, start, false);
        assert!(!model.recording());
    }

    fn at(start: Instant, seconds: f32) -> Instant {
        start + Duration::from_secs_f32(seconds)
    }

    fn run(model: &mut IndicatorModel, start: Instant, from: f32, seconds: f32) -> Vec<DotFrame> {
        (0..(seconds * 60.0) as usize)
            .map(|n| model.step(at(start, from + n as f32 / 60.0), 1.0 / 60.0, false))
            .collect()
    }

    /// A hot Linux microphone speaks near −18 dBFS RMS, which a fixed gain
    /// pins at full, so the HUD sat still: the auto level keeps it moving.
    #[test]
    fn a_hot_microphone_still_moves_the_signal() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(DictationIndicatorEvent::Started, start, false);
        let mut levels = Vec::new();
        for n in 0..360 {
            let t = n as f32 / 60.0;
            let now = at(start, t);
            // Syllables at 4 Hz between −24 and −12 dBFS.
            let db = -18.0 + 6.0 * (t * 4.0 * std::f32::consts::TAU).sin();
            let rms = 10_f32.powf(db / 20.0);
            model.handle(
                DictationIndicatorEvent::Meter {
                    average: rms,
                    peak: (rms * 3.0).min(1.0),
                },
                now,
                false,
            );
            model.step(now, 1.0 / 60.0, false);
            if t > 2.0 {
                levels.push(model.frame().pose.level);
            }
        }
        let low = levels.iter().copied().fold(f32::MAX, f32::min);
        let high = levels.iter().copied().fold(0.0, f32::max);
        assert!(high - low > 0.35, "the level swings {low}..{high}");
    }

    #[test]
    fn a_dictation_records_processes_finishes_and_settles() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(DictationIndicatorEvent::Started, start, false);
        model.handle(
            DictationIndicatorEvent::meter(&[0.1, -0.1]).unwrap(),
            start,
            false,
        );
        let frames = run(&mut model, start, 0.0, 1.0);
        let frame = frames.last().unwrap();
        assert_eq!(frame.readout, Readout::Recording);
        assert!(frame.pose.opacity > 0.98 && frame.pose.level > 0.5);

        // A fast transcription: the job finishes as soon as it is submitted.
        model.handle(
            DictationIndicatorEvent::Submitted { job_id: 1 },
            at(start, 1.0),
            false,
        );
        model.handle(
            DictationIndicatorEvent::JobCompleted { job_id: 1 },
            at(start, 1.0),
            false,
        );
        run(&mut model, start, 1.0, 1.0 / 60.0);
        assert_eq!(
            model.readout,
            Readout::Done,
            "done shows with the pasted text"
        );
        run(&mut model, start, 1.0, 2.0);
        assert!(!model.active(), "settled out of sight");
    }

    /// The HUD leaves with the pasted text: a job that lands 84 ms after
    /// the release (a warm model's whole dictation) shows done at once and
    /// is mostly gone 200 ms after it lands, where a 200 ms processing floor
    /// held it fully shown until 216 ms after the paste.
    #[test]
    fn the_hud_leaves_with_the_pasted_text() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(DictationIndicatorEvent::Started, start, false);
        run(&mut model, start, 0.0, 1.0);
        model.handle(
            DictationIndicatorEvent::Submitted { job_id: 1 },
            at(start, 1.0),
            false,
        );
        run(&mut model, start, 1.0, 0.084);
        assert_eq!(model.readout, Readout::Transcribing);
        let pasted = 1.084;
        model.handle(
            DictationIndicatorEvent::JobCompleted { job_id: 1 },
            at(start, pasted),
            false,
        );
        let landed = model.step(at(start, pasted + 1.0 / 60.0), 1.0 / 60.0, false);
        assert_eq!(
            landed.readout,
            Readout::Done,
            "done the frame the text lands"
        );
        let after = run(&mut model, start, pasted + 2.0 / 60.0, 0.2);
        let opacity = after.last().unwrap().pose.opacity;
        assert!(
            opacity < 0.5,
            "mostly gone 200 ms after the paste: {opacity}"
        );
    }

    #[test]
    fn processing_that_ran_long_enough_finishes_at_once() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(DictationIndicatorEvent::Started, start, false);
        model.handle(
            DictationIndicatorEvent::Submitted { job_id: 1 },
            at(start, 0.5),
            false,
        );
        run(&mut model, start, 0.5, 0.5);
        model.handle(
            DictationIndicatorEvent::JobCompleted { job_id: 1 },
            at(start, 1.0),
            false,
        );
        run(&mut model, start, 1.0, 1.0 / 60.0);
        assert_eq!(model.readout, Readout::Done);
    }

    #[test]
    fn a_failure_turns_coral_and_a_cancel_just_fades() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(DictationIndicatorEvent::Started, start, false);
        run(&mut model, start, 0.0, 0.5);
        model.handle(
            DictationIndicatorEvent::Failed { message: None },
            at(start, 0.5),
            false,
        );
        let failed = run(&mut model, start, 0.5, 0.5);
        assert_eq!(failed.last().unwrap().readout, Readout::Failed);
        run(&mut model, start, 1.0, 1.5);
        assert!(!model.active());

        model.handle(DictationIndicatorEvent::Started, at(start, 3.0), false);
        run(&mut model, start, 3.0, 0.5);
        model.handle(DictationIndicatorEvent::Cancelled, at(start, 3.5), false);
        let cancelled = run(&mut model, start, 3.5, 1.5);
        assert!(
            cancelled
                .iter()
                .all(|frame| frame.readout != Readout::Failed)
        );
        assert!(cancelled.last().unwrap().pose.opacity < 0.002);
        assert!(!model.active());
    }

    #[test]
    fn pending_completion_cannot_replace_a_new_recording_phase() {
        let start = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), start);
        model.handle(DictationIndicatorEvent::Started, start, false);
        model.handle(
            DictationIndicatorEvent::Submitted { job_id: 1 },
            at(start, 0.2),
            false,
        );
        // Start a second recording while job 1 is still transcribing.
        model.handle(DictationIndicatorEvent::Started, at(start, 0.3), false);
        assert!(model.recording());
        assert_eq!(model.status(), Some("Recording"));

        // Job 1 completing must not replace the active recording with Done.
        model.handle(
            DictationIndicatorEvent::JobCompleted { job_id: 1 },
            at(start, 0.35),
            false,
        );
        run(&mut model, start, 0.35, 0.4);
        assert!(model.recording());
        assert_eq!(model.readout, Readout::Recording);

        // Discarding a new capture while an earlier job is still in flight
        // returns to Transcribing rather than hiding.
        model.handle(
            DictationIndicatorEvent::Submitted { job_id: 2 },
            at(start, 0.8),
            false,
        );
        model.handle(DictationIndicatorEvent::Started, at(start, 0.9), false);
        model.handle(DictationIndicatorEvent::Discarded, at(start, 1.0), false);
        assert!(!model.recording());
        assert_eq!(model.status(), Some("Transcribing"));
        model.handle(
            DictationIndicatorEvent::JobCancelled { job_id: 2 },
            at(start, 1.1),
            false,
        );
        assert_eq!(model.status(), None);
    }
}
