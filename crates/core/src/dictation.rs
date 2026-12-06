//! Capture to a durable tape, recognize bounded windows and deliver once.
use crate::chunker::{self, AcceptedChunk, Tape};
mod preview;
mod recognition;

use crate::delivery::{self, CaptureContext, Captured, ClaimWatch, Outcome, CAPTURE_DEADLINE};
use crate::guards::check_transcript;
use crate::offline;
use crate::ports::{
    Clipboard, Desktop, LocalRecognizer, MicError, Recorder, Recording, SecretStore,
};
use crate::speech::Provider;
use crate::speech::{Mode, OpenRouter, SpeechError, REWRITE_TIMEOUT};
use crate::staging::DictationItem;
use crate::staging::{DictationState, Staging};
use crate::surface::{Hud, HudNote};
use std::fs::File;
use std::io;

use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// HUD fix when the secret store cannot be read (never treated as "no key").
pub const FIX_KEY_UNREADABLE: &str =
    "Cantrip could not read the OpenRouter key. Check the system keyring";
/// HUD fix when OpenRouter returned an error.
pub const FIX_SERVICE_FAILED: &str = "Speech service failed. Retry from the menu";
/// HUD fix when OpenRouter returned no words.
pub const FIX_NO_WORDS: &str = "No words recognized. Retry from the menu";
/// HUD after a successful Retry (copied, never pasted).
pub const RETRY_COPIED: &str = "Copied recovered dictation";

/// Mechanisms one dictation controller needs.
#[derive(Clone)]
pub struct DictationDeps {
    pub recorder: Arc<dyn Recorder>,
    pub desktop: Arc<dyn Desktop>,
    pub clipboard: Arc<dyn Clipboard>,
    pub secrets: Arc<dyn SecretStore>,
    pub local: Arc<dyn LocalRecognizer>,
    pub openrouter: OpenRouter,
    pub staging: Staging,
    /// Called (from any thread) whenever the observable state changes, so the
    /// UI can repaint.
    pub notify: Arc<dyn Fn() + Send + Sync>,
}

/// Per-take choices, read from Settings when the take starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakeConfig {
    pub settings: crate::settings::Settings,
    pub mode: Mode,
    pub post_processing: bool,
    pub vocabulary: Vec<String>,
    pub microphone: Option<String>,
}

/// A finished take's record for evidence and logs (no text).
#[derive(Clone, Debug, PartialEq)]
pub struct TakeReport {
    pub models: Vec<String>,
    pub outcome: String,
    pub transcribe_ms: Option<u64>,
    pub rewrite_ms: Option<u64>,
    pub total_ms: u64,
    pub chars: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct ReadinessReport {
    pub checking: bool,
    pub backends: Vec<BackendStatus>,
    pub rewrite_model: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BackendStatus {
    pub provider: String,
    pub model: String,
    pub configured: bool,
    pub ready: bool,
}
impl ReadinessReport {
    pub fn armed(&self) -> impl Iterator<Item = &BackendStatus> {
        self.backends.iter().filter(|s| s.ready)
    }
}
enum Phase {
    Checking,
    Idle,
    Starting { stop_requested: bool },
    Recording(Box<dyn Recording>),
    Processing,
}

struct Take {
    readiness: Option<ReadinessReport>,
    id: String,
    cfg: TakeConfig,
    target: Option<mpsc::Receiver<CaptureContext>>,
    lease: Option<File>,
    started: Instant,
}

struct Inner {
    setup_requested: bool,
    readiness: ReadinessReport,
    probe_generation: u64,
    phase: Phase,
    take: Option<Take>,
    generation: u64,
    partial: Option<String>,
    hud: Hud,
    hud_since: Instant,
    claim: ClaimWatch,
    last_text: Option<String>,
    last_report: Option<TakeReport>,
}

impl Inner {
    fn set_hud(&mut self, hud: Hud) {
        self.hud = hud;
        self.hud_since = Instant::now();
        self.claim = ClaimWatch::new(None);
    }
}

#[derive(Clone)]
pub struct Dictation {
    deps: DictationDeps,
    inner: Arc<Mutex<Inner>>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

impl Dictation {
    pub fn new(deps: DictationDeps) -> Self {
        let hud = deps
            .staging
            .recoverable_dictations()
            .first()
            .map(|item| Hud::LoudError {
                reason: match &item.state {
                    DictationState::Interrupted => "Recording interrupted".into(),
                    DictationState::Failed { reason } => reason.clone(),
                    _ => "Dictation not delivered".into(),
                },
                take_id: item.id.clone(),
            })
            .unwrap_or(Hud::Hidden);
        Self {
            deps,
            inner: Arc::new(Mutex::new(Inner {
                setup_requested: false,
                readiness: Default::default(),
                probe_generation: 0,
                phase: Phase::Idle,
                take: None,
                generation: 0,
                partial: None,
                hud,
                hud_since: Instant::now(),
                claim: ClaimWatch::new(None),
                last_text: None,
                last_report: None,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn notify(&self) {
        (self.deps.notify)()
    }
    pub fn busy(&self) -> bool {
        !matches!(self.lock().phase, Phase::Idle)
    }
    pub fn checking(&self) -> bool {
        matches!(self.lock().phase, Phase::Checking)
    }
    pub fn recording(&self) -> bool {
        matches!(
            self.lock().phase,
            Phase::Recording(_) | Phase::Starting { .. }
        )
    }

    pub fn probe(&self, settings: &crate::settings::Settings) -> ReadinessReport {
        let probe_generation = {
            let mut g = self.lock();
            g.probe_generation += 1;
            g.readiness.checking = true;
            g.probe_generation
        };
        self.notify();
        let mut providers = Provider::ALL;
        providers.sort_by_key(|p| Some(*p) != settings.transcription_provider.cloud());
        let (mut backends, rewrite_model) = std::thread::scope(|scope| {
            let rewrite = scope.spawn(|| {
                self.deps
                    .secrets
                    .provider_key(Provider::OpenRouter)
                    .ok()
                    .flatten()
                    .filter(|k| !k.trim().is_empty())
                    .and_then(|key| {
                        self.deps.openrouter.ready_model(
                            Provider::OpenRouter,
                            &key,
                            &settings.post_processing_model,
                            false,
                        )
                    })
            });
            let backends: Vec<_> = providers
                .map(|provider| {
                    scope.spawn(move || {
                        let key = self
                            .deps
                            .secrets
                            .provider_key(provider)
                            .ok()
                            .flatten()
                            .filter(|k| !k.trim().is_empty());
                        let selected = provider.model(&settings.transcription_model);
                        let model = key.as_ref().and_then(|k| {
                            self.deps
                                .openrouter
                                .ready_model(provider, k, selected, true)
                        });
                        BackendStatus {
                            provider: provider.name().into(),
                            model: model.clone().unwrap_or_else(|| selected.into()),
                            configured: key.is_some(),
                            ready: model.is_some(),
                        }
                    })
                })
                .into_iter()
                .map(|t| t.join().unwrap())
                .collect();
            (backends, rewrite.join().unwrap())
        });
        let ready = self.deps.local.preflight();
        let local = BackendStatus {
            provider: "local".into(),
            model: self.deps.local.model_name().into(),
            configured: ready,
            ready,
        };
        if settings.transcription_provider == crate::settings::TranscriptionProvider::Local {
            backends.insert(0, local)
        } else {
            backends.push(local)
        }
        let report = ReadinessReport {
            checking: false,
            backends,
            rewrite_model,
        };
        {
            let mut g = self.lock();
            if g.probe_generation == probe_generation {
                g.readiness = report.clone();
            }
        }
        self.notify();
        report
    }
    pub fn request_local_permission(&self) {
        self.deps.local.request_permission()
    }
    pub fn readiness(&self) -> ReadinessReport {
        self.lock().readiness.clone()
    }
    pub fn take_setup_request(&self) -> bool {
        std::mem::take(&mut self.lock().setup_requested)
    }
    pub fn start(&self, cfg: TakeConfig) {
        self.begin(cfg, false)
    }
    pub fn start_async(&self, cfg: TakeConfig) {
        self.begin(cfg, true)
    }
    fn begin(&self, cfg: TakeConfig, background: bool) {
        let mut g = self.lock();
        if !matches!(g.phase, Phase::Idle) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let desktop = self.deps.desktop.clone();
        std::thread::spawn(move || {
            let _ = tx.send(delivery::capture_with_deadline(desktop, CAPTURE_DEADLINE));
        });
        g.phase = Phase::Checking;
        g.generation += 1;
        let generation = g.generation;
        g.set_hud(Hud::Notice("Checking speech engines…".into()));
        drop(g);
        self.notify();
        let controller = self.clone();
        let arm = move || controller.arm(cfg, generation, rx);
        if background {
            std::thread::spawn(arm);
        } else {
            arm();
        }
    }
    fn arm(&self, cfg: TakeConfig, generation: u64, rx: mpsc::Receiver<CaptureContext>) {
        let now = unix_now();
        let id = Staging::dictation_id(now);
        let report = self.probe(&cfg.settings);
        let mut g = self.lock();
        if g.generation != generation || !matches!(g.phase, Phase::Checking) {
            return;
        }
        if report.armed().next().is_none() {
            g.phase = Phase::Idle;
            g.setup_requested = true;
            g.set_hud(Hud::Hidden);
            drop(g);
            self.notify();
            return;
        }
        g.phase = Phase::Starting {
            stop_requested: false,
        };
        g.set_hud(Hud::Listening);
        g.partial = None;
        g.take = Some(Take {
            readiness: Some(report),
            id: id.clone(),
            cfg: cfg.clone(),
            target: Some(rx),
            lease: None,
            started: Instant::now(),
        });
        drop(g);
        self.notify();
        let Ok((_, path, lease)) = self.deps.staging.create_leased(&id, now) else {
            let mut g = self.lock();
            if g.generation == generation {
                g.take = None;
                g.phase = Phase::Idle;
                g.set_hud(Hud::Notice(
                    "Cannot record: private storage unavailable".into(),
                ));
            }
            drop(g);
            self.notify();
            return;
        };
        if self.lock().generation != generation {
            let _ = self
                .deps
                .staging
                .set_dictation_state(&id, DictationState::Cancelled);
            return;
        }
        let started = self.deps.recorder.start(cfg.microphone.as_deref(), &path);
        let mut g = self.lock();
        if g.generation != generation {
            drop(g);
            if let Ok(rec) = started {
                rec.cancel()
            }
            let _ = self
                .deps
                .staging
                .set_dictation_state(&id, DictationState::Cancelled);
            return;
        }
        let stop_requested = matches!(
            g.phase,
            Phase::Starting {
                stop_requested: true
            }
        );
        match started {
            Ok(rec) => {
                let signal = rec.signal();
                g.take.as_mut().unwrap().lease = Some(lease);
                g.phase = Phase::Recording(rec);
                drop(g);
                if signal.is_some() {
                    self.monitor(generation, id)
                }
                if stop_requested {
                    self.stop()
                }
            }
            Err(err) => {
                let hud = match err {
                    MicError::Blocked => Hud::MicrophoneBlocked,
                    MicError::Unavailable(_) => Hud::LoudError {
                        reason: "Microphone unavailable".into(),
                        take_id: id.clone(),
                    },
                };
                let _ = self.deps.staging.set_dictation_state(
                    &id,
                    DictationState::Failed {
                        reason: "Microphone unavailable".into(),
                    },
                );
                g.phase = Phase::Idle;
                g.take = None;
                g.set_hud(hud);
                drop(g)
            }
        }
        self.notify();
    }

    fn monitor(&self, generation: u64, id: String) {
        let controller = self.clone();
        std::thread::spawn(move || {
            let mut marked = false;
            loop {
                let g = controller.lock();
                if g.generation != generation {
                    return;
                }
                let Phase::Recording(rec) = &g.phase else {
                    return;
                };
                let signal = rec.signal().unwrap();
                let mut input = signal.lock().unwrap();
                input.warned |= input.dead();
                let warned = input.warned;
                drop(input);
                if warned && !marked {
                    marked = controller.deps.staging.mark_incident(&id).is_ok()
                }
                drop(g);
                controller.notify();
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        self.start_previews(generation);
    }

    pub fn stop(&self) {
        let mut g = self.lock();
        if matches!(g.phase, Phase::Checking) {
            g.generation += 1;
            g.phase = Phase::Idle;
            g.set_hud(Hud::Hidden);
            drop(g);
            self.notify();
            return;
        }
        if let Phase::Starting { stop_requested } = &mut g.phase {
            *stop_requested = true;
            return;
        }
        if !matches!(g.phase, Phase::Recording(_)) {
            return;
        }
        let Phase::Recording(rec) = std::mem::replace(&mut g.phase, Phase::Processing) else {
            unreachable!()
        };
        let worker = Worker {
            controller: self.clone(),
            generation: g.generation,
        };
        let take = g.take.as_mut().unwrap();
        let id = take.id.clone();
        let cfg = take.cfg.clone();
        let target = take.target.take();
        let lease = take.lease.take().unwrap();
        g.set_hud(Hud::Transcribing);
        drop(g);
        self.notify();
        std::thread::spawn(move || {
            let signal = rec.signal();
            if let Some(input) = &signal {
                let mut input = input.lock().unwrap();
                input.warned |= input.dead();
            }
            let stopped = rec.stop();
            let result = (|| {
                // Finalization is the last writer of PCM. Once finished, the
                // controller owns the lease so Escape can release it even if
                // an old HTTP reply never arrives.
                let mut g = worker.current()?;
                g.take.as_mut().unwrap().lease = Some(lease);
                crate::wav::repair_tape(&worker.staging().dictation_audio(&id))
                    .map_err(|_| "Cannot finalize tape")?;
                drop(g);
                stopped.map_err(|_| "Recording failed".to_string())?;
                if signal.is_some_and(|s| {
                    let s = s.lock().unwrap();
                    s.warned
                }) {
                    worker.update(|| worker.staging().mark_incident(&id))?;
                }
                worker.produce(&id, &cfg, None)
            })();
            let ctx = target
                .and_then(|rx| rx.recv_timeout(Duration::from_secs(1)).ok())
                .unwrap_or(CaptureContext {
                    captured: Captured::Uncertain,
                    epoch: 0,
                });
            worker.finish(id, result, Destination::Target(ctx));
        });
    }

    pub fn cancel(&self) {
        let mut g = self.lock();
        if matches!(g.phase, Phase::Checking) {
            g.generation += 1;
            g.phase = Phase::Idle;
            g.set_hud(Hud::Hidden);
            drop(g);
            self.notify();
            return;
        }
        let Some(take) = g.take.take() else { return };
        g.generation += 1;
        let old = std::mem::replace(&mut g.phase, Phase::Idle);
        g.set_hud(Hud::Hidden);
        let _ = self
            .deps
            .staging
            .set_dictation_state(&take.id, DictationState::Cancelled);
        drop(g);
        self.notify();
        if let Phase::Recording(rec) = old {
            rec.cancel()
        }
    }

    pub fn hud(&self) -> Hud {
        let mut g = self.lock();
        if let Phase::Recording(rec) = &g.phase {
            if let Some(signal) = rec.signal() {
                let mic = rec.microphone().to_owned();
                let signal = signal.lock().unwrap();
                if signal.dead() {
                    return Hud::DeadMicAlarm { reason: mic };
                }
                return Hud::LiveInput {
                    model: g
                        .take
                        .as_ref()
                        .and_then(|t| t.readiness.as_ref())
                        .and_then(|r| r.armed().next())
                        .map(|b| b.model.clone())
                        .unwrap_or_default(),
                    waveform: signal.waveform,
                    microphone: mic,
                    partial_text: g.partial.clone(),
                };
            }
        }
        if g.hud.claim().is_some() && !g.claim.check(self.deps.clipboard.as_ref()) {
            g.hud.drop_claim()
        }
        if g.hud
            .dwell_ms()
            .is_some_and(|d| g.hud_since.elapsed() >= Duration::from_millis(d))
        {
            g.hud = Hud::Hidden
        }
        g.hud.clone()
    }
    pub fn level(&self) -> f32 {
        match &self.lock().phase {
            Phase::Recording(r) => r.level(),
            _ => 0.0,
        }
    }
    pub fn last_text(&self) -> Option<String> {
        self.lock().last_text.clone()
    }
    pub fn copy_last(&self) -> bool {
        self.last_text()
            .is_some_and(|s| self.deps.clipboard.write_text(&s, true).is_ok())
    }
    pub fn last_report(&self) -> Option<TakeReport> {
        self.lock().last_report.clone()
    }
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        while self.busy() {
            if start.elapsed() >= timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5))
        }
        true
    }
    pub fn list_takes(&self) -> Vec<DictationItem> {
        self.deps.staging.list_takes()
    }
    pub fn delete_take(&self, id: &str) -> io::Result<()> {
        self.deps.staging.delete_take(id)?;
        let mut g = self.lock();
        if matches!(&g.hud,Hud::LoudError{take_id,..} if take_id==id) {
            g.set_hud(Hud::Hidden)
        }
        drop(g);
        self.notify();
        Ok(())
    }
    pub fn discard(&self, id: &str) {
        let _ = self.delete_take(id);
    }
    pub fn copy_take(&self, id: &str) -> bool {
        self.deps
            .staging
            .dictation(id)
            .and_then(|d| {
                d.final_text.or_else(|| {
                    (matches!(
                        d.state,
                        DictationState::Delivered | DictationState::NotDelivered
                    ) && !d.chunks.is_empty())
                    .then(|| chunker::stitch_chunks(&d.chunks))
                })
            })
            .is_some_and(|text| self.deps.clipboard.write_text(&text, true).is_ok())
    }
    pub fn retry(&self, id: &str, cfg: TakeConfig) {
        let _ = self.retry_with(id, cfg, None, Destination::Clipboard);
    }
    pub fn retranscribe_take(
        &self,
        id: &str,
        provider_override: Option<Provider>,
    ) -> io::Result<()> {
        self.retry_raw(id, provider_override, Destination::Clipboard)
    }
    pub fn retranscribe_to(
        &self,
        id: &str,
        provider: Option<Provider>,
        output: Box<dyn io::Write + Send>,
    ) -> io::Result<()> {
        self.retry_raw(id, provider, Destination::Output(output))
    }
    pub fn retranscribe_configured(
        &self,
        id: &str,
        settings: crate::settings::Settings,
        provider: Option<Provider>,
        output: Box<dyn io::Write + Send>,
    ) -> io::Result<()> {
        let cfg = TakeConfig {
            mode: settings.mode,
            post_processing: settings.post_processing,
            vocabulary: settings.vocabulary.clone(),
            microphone: None,
            settings,
        };
        self.retry_with(id, cfg, provider, Destination::Output(output))
    }
    fn retry_raw(
        &self,
        id: &str,
        provider_override: Option<Provider>,
        destination: Destination,
    ) -> io::Result<()> {
        self.retry_with(
            id,
            TakeConfig {
                settings: Default::default(),
                mode: Mode::Raw,
                post_processing: false,
                vocabulary: vec![],
                microphone: None,
            },
            provider_override,
            destination,
        )
    }
    fn retry_with(
        &self,
        id: &str,
        cfg: TakeConfig,
        provider: Option<Provider>,
        destination: Destination,
    ) -> io::Result<()> {
        let mut g = self.lock();
        if !matches!(g.phase, Phase::Idle) {
            return Err(io::Error::other("Dictation busy"));
        }
        let lease = self.deps.staging.lock_take(id)?;
        if self.deps.staging.dictation(id).is_none() {
            return Err(io::Error::other("Take unavailable"));
        }
        let id = id.to_owned();
        g.generation += 1;
        let worker = Worker {
            controller: self.clone(),
            generation: g.generation,
        };
        g.take = Some(Take {
            readiness: None,
            id: id.clone(),
            cfg: cfg.clone(),
            target: None,
            lease: Some(lease),
            started: Instant::now(),
        });
        g.phase = Phase::Processing;
        g.set_hud(Hud::Transcribing);
        drop(g);
        self.notify();
        std::thread::spawn(move || {
            let result = worker.produce(&id, &cfg, provider);
            worker.finish(id, result, destination);
        });
        Ok(())
    }
}

enum Destination {
    Target(CaptureContext),
    Clipboard,
    Output(Box<dyn io::Write + Send>),
}

struct Produced {
    models: Vec<String>,
    text: String,
    note: Option<HudNote>,
    transcribe_ms: u64,
    rewrite_ms: Option<u64>,
}

struct Worker {
    controller: Dictation,
    generation: u64,
}

impl Worker {
    fn staging(&self) -> &Staging {
        &self.controller.deps.staging
    }
    fn current(&self) -> Result<std::sync::MutexGuard<'_, Inner>, String> {
        let g = self.controller.lock();
        if g.generation != self.generation {
            return Err("Cancelled".into());
        }
        Ok(g)
    }
    fn update<T>(&self, change: impl FnOnce() -> io::Result<T>) -> Result<T, String> {
        let _guard = self.current()?;
        change().map_err(|_| "Cannot save take progress".into())
    }
    fn show(&self, hud: Hud) -> Result<(), String> {
        self.current()?.set_hud(hud);
        self.controller.notify();
        Ok(())
    }
    fn finish(&self, id: String, result: Result<Produced, String>, destination: Destination) {
        let Ok(mut g) = self.current() else { return };
        let deps = &self.controller.deps;
        // Hold the generation guard through dispatch. Escape and a completed
        // handoff therefore have an unambiguous order, including for retries.
        let success = result.is_ok();
        let (hud, state) = match result {
            Err(reason) => (
                Hud::LoudError {
                    reason: reason.clone(),
                    take_id: id.clone(),
                },
                DictationState::Failed { reason },
            ),
            Ok(p) => {
                let (hud, outcome, claim, clean) = if let Destination::Target(ctx) = destination {
                    let d = delivery::deliver(
                        &p.text,
                        &ctx,
                        deps.desktop.as_ref(),
                        deps.clipboard.as_ref(),
                    );
                    let clean = d.outcome == Outcome::Confirmed;
                    (d.hud, d.outcome, d.clip, clean)
                } else if let Destination::Output(mut writer) = destination {
                    if writeln!(writer, "{}", p.text)
                        .and_then(|_| writer.flush())
                        .is_ok()
                    {
                        (
                            Hud::Notice("Re-transcribed".into()),
                            Outcome::Confirmed,
                            None,
                            true,
                        )
                    } else {
                        (Hud::NotDelivered, Outcome::Failed, None, false)
                    }
                } else if deps.clipboard.write_text(&p.text, true).is_ok() {
                    (
                        Hud::Notice(RETRY_COPIED.into()),
                        Outcome::Confirmed,
                        None,
                        true,
                    )
                } else {
                    (Hud::NotDelivered, Outcome::Failed, None, false)
                };
                g.claim = ClaimWatch::new(claim);
                g.last_report = Some(TakeReport {
                    models: p.models,
                    outcome: format!("{outcome:?}"),
                    transcribe_ms: Some(p.transcribe_ms),
                    rewrite_ms: p.rewrite_ms,
                    total_ms: ms(g.take.as_ref().unwrap().started.elapsed()),
                    chars: p.text.chars().count(),
                });
                g.last_text = Some(p.text);
                let state = if outcome == Outcome::Failed {
                    DictationState::NotDelivered
                } else {
                    DictationState::Delivered
                };
                let warn = !clean || p.note == Some(HudNote::RawCleanupSkipped);
                let hud = match p.note {
                    Some(note) => note.with(hud),
                    None => hud,
                };
                if warn && self.staging().mark_incident(&id).is_err() {
                    (
                        Hud::LoudError {
                            reason: "Cannot save take outcome".into(),
                            take_id: id.clone(),
                        },
                        DictationState::Interrupted,
                    )
                } else {
                    (hud, state)
                }
            }
        };
        g.hud = if self
            .staging()
            .finish_dictation(&id, state, g.last_text.as_deref().filter(|_| success))
            .is_ok()
        {
            hud
        } else {
            Hud::LoudError {
                reason: "Cannot save take outcome".into(),
                take_id: id,
            }
        };
        g.hud_since = Instant::now();
        g.take = None;
        g.phase = Phase::Idle;
        drop(g);
        self.controller.notify();
    }
}
