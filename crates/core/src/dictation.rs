//! One dictation from press to outcome, on the write-ahead audio tape.
//!
//! start → capture target (≤ 250 ms, worker thread) + create the owner-only
//! take WAV + start recorder → HUD `Listening`, with a dead-mic watchdog on
//! the tape; stop → recognize the tape in overlapping ≤ 5 min windows (each
//! accepted chunk persisted, each candidate checked for mangling) → optional
//! rewrite with Raw fallback → guarded delivery → keep text in memory.
//!
//! The tape is never deleted here: delivered, failed, rejected, cancelled
//! (Escape) and interrupted takes all keep their WAV for Re-Transcribe. Only
//! the user's confirmed Delete and rolling expiry ([`crate::tape`]) remove
//! one. Escape cancels delivery, including of a late reply.

use crate::delivery::{self, CaptureContext, Captured, ClaimWatch, Outcome, CAPTURE_DEADLINE};
use crate::guards::{self, DEAD_MIC_MS};
use crate::offline;
use crate::ports::{
    AlarmSound, Clipboard, Desktop, LocalRecognizer, MicError, Recorder, Recording, SecretStore,
};
use crate::speech::{Mode, OpenRouter, SpeechError, REWRITE_TIMEOUT};
use crate::surface::{Hud, HudNote};
use crate::tape::{AcceptedChunk, TakeState, TapeStore};
use crate::wav;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// HUD fix when the secret store cannot be read (never treated as "no key").
pub const FIX_KEY_UNREADABLE: &str =
    "Cantrip could not read the OpenRouter key. Check the system keyring";
/// Where every failed take can be recovered.
pub const RECOVER_HINT: &str = "Re-Transcribe from the take list";
/// The only cloud provider configured today; Deepgram Nova-3 and ElevenLabs
/// STT join the chain when their credentials exist (none do yet).
pub const PROVIDER: &str = "OpenRouter";
/// HUD fix when OpenRouter returned an error.
pub const FIX_SERVICE_FAILED: &str =
    "OpenRouter failed; no fallback provider is available. Re-Transcribe from the take list";
/// HUD fix when OpenRouter returned no words.
pub const FIX_NO_WORDS: &str =
    "OpenRouter returned no words; no fallback provider is available. Re-Transcribe from the take list";
/// HUD after a successful Re-Transcribe (copied, never pasted).
pub const RETRY_COPIED: &str = "Copied re-transcribed dictation";
/// Name shown in the Dead-Mic Alarm when the bound device has no name.
pub const DEFAULT_MIC_NAME: &str = "default microphone";

/// Mechanisms one dictation controller needs.
#[derive(Clone)]
pub struct DictationDeps {
    pub recorder: Arc<dyn Recorder>,
    pub desktop: Arc<dyn Desktop>,
    pub clipboard: Arc<dyn Clipboard>,
    pub secrets: Arc<dyn SecretStore>,
    pub local: Arc<dyn LocalRecognizer>,
    pub openrouter: OpenRouter,
    pub tapes: TapeStore,
    pub alarm: Arc<dyn AlarmSound>,
    /// Called (from any thread) whenever the observable state changes, so the
    /// UI can repaint.
    pub notify: Arc<dyn Fn() + Send + Sync>,
}

/// Per-take choices, read from Settings when the take starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakeConfig {
    pub mode: Mode,
    pub post_processing: bool,
    pub vocabulary: Vec<String>,
    pub microphone: Option<String>,
    /// Human name of the bound microphone, for the Dead-Mic Alarm.
    pub microphone_name: Option<String>,
}

/// A finished take's record for evidence and logs (no text).
#[derive(Clone, Debug, PartialEq)]
pub struct TakeReport {
    pub take_id: String,
    pub outcome: String,
    pub transcribe_ms: Option<u64>,
    pub rewrite_ms: Option<u64>,
    pub total_ms: u64,
    pub chars: usize,
    pub chunks: usize,
}

enum Phase {
    Idle,
    /// Recorder starting (busy, nothing to stop yet).
    Starting,
    Recording(Box<dyn Recording>),
    Processing,
}

struct Take {
    generation: u64,
    item_id: String,
    cfg: TakeConfig,
    capture: Option<mpsc::Receiver<CaptureContext>>,
    cancelled: Arc<AtomicBool>,
    started: Instant,
}

impl Take {
    fn shadow(&self) -> Take {
        Take {
            generation: self.generation,
            item_id: self.item_id.clone(),
            cfg: self.cfg.clone(),
            capture: None,
            cancelled: self.cancelled.clone(),
            started: self.started,
        }
    }
}

struct Inner {
    phase: Phase,
    take: Option<Take>,
    generation: u64,
    hud: Hud,
    hud_since: Instant,
    claim: ClaimWatch,
    last_text: Option<String>,
    last_report: Option<TakeReport>,
    /// The one Re-Transcribe running beside (never blocking) live takes:
    /// its take id and cancel flag.
    retranscribing: Option<(String, Arc<AtomicBool>)>,
}

impl Inner {
    fn set_hud(&mut self, hud: Hud, claim: ClaimWatch) {
        self.hud = hud;
        self.hud_since = Instant::now();
        self.claim = claim;
    }
}

pub struct Dictation {
    deps: DictationDeps,
    inner: Arc<Mutex<Inner>>,
}

/// Text produced for a take, before delivery.
struct Produced {
    text: String,
    /// `Raw (cleanup skipped)` or `On-device`.
    note: Option<HudNote>,
    transcribe_ms: Option<u64>,
    rewrite_ms: Option<u64>,
    chunks: usize,
}

/// Why recognition produced no text.
enum Failure {
    /// Escape arrived while recognizing.
    Cancelled,
    /// The Loud-Error banner's text.
    Loud(String),
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn ms(d: Duration) -> u64 {
    d.as_millis() as u64
}

fn samples_ms(n: usize) -> u64 {
    n as u64 * 1000 / u64::from(wav::SAMPLE_RATE)
}

fn ms_samples(ms: u64) -> usize {
    (ms * u64::from(wav::SAMPLE_RATE) / 1000) as usize
}

/// The Loud-Error text for a provider failure or rejection with no fallback.
fn loud(reason: &str) -> String {
    format!("{PROVIDER} {reason}; no fallback provider is available. {RECOVER_HINT}")
}

/// Recognize take `id` from its tape: resume after its accepted chunks (or
/// start over when `fresh`), window by window, persisting each accepted
/// chunk; then optionally rewrite. `progress(done, total)` reports chunks.
fn produce(
    deps: &DictationDeps,
    id: &str,
    cfg: &TakeConfig,
    fresh: bool,
    cancelled: &dyn Fn() -> bool,
    progress: &dyn Fn(usize, usize),
) -> Result<Produced, Failure> {
    let tapes = &deps.tapes;
    let wav_path = tapes.audio_path(id);
    let (samples, rate) = match wav::read_pcm16(&wav_path) {
        Ok(s) => s,
        Err(_) => {
            return Err(Failure::Loud(format!(
                "The recording could not be read. {RECOVER_HINT}"
            )))
        }
    };
    if rate != wav::SAMPLE_RATE {
        return Err(Failure::Loud(format!(
            "The recording is not 16 kHz audio. {RECOVER_HINT}"
        )));
    }
    let total_ms = samples_ms(samples.len());
    if total_ms == 0 {
        return Err(Failure::Loud(format!(
            "No audio reached the tape. Check the microphone, then {}",
            RECOVER_HINT.to_lowercase()
        )));
    }
    let key = match deps.secrets.get_key() {
        Err(_) => return Err(Failure::Loud(FIX_KEY_UNREADABLE.to_string())),
        Ok(None) => return local_gate(deps, &wav_path),
        Ok(Some(k)) => k,
    };
    let mut chunks: Vec<AcceptedChunk> = if fresh {
        Vec::new()
    } else {
        tapes.get(id).map(|t| t.chunks).unwrap_or_default()
    };
    if fresh {
        let _ = tapes.update(id, |t| t.chunks.clear());
    }
    let total = guards::window_count(total_ms);
    let t0 = Instant::now();
    loop {
        let stitched = chunks.last().map(|c| c.end_ms).unwrap_or(0);
        let Some((start, end)) = guards::next_window(stitched, chunks.len(), total_ms) else {
            break;
        };
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        progress(chunks.len(), total);
        let slice = &samples[ms_samples(start)..ms_samples(end).min(samples.len())];
        let active = guards::active_speech_ms(slice, rate);
        // A window of a long take that comes back empty is accepted only
        // when its new audio (after the overlap already recognized) holds
        // under QUIET_WINDOW_MS of speech-like energy (noise, a cough, a
        // pause); the take is marked so it stays protected.
        let new_audio = &samples[ms_samples(stitched.max(start)).min(samples.len())
            ..ms_samples(end).min(samples.len())];
        let quiet =
            total > 1 && guards::active_speech_ms(new_audio, rate) < guards::QUIET_WINDOW_MS;
        let mut accepted_empty = false;
        let text = if total > 1 && guards::is_flat(slice) {
            // Digital silence in a long take: no signal to recognize.
            String::new()
        } else {
            let bytes = wav::encode_pcm16(slice, rate);
            match deps
                .openrouter
                .transcribe_bytes(&key, &bytes, &cfg.vocabulary, false)
            {
                // No connection could be made: nothing was sent. A one-window
                // take goes to the fail-closed local gate, as before.
                Err(SpeechError::Offline(_)) if total == 1 => return local_gate(deps, &wav_path),
                Err(SpeechError::Offline(_)) => {
                    return Err(Failure::Loud(format!(
                        "No connection to {PROVIDER}; accepted chunks are kept. {RECOVER_HINT}"
                    )))
                }
                Err(SpeechError::Empty) if quiet => {
                    accepted_empty = true;
                    String::new()
                }
                Err(SpeechError::Empty) => return Err(Failure::Loud(FIX_NO_WORDS.to_string())),
                Err(_) => return Err(Failure::Loud(FIX_SERVICE_FAILED.to_string())),
                Ok(t) => match guards::check_transcript(&t.text, active) {
                    Ok(()) => t.text.trim().to_string(),
                    Err(guards::Rejection::Empty) if quiet => {
                        accepted_empty = true;
                        String::new()
                    }
                    Err(guards::Rejection::Empty) => {
                        return Err(Failure::Loud(FIX_NO_WORDS.to_string()))
                    }
                    Err(r) => {
                        return Err(Failure::Loud(loud(&format!("was rejected: {}", r.text()))))
                    }
                },
            }
        };
        if cancelled() {
            return Err(Failure::Cancelled);
        }
        let chunk = AcceptedChunk {
            start_ms: start,
            end_ms: end,
            text,
        };
        let _ = tapes.update(id, |t| {
            t.chunks.push(chunk.clone());
            t.incident |= accepted_empty;
        });
        chunks.push(chunk);
        progress(chunks.len(), total);
    }
    let texts: Vec<&str> = chunks.iter().map(|c| c.text.as_str()).collect();
    let transcript = guards::stitch(&texts, guards::OVERLAP_WORDS);
    let transcribe_ms = Some(ms(t0.elapsed()));
    if transcript.trim().is_empty() {
        return Err(Failure::Loud(FIX_NO_WORDS.to_string()));
    }
    if !cfg.post_processing || cfg.mode == Mode::Raw {
        return Ok(Produced {
            text: transcript,
            note: None,
            transcribe_ms,
            rewrite_ms: None,
            chunks: chunks.len(),
        });
    }
    let t1 = Instant::now();
    let rewritten = deps.openrouter.rewrite(
        &key,
        cfg.mode,
        &transcript,
        &cfg.vocabulary,
        REWRITE_TIMEOUT,
    );
    let rewrite_ms = Some(ms(t1.elapsed()));
    Ok(match rewritten {
        Ok(text) => Produced {
            text,
            note: None,
            transcribe_ms,
            rewrite_ms,
            chunks: chunks.len(),
        },
        Err(_) => Produced {
            text: transcript,
            note: Some(HudNote::RawCleanupSkipped),
            transcribe_ms,
            rewrite_ms,
            chunks: chunks.len(),
        },
    })
}

/// No key or no connection: the fail-closed on-device gate.
fn local_gate(deps: &DictationDeps, wav: &Path) -> Result<Produced, Failure> {
    offline::recognize_locally(deps.local.as_ref(), wav)
        .map(|text| Produced {
            text,
            note: Some(HudNote::OnDevice),
            transcribe_ms: None,
            rewrite_ms: None,
            chunks: 1,
        })
        .map_err(Failure::Loud)
}

impl Dictation {
    pub fn new(deps: DictationDeps) -> Self {
        Dictation {
            deps,
            inner: Arc::new(Mutex::new(Inner {
                phase: Phase::Idle,
                take: None,
                generation: 0,
                hud: Hud::Hidden,
                hud_since: Instant::now(),
                claim: ClaimWatch::new(None),
                last_text: None,
                last_report: None,
                retranscribing: None,
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn notify(&self) {
        (self.deps.notify)();
    }

    pub fn tapes(&self) -> &TapeStore {
        &self.deps.tapes
    }

    /// True from start until the take's processing finishes or it is cancelled.
    pub fn busy(&self) -> bool {
        !matches!(self.lock().phase, Phase::Idle)
    }

    /// True while audio is being recorded (or the recorder is starting).
    pub fn recording(&self) -> bool {
        matches!(self.lock().phase, Phase::Recording(_) | Phase::Starting)
    }

    /// Start a take. Shows `Listening` immediately (before the durable tape
    /// write, so the HUD never waits on a disk flush); a storage or mic
    /// failure then shows its notice (`Microphone blocked`, the device error).
    /// A take whose microphone never started holds no audio and is removed.
    pub fn start(&self, cfg: TakeConfig) {
        let started_unix = unix_now();
        let (generation, item_id, cancelled) = {
            let mut g = self.lock();
            if !matches!(g.phase, Phase::Idle) {
                return;
            }
            // Capture is never blocked: a running Re-Transcribe yields (its
            // accepted chunks stay; the take returns to its earlier state).
            if let Some((_, flag)) = &g.retranscribing {
                flag.store(true, Ordering::SeqCst);
            }
            let item_id = TapeStore::new_id(started_unix);
            g.generation += 1;
            let generation = g.generation;
            g.phase = Phase::Starting;
            g.set_hud(Hud::Listening, ClaimWatch::new(None));
            // Capture the target concurrently with starting the microphone.
            let (tx, rx) = mpsc::channel();
            let desktop = self.deps.desktop.clone();
            std::thread::spawn(move || {
                let _ = tx.send(delivery::capture_with_deadline(desktop, CAPTURE_DEADLINE));
            });
            let cancelled = Arc::new(AtomicBool::new(false));
            g.take = Some(Take {
                generation,
                item_id: item_id.clone(),
                cfg: cfg.clone(),
                capture: Some(rx),
                cancelled: cancelled.clone(),
                started: Instant::now(),
            });
            (generation, item_id, cancelled)
        };
        self.notify();
        let still_ours = |g: &Inner| {
            g.generation == generation
                && g.take
                    .as_ref()
                    .is_some_and(|t| !t.cancelled.load(Ordering::SeqCst))
        };
        let wav = match self
            .deps
            .tapes
            .create(&item_id, started_unix, cfg.microphone_name.clone())
        {
            Ok(wav) => wav,
            Err(_) => {
                let mut g = self.lock();
                if still_ours(&g) {
                    g.phase = Phase::Idle;
                    g.take = None;
                    g.set_hud(
                        Hud::Notice("Cannot record: private storage unavailable".into()),
                        ClaimWatch::new(None),
                    );
                }
                drop(g);
                self.notify();
                return;
            }
        };
        if !still_ours(&self.lock()) {
            // Cancelled while the take was being created: nothing recorded.
            let _ = self.deps.tapes.discard_empty(&item_id);
            return;
        }
        let started = self.deps.recorder.start(cfg.microphone.as_deref(), &wav);
        let mut g = self.lock();
        let still_ours = still_ours(&g);
        match started {
            Ok(rec) if still_ours => g.phase = Phase::Recording(rec),
            Ok(rec) => {
                // Cancelled while the recorder was starting: keep any audio.
                drop(g);
                let _ = rec.stop();
                self.finish_cancelled(&item_id);
                return;
            }
            Err(e) => {
                // Nothing captured: nothing to keep. If the recorder wrote
                // audio before it failed, the take is kept as failed.
                if let Ok(false) = self.deps.tapes.discard_empty(&item_id) {
                    let _ = self.deps.tapes.seal(&item_id);
                    let ms = self.deps.tapes.audio_ms(&item_id);
                    mark_failed(
                        &self.deps.tapes,
                        &item_id,
                        &format!("The microphone stopped. {RECOVER_HINT}"),
                    );
                    let _ = self.deps.tapes.update(&item_id, |t| t.duration_ms = ms);
                }
                if still_ours {
                    g.phase = Phase::Idle;
                    g.take = None;
                    let hud = match e {
                        MicError::Blocked => Hud::MicrophoneBlocked,
                        MicError::Unavailable(_) => Hud::Notice("Microphone unavailable".into()),
                    };
                    g.set_hud(hud, ClaimWatch::new(None));
                }
                drop(g);
                self.notify();
                return;
            }
        }
        drop(g);
        self.spawn_watchdog(generation, item_id, cfg, cancelled, wav);
        self.notify();
    }

    /// Dead-Mic watchdog: while the take records, read the tape. Flat audio
    /// (digital silence) or no new audio at all for 1.5 s raises the alarm
    /// (sound, crimson HUD naming the device) and marks the take; signal
    /// coming back returns the HUD to `Listening`.
    fn spawn_watchdog(
        &self,
        generation: u64,
        id: String,
        cfg: TakeConfig,
        cancelled: Arc<AtomicBool>,
        wav: std::path::PathBuf,
    ) {
        let inner = self.inner.clone();
        let deps = self.deps.clone();
        std::thread::spawn(move || {
            let mut watch = DeadMicWatch::new(Instant::now());
            let mut alarmed = false;
            let mut last_sound: Option<Instant> = None;
            loop {
                std::thread::sleep(Duration::from_millis(100));
                {
                    let g = lock(&inner);
                    let live = g.generation == generation
                        && matches!(g.phase, Phase::Recording(_))
                        && !cancelled.load(Ordering::SeqCst);
                    if !live {
                        return;
                    }
                }
                let dead = watch.observe(&wav, Instant::now());
                if dead == alarmed {
                    continue;
                }
                alarmed = dead;
                let hud = if dead {
                    let device = cfg
                        .microphone_name
                        .clone()
                        .or_else(|| deps.recorder.default_device_name())
                        .unwrap_or_else(|| DEFAULT_MIC_NAME.to_string());
                    let _ = deps.tapes.update(&id, |t| {
                        t.incident = true;
                        if t.microphone.is_none() {
                            t.microphone = Some(device.clone());
                        }
                    });
                    Hud::DeadMic { device }
                } else {
                    Hud::Listening
                };
                {
                    let mut g = lock(&inner);
                    if g.generation != generation || !matches!(g.phase, Phase::Recording(_)) {
                        return;
                    }
                    g.set_hud(hud, ClaimWatch::new(None));
                }
                (deps.notify)();
                // A flapping input sounds the alarm at most every 10 s.
                if dead && last_sound.is_none_or(|t| t.elapsed() >= Duration::from_secs(10)) {
                    last_sound = Some(Instant::now());
                    deps.alarm.sound();
                }
            }
        });
    }

    /// Stop recording and process on a worker thread.
    pub fn stop(&self) {
        let (rec, take) = {
            let mut g = self.lock();
            if !matches!(g.phase, Phase::Recording(_)) {
                return;
            }
            let Phase::Recording(rec) = std::mem::replace(&mut g.phase, Phase::Processing) else {
                unreachable!()
            };
            let Some(take) = g.take.take() else {
                g.phase = Phase::Idle;
                return;
            };
            g.take = Some(take.shadow());
            g.set_hud(Hud::Transcribing, ClaimWatch::new(None));
            (rec, take)
        };
        self.notify();
        let deps = self.deps.clone();
        let inner = self.inner.clone();
        std::thread::spawn(move || process(deps, inner, rec, take));
    }

    /// Escape: cancel delivery of the active take at once and hide the HUD.
    /// The recording is finalized and kept on the tape (`Cancelled`), ready
    /// for Re-Transcribe; a late reply is never delivered.
    pub fn cancel(&self) {
        let (rec, item_id, processing) = {
            let mut g = self.lock();
            let Some(take) = g.take.take() else {
                return;
            };
            if matches!(g.phase, Phase::Idle) {
                return;
            }
            take.cancelled.store(true, Ordering::SeqCst);
            let phase = std::mem::replace(&mut g.phase, Phase::Idle);
            let processing = matches!(phase, Phase::Processing);
            let rec = match phase {
                Phase::Recording(r) => Some(r),
                _ => None,
            };
            g.set_hud(Hud::Hidden, ClaimWatch::new(None));
            (rec, take.item_id, processing)
        };
        // Hide the HUD at once; finalizing the tape follows.
        self.notify();
        if let Some(r) = rec {
            let _ = r.stop();
            let _ = self.deps.tapes.seal(&item_id);
        }
        if !processing {
            self.finish_cancelled(&item_id);
        }
        // A processing worker records `Cancelled` itself when it notices.
        self.notify();
    }

    fn finish_cancelled(&self, id: &str) {
        mark_cancelled(&self.deps.tapes, id);
    }

    /// Current HUD state, with the clipboard claim re-checked (sticky drop)
    /// and terminal states faded after their dwell.
    pub fn hud(&self) -> Hud {
        let mut g = self.lock();
        if g.hud.claim().is_some() {
            let clipboard = self.deps.clipboard.clone();
            if !g.claim.check(clipboard.as_ref()) {
                g.hud.drop_claim();
            }
        }
        if let Some(d) = g.hud.dwell_ms() {
            if g.hud_since.elapsed() >= Duration::from_millis(d) {
                g.hud = Hud::Hidden;
            }
        }
        g.hud.clone()
    }

    /// The user saw the Loud-Error banner (opened the take list): hide it.
    pub fn acknowledge_alarm(&self) {
        let mut g = self.lock();
        if matches!(g.phase, Phase::Idle) && g.hud.is_alarm() {
            g.set_hud(Hud::Hidden, ClaimWatch::new(None));
        }
        drop(g);
        self.notify();
    }

    /// Live input level while recording.
    pub fn level(&self) -> f32 {
        match &self.lock().phase {
            Phase::Recording(r) => r.level(),
            _ => 0.0,
        }
    }

    /// The last dictation's text (memory only, until quit).
    pub fn last_text(&self) -> Option<String> {
        self.lock().last_text.clone()
    }

    /// Copy last dictation; returns false when there is none or copy failed.
    pub fn copy_last(&self) -> bool {
        let Some(text) = self.last_text() else {
            return false;
        };
        self.deps.clipboard.write_text(&text, true).is_ok()
    }

    /// True while a Re-Transcribe runs (beside any live take).
    pub fn retranscribing(&self) -> bool {
        self.lock().retranscribing.is_some()
    }

    /// Re-Transcribe any retained take with audio: resume an unfinished
    /// transcript at its first unfinished chunk, or start a new one for a
    /// delivered take; then copy only (never paste). The original WAV stays.
    /// Refused while a take is live or another Re-Transcribe runs; starting
    /// a take (the shortcut) cancels it, so capture is never blocked: nothing
    /// is copied and the take returns to its earlier state with any newly
    /// accepted chunks kept.
    pub fn retranscribe(&self, id: &str, cfg: TakeConfig) -> bool {
        let Some(before) = self.deps.tapes.get(id) else {
            return false;
        };
        if self.deps.tapes.audio_ms(id) == 0
            || matches!(before.state, TakeState::Recording | TakeState::Processing)
        {
            return false;
        }
        let fresh = matches!(before.state, TakeState::Delivered { .. });
        let cancelled = Arc::new(AtomicBool::new(false));
        {
            let mut g = self.lock();
            if g.retranscribing.is_some() || !matches!(g.phase, Phase::Idle) {
                return false;
            }
            g.retranscribing = Some((id.to_string(), cancelled.clone()));
            g.set_hud(Hud::Transcribing, ClaimWatch::new(None));
        }
        let _ = self.deps.tapes.update(id, |t| {
            t.state = TakeState::Processing;
            t.delivered = false;
        });
        self.notify();
        let deps = self.deps.clone();
        let inner = self.inner.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            let is_cancelled = || cancelled.load(Ordering::SeqCst);
            let restore = || {
                let _ = deps.tapes.update(&id, |t| {
                    t.state = before.state.clone();
                    t.delivered = before.delivered;
                    // A fresh run of a delivered take had cleared its chunks:
                    // its delivered transcript comes back whole.
                    if fresh {
                        t.chunks = before.chunks.clone();
                    }
                });
            };
            let progress = progress_reporter(&deps, &inner, None);
            let produced = produce(&deps, &id, &cfg, fresh, &is_cancelled, &progress);
            // Decide and copy under the controller lock, so a take starting
            // now either cancelled this first or starts after the copy: the
            // copy can never land inside a live take's delivery.
            let mut g = lock(&inner);
            let hud = if is_cancelled() || !matches!(g.phase, Phase::Idle) {
                restore();
                None
            } else {
                Some(match produced {
                    Ok(p) => {
                        let outcome = match deps.clipboard.write_text(&p.text, true) {
                            Ok(_) => {
                                let _ = deps.tapes.update(&id, |t| {
                                    t.state = TakeState::Delivered {
                                        outcome: "Copied".into(),
                                    };
                                    t.delivered = true;
                                });
                                Hud::Notice(RETRY_COPIED.into())
                            }
                            Err(_) => {
                                let _ = deps.tapes.update(&id, |t| {
                                    t.state = TakeState::NotDelivered;
                                    t.incident = true;
                                });
                                Hud::NotDelivered
                            }
                        };
                        g.last_text = Some(p.text);
                        match p.note {
                            Some(note) => note.with(outcome),
                            None => outcome,
                        }
                    }
                    Err(Failure::Loud(fix)) => {
                        mark_failed(&deps.tapes, &id, &fix);
                        Hud::NotTranscribed(fix)
                    }
                    Err(Failure::Cancelled) => {
                        restore();
                        Hud::Hidden
                    }
                })
            };
            g.retranscribing = None;
            if let Some(hud) = hud {
                g.set_hud(hud, ClaimWatch::new(None));
            }
            drop(g);
            (deps.notify)();
        });
        true
    }

    /// The user's confirmed Delete of one take (recording and record).
    /// Refused while the take records, is processed, or is re-transcribed.
    pub fn delete(&self, id: &str) -> std::io::Result<()> {
        let in_use = {
            let g = self.lock();
            g.take.as_ref().is_some_and(|t| t.item_id == id)
                || g.retranscribing.as_ref().is_some_and(|(r, _)| r == id)
        };
        let in_progress = self
            .deps
            .tapes
            .get(id)
            .is_some_and(|t| matches!(t.state, TakeState::Recording | TakeState::Processing));
        if in_use || in_progress {
            return Err(std::io::Error::other("the take is still in progress"));
        }
        let r = self.deps.tapes.delete(id);
        self.notify();
        r
    }

    /// Report of the most recent finished take (evidence / CLI).
    pub fn last_report(&self) -> Option<TakeReport> {
        self.lock().last_report.clone()
    }

    /// Block until the current take and any Re-Transcribe finished (CLI and
    /// tests).
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let until = Instant::now() + timeout;
        while self.busy() || self.retranscribing() {
            if Instant::now() >= until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }
}

fn lock(inner: &Mutex<Inner>) -> std::sync::MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|e| e.into_inner())
}

fn mark_cancelled(tapes: &TapeStore, id: &str) {
    let ms = tapes.audio_ms(id);
    let _ = tapes.update(id, |t| {
        t.state = TakeState::Cancelled;
        t.incident = true;
        t.delivered = false;
        t.duration_ms = ms;
    });
}

fn mark_failed(tapes: &TapeStore, id: &str, reason: &str) {
    let _ = tapes.update(id, |t| {
        t.state = TakeState::Failed {
            reason: reason.to_string(),
        };
        t.incident = true;
        t.delivered = false;
    });
}

/// Publish chunk progress as `Transcribing — n of m chunks done` for takes
/// longer than one window (only while the take is still ours).
fn progress_reporter<'a>(
    deps: &'a DictationDeps,
    inner: &'a Arc<Mutex<Inner>>,
    generation: Option<u64>,
) -> impl Fn(usize, usize) + 'a {
    move |done, total| {
        if total <= 1 {
            return;
        }
        {
            let mut g = lock(inner);
            let ours = match generation {
                Some(gen) => g.generation == gen && matches!(g.phase, Phase::Processing),
                // A Re-Transcribe never covers a live take's HUD.
                None => {
                    matches!(g.phase, Phase::Idle)
                        && g.retranscribing
                            .as_ref()
                            .is_some_and(|(_, c)| !c.load(Ordering::SeqCst))
                }
            };
            if !ours {
                return;
            }
            g.set_hud(
                Hud::TranscribingChunks { done, total },
                ClaimWatch::new(None),
            );
        }
        (deps.notify)();
    }
}

/// The worker: finalize audio, produce text, deliver, record the outcome.
fn process(deps: DictationDeps, inner: Arc<Mutex<Inner>>, rec: Box<dyn Recording>, take: Take) {
    let cancelled = || take.cancelled.load(Ordering::SeqCst);
    let ours = |g: &Inner| g.generation == take.generation && !cancelled();
    let finish = |hud: Hud, claim: ClaimWatch, report: Option<TakeReport>, text: Option<String>| {
        let mut g = lock(&inner);
        if ours(&g) {
            g.phase = Phase::Idle;
            g.take = None;
            g.set_hud(hud, claim);
            if let Some(r) = report {
                g.last_report = Some(r);
            }
            if let Some(t) = text {
                g.last_text = Some(t);
            }
        }
        drop(g);
        (deps.notify)();
    };
    let tapes = &deps.tapes;
    let id = take.item_id.as_str();
    let stopped = rec.stop();
    let _ = tapes.seal(id);
    let audio_ms = tapes.audio_ms(id);
    let _ = tapes.update(id, |t| t.duration_ms = audio_ms);
    if cancelled() {
        return mark_cancelled(tapes, id);
    }
    if stopped.is_err() && audio_ms == 0 {
        let fix = format!("Recording failed: no audio reached the tape. {RECOVER_HINT}");
        mark_failed(tapes, id, &fix);
        return finish(Hud::NotTranscribed(fix), ClaimWatch::new(None), None, None);
    }
    let _ = tapes.update(id, |t| t.state = TakeState::Processing);
    let ctx = take
        .capture
        .as_ref()
        .and_then(|rx| rx.recv_timeout(Duration::from_secs(1)).ok())
        .unwrap_or(CaptureContext {
            captured: Captured::Uncertain,
            // Unused: an uncertain take never reaches the gate.
            epoch: 0,
        });
    let progress = progress_reporter(&deps, &inner, Some(take.generation));
    let produced = produce(&deps, id, &take.cfg, true, &cancelled, &progress);
    // A cancelled take is never delivered, even if a response arrived.
    if cancelled() {
        return mark_cancelled(tapes, id);
    }
    let p = match produced {
        Ok(p) => p,
        Err(Failure::Cancelled) => return mark_cancelled(tapes, id),
        Err(Failure::Loud(fix)) => {
            mark_failed(tapes, id, &fix);
            return finish(Hud::NotTranscribed(fix), ClaimWatch::new(None), None, None);
        }
    };
    let delivered = delivery::deliver(
        &p.text,
        &ctx,
        deps.desktop.as_ref(),
        deps.clipboard.as_ref(),
    );
    let outcome = format!("{:?}", delivered.outcome);
    let warned = delivered.outcome != Outcome::Confirmed || p.note.is_some();
    let _ = tapes.update(id, |t| {
        if delivered.outcome == Outcome::Failed {
            // Even the copy failed: the take waits for Re-Transcribe.
            t.state = TakeState::NotDelivered;
            t.delivered = false;
        } else {
            t.state = TakeState::Delivered {
                outcome: outcome.clone(),
            };
            t.delivered = true;
        }
        t.incident |= warned;
    });
    // The note (Raw fallback, on-device) is never hidden by a copy-only or
    // unconfirmed outcome, and never hides it: both are shown.
    let hud = match p.note {
        Some(note) => note.with(delivered.hud.clone()),
        None => delivered.hud.clone(),
    };
    let claim = if hud.claim().is_some() {
        ClaimWatch::new(delivered.clip.clone())
    } else {
        ClaimWatch::new(None)
    };
    let report = TakeReport {
        take_id: id.to_string(),
        outcome,
        transcribe_ms: p.transcribe_ms,
        rewrite_ms: p.rewrite_ms,
        total_ms: ms(take.started.elapsed()),
        chars: p.text.chars().count(),
        chunks: p.chunks,
    };
    finish(hud, claim, Some(report), Some(p.text));
}

/// Watches a growing tape for flat signal or missing input.
pub struct DeadMicWatch {
    last_len: u64,
    last_growth: Instant,
}

impl DeadMicWatch {
    pub fn new(now: Instant) -> Self {
        DeadMicWatch {
            last_len: 0,
            last_growth: now,
        }
    }

    /// True when, at `now`, the tape has not grown for [`DEAD_MIC_MS`]
    /// (callbacks ceased or never came) or its newest 1.5 s are flat.
    pub fn observe(&mut self, wav: &Path, now: Instant) -> bool {
        let len = std::fs::metadata(wav).map(|m| m.len()).unwrap_or(0);
        if len > self.last_len {
            self.last_len = len;
            self.last_growth = now;
        }
        if now.duration_since(self.last_growth) >= Duration::from_millis(DEAD_MIC_MS) {
            return true;
        }
        tail(wav, DEAD_MIC_MS).is_some_and(|s| guards::is_flat(&s))
    }
}

/// The newest `ms` of PCM16 audio in a growing 44-byte-header WAV, or `None`
/// when less than that has been written.
fn tail(wav: &Path, ms: u64) -> Option<Vec<i16>> {
    const HEADER: u64 = 44;
    let want = ms * u64::from(wav::SAMPLE_RATE) / 1000 * 2;
    let mut f = File::open(wav).ok()?;
    let len = f.metadata().ok()?.len();
    let audio = len.checked_sub(HEADER)? & !1;
    if audio < want {
        return None;
    }
    f.seek(SeekFrom::Start(HEADER + audio - want)).ok()?;
    let mut buf = vec![0u8; want as usize];
    f.read_exact(&mut buf).ok()?;
    Some(
        buf.as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav_with(dir: &Path, samples: &[i16]) -> std::path::PathBuf {
        let p = dir.join("t.wav");
        std::fs::write(&p, wav::encode_pcm16(samples, 16_000)).unwrap();
        p
    }

    #[test]
    fn dead_mic_fires_on_flat_signal_at_1500_ms() {
        let dir = tempfile::tempdir().unwrap();
        let t0 = Instant::now();
        let mut w = DeadMicWatch::new(t0);
        // 1.499 s of digital silence: not yet.
        let p = wav_with(dir.path(), &vec![0; 23_984]);
        assert!(!w.observe(&p, t0));
        // 1.5 s of digital silence: alarm.
        let p = wav_with(dir.path(), &vec![0; 24_000]);
        assert!(w.observe(&p, t0 + Duration::from_millis(10)));
        // Signal returns: cleared.
        let mut s = vec![0; 24_000];
        s.extend((0..1600).map(|i| ((i as f32 * 0.07).sin() * 8000.0) as i16));
        let p = wav_with(dir.path(), &s);
        assert!(!w.observe(&p, t0 + Duration::from_millis(20)));
    }

    #[test]
    fn dead_mic_fires_when_callbacks_cease() {
        let dir = tempfile::tempdir().unwrap();
        let t0 = Instant::now();
        let mut w = DeadMicWatch::new(t0);
        let noise: Vec<i16> = (0..800).map(|i| (i % 50) as i16 * 4 - 100).collect();
        let p = wav_with(dir.path(), &noise);
        assert!(!w.observe(&p, t0 + Duration::from_millis(100)));
        assert!(!w.observe(&p, t0 + Duration::from_millis(1599)));
        assert!(w.observe(&p, t0 + Duration::from_millis(1600)));
        // A file that never appears at all also alarms after 1.5 s.
        let mut w = DeadMicWatch::new(t0);
        let missing = dir.path().join("none.wav");
        assert!(!w.observe(&missing, t0 + Duration::from_millis(1499)));
        assert!(w.observe(&missing, t0 + Duration::from_millis(1500)));
    }
}
