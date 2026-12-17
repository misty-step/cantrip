//! The dictation HUD's lifecycle and animation, the same on every OS: the
//! event vocabulary the listener reports, the phase and job bookkeeping, and
//! Dot scope's simulation. Each step yields the dots to draw; `rune_hud`
//! draws them with `rune_hud.wgsl` through a Rune overlay.
//!
//! Time is passed in, never read, so a recorded schedule replays exactly
//! (`rune_hud`'s frame captures).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::rune_hud::dot_scope::{self, Pose, Scope, Stage, Tuning};
use crate::rune_hud::hud_placement::Island;

/// The loudness before any meter arrives, dBFS.
const SILENT: f32 = -120.0;
/// How long done shows before the HUD collapses: a third into done's
/// 0.3 s wipe, so the collapse and the wipe end together. Done starts as
/// the job completes, so the HUD leaves with the pasted text rather than
/// holding a processing look after it.
const COMPLETED_VISIBLE_DURATION: Duration = Duration::from_millis(100);
/// How long the notch indicator holds its checkmark before folding back,
/// as long as a system confirmation stays up.
const EARS_COMPLETED_VISIBLE_DURATION: Duration = Duration::from_millis(700);
const FAILED_VISIBLE_DURATION: Duration = Duration::from_millis(600);

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
#[derive(Clone, Debug)]
pub enum DictationIndicatorEvent {
    Reset,
    /// HUD Lab's or a playground story's tuning.
    ConfigureDotScope(dot_scope::Tuning),
    /// HUD Lab: Dot scope follows a synthetic voice instead of the meter
    /// until the next `Reset`.
    DemoVoice,
    /// Whether the active dictation is currently held (finger down in Hold
    /// mode) rather than hands-free locked/toggle.
    Holding(bool),
    /// A known output at capture start colors the signal even on a held key.
    /// Only ListeningOutput below reveals a hands-free caption and menu.
    InitialOutput(ListeningOutput),
    /// The selected output of a hands-free keyboard take. Starts and switches
    /// arrive on the same channel as the clock and the end of that take.
    ListeningOutput(super::DictationFlavour),
    Started,
    Meter {
        average: f32,
        // Dot scope follows `average`; the window's meters read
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
        #[allow(dead_code)]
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
enum Work {
    Transcribing,
    Editing,
    Saving,
}

/// The HUD's explicit lifecycle state: active capture, pending jobs, minimum
/// processing dwell, and terminal outcomes live in one variant so illegal
/// combinations are unrepresentable.
#[derive(Debug, Eq, PartialEq)]
enum HudState {
    /// Idle and hidden; the scope may still be fading out its last look.
    Hidden,
    /// Actively capturing audio; earlier accepted jobs may still be running.
    Recording {
        jobs: BTreeMap<u64, PendingJob>,
        output: Option<ListeningOutput>,
        revealed_at: Option<Instant>,
        hovered: bool,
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
    // cannot change the step or the elapsed time of the current one.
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

/// The unlabelled signal and Elevate share Cantrip's three signature inks.
const SIGNATURE: [f32; 4] = [0., 0., 0., 1.];

struct OutputTransition {
    started: Instant,
    from: [f32; 4],
    to: [f32; 4],
}

/// Use elapsed time, including on a sleeping display or under Reduce Motion.
/// Hold the caption for 1.2 seconds and dissolve it over the final 300 ms.
fn reveal_alpha(revealed_at: Option<Instant>, now: Instant, reduce: bool) -> f32 {
    let Some(at) = revealed_at else { return 0. };
    let age = now.saturating_duration_since(at).as_secs_f32();
    if reduce {
        return f32::from(age < 1.5);
    }
    let fade = ((1.5 - age) / 0.3).clamp(0., 1.);
    fade * fade * (3. - 2. * fade)
}

/// The indicator displays a monotonic capture clock or the active job stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Readout {
    Recording(u64),
    HandsFree(u64, ListeningOutput),
    Transcribing,
    Editing,
    Saving,
    Done,
    Failed,
}

/// One Dot scope frame: the plate's pose and every dot's light.
#[derive(Clone, Debug, PartialEq)]
pub struct DotFrame {
    pub readout: Readout,
    pub no_audio: bool,
    pub work_seconds: u64,
    pub(crate) parts: [f32; 4],
    /// Listening weights in Audio, Raw, Clean, Elevate order.
    pub(crate) output_mix: [f32; 4],
    pub caption_alpha: f32,
    /// How far the listening strands have changed into the working texture.
    pub work_mix: f32,
    pub saving: bool,
    /// Time from the start of this take, continuous across stage changes.
    /// A negative time requests a stationary composition.
    pub flow_seconds: f32,
    /// How far the transcription trails have blended into the editing stream.
    pub edit_mix: f32,
    pub pose: Pose,
    pub tuning: Tuning,
    pub columns: usize,
    pub rows: usize,
    /// (brightness, freshness) per dot, row by row, as normalized u16s.
    pub dots: Vec<[u16; 2]>,
}

/// The middle of `rune_hud.wgsl`'s fade of dots near the field's edge
/// (1.4 to 4.6 pt in): a row or column nearer than this barely shows.
const FIELD_EDGE_FADE: f32 = 3.0;

/// How far in from the top and bottom the outermost row that shows sits.
fn field_edge(tuning: &Tuning) -> f32 {
    let outer = (tuning.height - (tuning.rows - 1.0) * tuning.spacing) / 2.0;
    if outer < FIELD_EDGE_FADE && tuning.rows > 2.0 {
        outer + tuning.spacing
    } else {
        outer
    }
}

/// The tuning that fills an island: the field as wide as the island less
/// its padding, recording and processing alike, at the same dot spacing.
/// The width snaps to whole columns, with the outer columns as far in from
/// the ends as the outermost rows that show are from the top and bottom,
/// so the island (which follows the field) is even all round. The notch
/// indicator's ears draw no field, so they leave the tuning alone.
fn fill_island(tuning: Tuning, island: Option<Island>) -> Tuning {
    let Some(island) = island.filter(|island| !island.ears) else {
        return tuning;
    };
    let pitch = tuning.spacing;
    let edge = field_edge(&tuning);
    let columns = tuning.columns_in(island.plate_width(), edge);
    let width = (columns - 1.0) * pitch + 2.0 * edge;
    Tuning {
        columns,
        width,
        processing_width: width,
        ..tuning
    }
}

/// The HUD's state: what the listener reported and Dot scope's simulation.
pub struct IndicatorModel {
    state: HudState,
    last_chunk: Instant,
    last_signal: Option<Instant>,
    no_audio: bool,
    started: Instant,
    output_mix: [f32; 4],
    output_transition: Option<OutputTransition>,
    caption_alpha: f32,
    hover_alpha: f32,
    work_mix: f32,
    saving: bool,
    work_seconds: u64,
    flow_seconds: f32,
    edit_mix: f32,
    readout: Readout,
    scope: Scope,
    stage: Stage,
    /// The tuning as set, before [`fill_island`].
    tuning: Tuning,
    /// The notch island the HUD sits in, if any.
    island: Option<Island>,
    /// The microphone's loudness, dBFS.
    loudness: f32,
    /// HUD Lab's synthetic voice and how far into it Dot scope is.
    demo_voice: Option<f32>,
    /// Whether the current recording is actively held (finger down, not locked).
    holding: bool,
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
            output_mix: SIGNATURE,
            output_transition: None,
            caption_alpha: 0.,
            hover_alpha: 0.,
            work_mix: 0.,
            saving: false,
            work_seconds: 0,
            flow_seconds: 0.,
            edit_mix: 0.,
            readout: Readout::Recording(0),
            scope: Scope::new(tuning),
            stage: Stage::Recording,
            tuning,
            island: None,
            loudness: SILENT,
            demo_voice: None,
            holding: false,
            active: false,
        }
    }

    /// Whether the HUD is actively recording and the user is holding the key
    /// (not locked/toggle).
    pub fn is_holding(&self) -> bool {
        self.holding && matches!(self.state, HudState::Recording { .. })
    }

    /// Whether the HUD is recording hands-free (locked from the HUD, a double
    /// tap, or `hex dictation start`): its hover control is Submit.
    pub fn is_hands_free(&self) -> bool {
        !self.holding && matches!(self.state, HudState::Recording { .. })
    }

    /// Passive pointer feedback never locks a take or changes keyboard focus.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn set_readout_hovered(&mut self, hovered: bool) -> bool {
        let HudState::Recording {
            hovered: current, ..
        } = &mut self.state
        else {
            return false;
        };
        std::mem::replace(current, hovered) != hovered
    }

    /// Whether this is HUD Lab's demo rather than a live dictation.
    pub fn is_demo(&self) -> bool {
        self.demo_voice.is_some()
    }

    /// Updates holding state immediately (for example when Lock is clicked on the HUD).
    pub fn set_holding(&mut self, holding: bool) {
        self.holding = holding;
    }

    /// Whether the HUD wants frames: from an event until a step finds it
    /// settled out of sight.
    pub fn active(&self) -> bool {
        self.active
    }

    /// Whether the HUD is recording a capture: the one phase whose only events
    /// are meters, so the only one a recovery re-ask may act on (#1793).
    #[cfg(any(target_os = "windows", test))]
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

    /// Dot scope's tuning, as set.
    #[cfg(target_os = "macos")]
    pub fn tuning(&self) -> Tuning {
        self.tuning
    }

    /// Spreads the field over `room` pt from its `hold` end, as the island
    /// spreads it across a notch, but at once and keeping every dot that
    /// stays ([`Scope::span`]): for a field whose room follows a moving edge.
    pub fn span(&mut self, room: f32, hold: dot_scope::Hold) {
        self.scope.span(room, hold);
    }

    /// The frame as it stands, without advancing.
    pub fn frame(&self) -> DotFrame {
        DotFrame {
            readout: self.readout,
            no_audio: self.no_audio && matches!(self.state, HudState::Recording { .. }),
            work_seconds: self.work_seconds,
            parts: [0.; 4],
            output_mix: self.output_mix,
            caption_alpha: self.caption_alpha,
            work_mix: self.work_mix,
            saving: self.saving,
            flow_seconds: self.flow_seconds,
            edit_mix: self.edit_mix,
            pose: self.scope.pose(),
            tuning: self.scope.tuning(),
            columns: self.scope.columns(),
            rows: self.scope.rows(),
            dots: self
                .scope
                .dots()
                .iter()
                .map(|value| value.map(|v| (v.clamp(0.0, 1.0) * 65535.0).round() as u16))
                .collect(),
        }
    }

    /// Spreads Dot scope's field across the notch island it now sits in.
    #[cfg(any(target_os = "macos", test))]
    pub fn set_island(&mut self, island: Option<Island>) {
        if self.island != island {
            self.island = island;
            self.scope.tune(fill_island(self.tuning, island));
        }
    }

    /// Newest visible text job and whether it is the only pending take.
    pub(crate) fn working_job(&self) -> Option<(u64, bool)> {
        let HudState::Working { jobs } = &self.state else {
            return None;
        };
        let (id, job) = jobs.last_key_value()?;
        (job.step != Work::Saving).then_some((*id, jobs.len() == 1))
    }

    pub fn handle(&mut self, event: DictationIndicatorEvent, now: Instant, reduce: bool) {
        if let DictationIndicatorEvent::Holding(holding) = event {
            self.holding = holding;
            if matches!(self.state, HudState::Recording { .. }) {
                self.active = true;
            }
            return;
        }
        self.active = true;
        match event {
            DictationIndicatorEvent::Holding(_) => unreachable!(),
            DictationIndicatorEvent::InitialOutput(mode) => {
                if matches!(self.state, HudState::Recording { output: None, .. }) {
                    self.output_mix = mode.weights();
                }
            }
            DictationIndicatorEvent::ListeningOutput(flavour) => {
                if let HudState::Recording {
                    output,
                    revealed_at,
                    ..
                } = &mut self.state
                {
                    let next = ListeningOutput::resolve(flavour);
                    let previous = output.replace(next);
                    if previous != Some(next) {
                        *revealed_at = Some(now);
                        if previous.is_none() || reduce {
                            self.output_mix = next.weights();
                            self.output_transition = None;
                        } else {
                            // Rapid switches begin from the last displayed mixture.
                            self.output_transition = Some(OutputTransition {
                                started: now,
                                from: self.output_mix,
                                to: next.weights(),
                            });
                        }
                    }
                }
            }
            DictationIndicatorEvent::Reset => {
                self.state = HudState::Hidden;
                self.loudness = SILENT;
                self.demo_voice = None;
                self.holding = false;
            }
            DictationIndicatorEvent::ConfigureDotScope(tuning) => {
                self.tuning = tuning;
                self.scope.tune(fill_island(tuning, self.island));
            }
            DictationIndicatorEvent::DemoVoice => {
                self.demo_voice = Some(0.0);
            }
            DictationIndicatorEvent::Started => {
                // HUD Lab and the playground send `DemoVoice` after this.
                self.demo_voice = None;
                let jobs = self.state.take_jobs();
                self.state = HudState::Recording {
                    jobs,
                    output: None,
                    revealed_at: None,
                    hovered: false,
                };
                self.started = now;
                self.output_mix = SIGNATURE;
                self.output_transition = None;
                self.last_chunk = now;
                self.last_signal = None;
                self.no_audio = false;
                self.caption_alpha = 0.;
                self.hover_alpha = 0.;
                self.work_mix = 0.;
                self.saving = false;
                self.edit_mix = 0.;
                self.loudness = SILENT;
                self.stage = Stage::Recording;
                self.scope.set_crisp_start(crate::labs::liquid_glass_hud());
                self.scope.restart(reduce);
            }
            DictationIndicatorEvent::Meter { average, .. } => {
                self.loudness = dot_scope::loudness(average);
                self.last_chunk = now;
                // Use DC-corrected RMS before the display's automatic gain.
                if average.is_finite() && average >= 0.000_5 {
                    self.last_signal = Some(now);
                    self.no_audio = false;
                }
            }
            DictationIndicatorEvent::Submitted { job_id }
            | DictationIndicatorEvent::AudioSubmitted { job_id } => {
                self.holding = false;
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
        self.holding = false;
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
            HudState::Recording {
                output,
                revealed_at,
                hovered,
                ..
            } => {
                self.stage = Stage::Recording;
                let elapsed = now.saturating_duration_since(self.started).as_secs();
                // A dead stream deserves prompt feedback. Give a speaker
                // more time to pause once we've heard actual input.
                let stalled =
                    now.saturating_duration_since(self.last_chunk) >= Duration::from_secs(2);
                let quiet = self.last_signal.map_or(elapsed >= 2, |last| {
                    now.saturating_duration_since(last) >= Duration::from_secs(6)
                });
                self.no_audio = self.demo_voice.is_none() && (stalled || quiet);
                self.readout = output.map_or(Readout::Recording(elapsed), |mode| {
                    Readout::HandsFree(elapsed, mode)
                });
                self.work_seconds = 0;
                self.hover_alpha = if reduce {
                    f32::from(hovered)
                } else {
                    (self.hover_alpha + if hovered { dt / 0.10 } else { -dt / 0.16 }).clamp(0., 1.)
                };
                self.caption_alpha = self.hover_alpha.max(reveal_alpha(revealed_at, now, reduce));
            }
            HudState::Working { .. } => {
                let Some(job) = self.state.current_job() else {
                    return;
                };
                self.stage = Stage::Processing;
                let age = now.saturating_duration_since(job.submitted);
                // Fade in the stage label over the last quarter
                // second. Brief jobs complete without a flash of text.
                self.caption_alpha = if reduce {
                    1.
                } else {
                    ((age.as_secs_f32() - 1.75) / 0.25).clamp(0., 1.)
                };
                self.work_seconds = age.as_secs();
                self.work_mix = if reduce {
                    1.
                } else {
                    (age.as_secs_f32() / 0.46).min(1.)
                };
                self.saving = job.step == Work::Saving;
                let editing = f32::from(job.step == Work::Editing);
                if reduce {
                    self.edit_mix = editing;
                } else {
                    self.edit_mix += (editing - self.edit_mix) * (1. - (-dt / 0.14).exp());
                }
                self.readout = match job.step {
                    Work::Editing => Readout::Editing,
                    Work::Transcribing => Readout::Transcribing,
                    Work::Saving => Readout::Saving,
                };
            }
            HudState::Completed { .. } => {
                self.stage = Stage::Done;
                self.readout = Readout::Done;
            }
            HudState::Failed { .. } => {
                self.stage = Stage::Failed;
                self.readout = Readout::Failed;
            }
            HudState::Hidden => {}
        }
    }

    /// Advances `dt` seconds to `now` and returns what to draw. Once
    /// everything has settled out of sight, [`Self::active`] turns false.
    pub fn step(&mut self, now: Instant, dt: f32, reduce: bool) -> DotFrame {
        self.step_with_start(now, dt, reduce, false)
    }

    /// Advances `dt` seconds to `now`; a recording starts crisp when
    /// `crisp_start` is true (Labs › Liquid Glass HUD on macOS), and as
    /// stock otherwise.
    pub fn step_with_start(
        &mut self,
        now: Instant,
        dt: f32,
        reduce: bool,
        crisp_start: bool,
    ) -> DotFrame {
        self.scope.set_crisp_start(crisp_start);
        let dt = dt.clamp(1.0 / 240.0, 1.0 / 20.0);
        let ears = self.island.is_some_and(|island| island.ears);
        let completed_duration = if ears {
            EARS_COMPLETED_VISIBLE_DURATION
        } else {
            COMPLETED_VISIBLE_DURATION
        };
        match self.state {
            HudState::Completed { started }
                if now.saturating_duration_since(started) >= completed_duration =>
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
        self.advance_readout(now, dt, reduce);
        // Keep the blend running across release, independent of frame rate.
        if let Some(change) = &self.output_transition {
            let t = now.saturating_duration_since(change.started).as_secs_f32() / (17. / 60.);
            if reduce || t >= 1. {
                self.output_mix = change.to;
                self.output_transition = None;
            } else {
                let ease = t * t * (3. - 2. * t);
                self.output_mix =
                    std::array::from_fn(|i| change.from[i] * (1. - ease) + change.to[i] * ease);
            }
        }
        // The monotonic clock in the readout continues under Reduce Motion.
        // Only the streams are held still.
        self.flow_seconds = if reduce {
            -1.
        } else {
            now.saturating_duration_since(self.started).as_secs_f32()
        };
        let loudness = match &mut self.demo_voice {
            Some(time) => {
                *time += dt;
                dot_scope::demo_loudness(*time)
            }
            None => self.loudness,
        };
        self.scope.advance(
            dt,
            dot_scope::Frame {
                stage: self.stage,
                visible,
                loudness,
                reduce_motion: reduce,
            },
        );
        self.active = visible || !self.scope.settled();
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
        m.handle(E::Holding(true), now, false);
        m.handle(E::InitialOutput(ListeningOutput::Clean), now, false);
        let held = m.step(now, 0.016, false);
        assert_eq!(held.output_mix, [0., 0., 1., 0.]);
        assert_eq!(held.readout, Readout::Recording(0));
        assert_eq!(held.caption_alpha, 0.);
        assert!(!m.is_hands_free());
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
        assert_eq!(m.step(start, 0.016, false).output_mix, [1., 0., 0., 0.]);
        m.handle(E::ListeningOutput(Raw), at(100), false);
        let middle = m.step(at(242), 0.016, false).output_mix;
        assert!((middle[0] - 0.5).abs() < 0.01 && (middle[1] - 0.5).abs() < 0.01);
        m.handle(E::ListeningOutput(Clean), at(242), false);
        assert_eq!(m.step(at(242), 0.016, false).output_mix, middle);
        m.handle(E::Submitted { job_id: 1 }, at(243), false);
        let mix = m.step(at(360), 0.016, false).output_mix;
        assert!(mix[0] > 0. && mix[1] > 0. && mix[2] > 0.);
        assert!((mix.iter().sum::<f32>() - 1.).abs() < 0.001);
        m.handle(E::Processing { job_id: 1 }, at(600), false);
        assert_eq!(m.step(at(650), 0.016, false).output_mix, [0., 0., 1., 0.]);
        m.handle(E::JobCompleted { job_id: 1 }, at(700), false);
        assert_eq!(m.step(at(750), 0.016, false).output_mix, [0., 0., 1., 0.]);
        m.handle(E::Started, at(760), false);
        assert_eq!(m.step(at(765), 0.016, false).output_mix, SIGNATURE);
        m.handle(E::ListeningOutput(Audio), at(770), true);
        m.handle(E::ListeningOutput(Raw), at(780), true);
        assert_eq!(m.step(at(780), 0.016, true).output_mix, [0., 1., 0., 0.]);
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
                assert_eq!(f.readout, Readout::HandsFree(sec, ListeningOutput::Audio));
            }
            m.handle(E::Submitted { job_id: 1 }, time(13), reduce);
            assert!(!m.step(time(13), 0.016, reduce).no_audio);
            m.handle(E::Started, time(14), reduce);
            assert!(!m.step(time(14), 0.016, reduce).no_audio);
        }
    }

    #[test]
    fn the_caption_expires_without_restart_and_hover_never_resets_the_clock() {
        use super::super::DictationFlavour::{Audio, Clean};
        use DictationIndicatorEvent as E;
        for reduce in [false, true] {
            let start = Instant::now();
            let at = |ms| start + Duration::from_millis(ms);
            let mut m = IndicatorModel::new(Tuning::default(), start);
            m.handle(E::Started, start, reduce);
            m.handle(E::ListeningOutput(Audio), start, reduce);
            assert_eq!(m.step(at(1100), 0.016, reduce).caption_alpha, 1.);
            m.handle(E::ListeningOutput(Audio), at(1200), reduce);
            let fading = m.step(at(1350), 0.016, reduce);
            let expected = if reduce { 1. } else { 0.5 };
            assert!((fading.caption_alpha - expected).abs() < 0.001);
            assert_eq!(m.step(at(1500), 0.016, reduce).caption_alpha, 0.);
            let late = at(2_700_000);
            assert_eq!(m.step(late, 0.016, reduce).caption_alpha, 0.);
            m.handle(E::ListeningOutput(Clean), late, reduce);
            let frame = m.step(late, 0.016, reduce);
            assert_eq!(frame.caption_alpha, 1.);
            assert_eq!(
                frame.readout,
                Readout::HandsFree(2700, ListeningOutput::Clean)
            );
            assert_eq!(m.step(at(2_702_000), 0.016, reduce).caption_alpha, 0.);
            assert!(m.set_readout_hovered(true));
            for _ in 0..10 {
                m.step(at(2_704_000), 0.016, reduce);
            }
            assert_eq!(m.frame().caption_alpha, 1.);
            assert_eq!(
                m.frame().readout,
                Readout::HandsFree(2704, ListeningOutput::Clean)
            );
            m.handle(E::Started, at(2_705_000), reduce);
            assert_eq!(m.step(at(2_705_000), 0.016, reduce).caption_alpha, 0.);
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
        assert!(save.saving);
        assert_eq!(save.work_seconds, 0);
        m.handle(E::JobCompleted { job_id: 1 }, now, true);
        let save = m.step(now + Duration::from_secs(6), 0.016, true);
        assert_eq!(save.readout, Readout::Saving);
        assert_eq!(save.work_seconds, 6);
    }

    #[test]
    fn completion_keeps_the_last_weave_until_the_light_has_gathered() {
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, false);
        m.handle(E::Submitted { job_id: 1 }, start, false);
        let half = m.step(start + Duration::from_millis(230), 0.016, false);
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
    fn clock_follows_actual_capture_time_and_an_older_edit_never_masks_recording() {
        use DictationIndicatorEvent as E;
        let start = Instant::now();
        let mut m = IndicatorModel::new(Tuning::default(), start);
        m.handle(E::Started, start, true);
        let now = start + Duration::from_secs(6_202);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Recording(6_202));
        m.handle(E::Submitted { job_id: 1 }, now, true);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Transcribing);
        let now = now + Duration::from_secs(8);
        m.handle(E::Processing { job_id: 1 }, now, true);
        assert_eq!(m.status(), Some("Processing"));
        let editing = m.step(now, 0.016, true);
        assert_eq!(editing.readout, Readout::Editing);
        assert_eq!(editing.work_seconds, 8);
        m.handle(E::Started, now, true);
        assert_eq!(m.step(now, 0.016, true).readout, Readout::Recording(0));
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

    #[test]
    fn an_island_spreads_the_field_across_it_at_the_same_spacing() {
        let tuning = Tuning::default();
        assert_eq!(fill_island(tuning, None), tuning);
        let island = Island {
            notch: [185.0, 32.0],
            bar: 0.0,
            width: 241.0,
            top: -64.0,
            ears: false,
        };
        let filled = fill_island(tuning, Some(island)).clamped();
        assert_eq!((filled.columns, filled.rows), (84.0, tuning.rows));
        assert_eq!(filled.width, filled.processing_width);
        // The outer columns sit as far in from the ends as the outermost
        // rows that show from the top and bottom (the faint outer row
        // doesn't), within the island less its padding.
        let side = (filled.width - (filled.columns - 1.0) * filled.spacing) / 2.0;
        assert!((side - field_edge(&filled)).abs() < 1e-3);
        assert!((field_edge(&filled) - 5.2).abs() < 1e-3);
        assert!(
            filled.width <= island.plate_width()
                && island.plate_width() - filled.width < filled.spacing
        );
    }

    #[test]
    fn meter_helper_reports_rms_and_peak() {
        let Some(DictationIndicatorEvent::Meter { average, peak }) =
            DictationIndicatorEvent::meter(&[-0.5, 0.5])
        else {
            panic!("expected meter event");
        };
        assert!((average - 0.5).abs() < f32::EPSILON);
        assert!((peak - 0.5).abs() < f32::EPSILON);
        assert!(DictationIndicatorEvent::meter(&[]).is_none());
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

    fn lit(frame: &DotFrame) -> u32 {
        frame.dots.iter().map(|[power, _]| u32::from(*power)).sum()
    }

    /// A hot Linux microphone speaks near −18 dBFS RMS, which a fixed gain
    /// pins at full, so the HUD sat still: the auto level keeps it moving.
    #[test]
    fn a_hot_microphone_still_moves_the_scope() {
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
                levels.push(model.scope.level());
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
        model.handle(DictationIndicatorEvent::DemoVoice, start, false);
        let frames = run(&mut model, start, 0.0, 1.0);
        let frame = frames.last().unwrap();
        assert_eq!(frame.dots.len(), frame.columns * frame.rows);
        assert!(frame.dots.iter().any(|[power, _]| *power > 30_000));
        assert!(frame.pose.opacity > 0.98 && frame.pose.cool < 0.01);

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
        assert_eq!(model.stage, Stage::Done, "done shows with the pasted text");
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
        assert_eq!(model.stage, Stage::Processing);
        let pasted = 1.084;
        model.handle(
            DictationIndicatorEvent::JobCompleted { job_id: 1 },
            at(start, pasted),
            false,
        );
        let landed = model.step(at(start, pasted + 1.0 / 60.0), 1.0 / 60.0, false);
        assert_eq!(landed.pose.done, 1.0, "done the frame the text lands");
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
        assert_eq!(model.stage, Stage::Done);
    }

    #[test]
    fn the_notch_indicator_holds_done_for_its_checkmark() {
        // How shown the HUD is `seconds` after done begins.
        let shown_after = |island: Option<Island>, seconds: f32| {
            let start = Instant::now();
            let mut model = IndicatorModel::new(Tuning::default(), start);
            model.set_island(island);
            model.handle(DictationIndicatorEvent::Started, start, false);
            run(&mut model, start, 0.0, 0.5);
            for event in [
                DictationIndicatorEvent::Submitted { job_id: 1 },
                DictationIndicatorEvent::JobCompleted { job_id: 1 },
            ] {
                model.handle(event, at(start, 0.5), false);
            }
            let frames = run(&mut model, start, 0.5, seconds);
            let pose = frames.last().unwrap().pose;
            assert_eq!(pose.done, 1.0);
            pose.opacity
        };
        let ears = Island {
            notch: [185.0, 32.0],
            bar: 34.0,
            width: 253.0,
            top: -64.0,
            ears: true,
        };
        assert!(
            shown_after(Some(ears), 0.6) > 0.95,
            "the checkmark stays up"
        );
        assert!(
            shown_after(Some(ears), 1.3) < 0.05,
            "then the ears fold back"
        );
        assert!(
            shown_after(None, 0.6) < 0.05,
            "Dot scope still collapses at once"
        );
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
        assert!(failed.last().unwrap().pose.fail > 0.9);
        run(&mut model, start, 1.0, 1.5);
        assert!(!model.active());

        model.handle(DictationIndicatorEvent::Started, at(start, 3.0), false);
        run(&mut model, start, 3.0, 0.5);
        model.handle(DictationIndicatorEvent::Cancelled, at(start, 3.5), false);
        let cancelled = run(&mut model, start, 3.5, 1.5);
        assert!(cancelled.iter().all(|frame| frame.pose.fail < 0.01));
        assert!(lit(cancelled.last().unwrap()) == 0 || !model.active());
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
        assert_eq!(model.stage, Stage::Recording);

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
