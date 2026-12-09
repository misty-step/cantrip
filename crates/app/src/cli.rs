//! `cantrip e2e …`: headless end-to-end runs of the real controllers over
//! recorded audio, for verification. Only the microphone is replaced (audio is
//! injected from a WAV file, recorded as injected in the output); focus
//! capture, delivery, clipboard, OpenRouter and the Meeting archive are the
//! real ones.
//!
//! ```text
//! cantrip e2e dictate <wav> [--mode raw|clean|elevated] [--post on|off] [--key-env] [--linger <ms>]
//! cantrip e2e meeting <you.wav> <others.wav> --folder <dir> [--key-env]
//! cantrip e2e meeting-retry --folder <dir> [--key-env]
//! ```
//! `meeting-retry` runs the popover's Retry on every recoverable meeting in
//! the staging root named by `CANTRIP_STAGING` (publish-only for
//! `pending-archive`: zero speech calls) and reports each outcome.
//! `--key-env` reads the key from `OPENROUTER_API_KEY` instead of the OS
//! secret store (CI / sandbox hook; the key is never printed). `--linger`
//! keeps the process (and so its X11 clipboard ownership) alive after the
//! outcome and reports the HUD's clipboard claim again at the end.
//! `CANTRIP_STAGING` overrides the staging root (default: a fresh directory
//! under the user's data dir).

use crate::platform;
use cantrip_core::dictation::{Dictation, DictationDeps, TakeConfig};
use cantrip_core::meeting::{MeetingDeps, Meetings};
use cantrip_core::ports::{
    MeetingCapture, MeetingRecording, MeetingTracks, MicError, Recorder, Recording, SecretError,
    SecretStore,
};
use cantrip_core::speech::{Mode, OpenRouter};
use cantrip_core::staging::{unique_suffix, Staging};
use cantrip_core::vocabulary;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn takes(args: &[String]) -> anyhow::Result<()> {
    use cantrip_core::{speech::Provider, staging::DictationState};
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let staging = Staging::open_default()?;
    const USAGE:&str="usage: cantrip takes list | retranscribe <id> [--provider deepgram|openrouter|elevenlabs] | delete <id>";
    match args.as_slice() {
        ["list"] => {
            for item in staging.list_takes() {
                let seconds = staging.duration_secs(&item.id);
                println!(
                    "{}\t{}\t{}s\t{}",
                    item.id,
                    item.started_unix,
                    seconds,
                    item.state.label()
                );
            }
        }
        ["delete", id] => staging.delete_take(id)?,
        ["retranscribe", id] | ["retranscribe", id, "--provider", _] => {
            let provider = args
                .get(3)
                .map(|name| {
                    Provider::ALL
                        .into_iter()
                        .find(|p| p.name() == *name)
                        .ok_or_else(|| anyhow::anyhow!("unknown speech provider"))
                })
                .transpose()?;
            let dictation = Dictation::new(platform::recovery_deps(staging.clone()));
            dictation.retranscribe_to(id, provider, Box::new(std::io::stdout()))?;
            while !dictation.wait_idle(Duration::from_secs(1)) {}
            match staging.dictation(id).map(|d| d.state) {
                Some(DictationState::Delivered) => (),
                Some(DictationState::Failed { reason }) => anyhow::bail!("{reason}"),
                _ => anyhow::bail!("Could not deliver recovered transcript"),
            }
        }
        _ => anyhow::bail!(USAGE),
    }
    Ok(())
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    match args.first().map(String::as_str) {
        Some("dictate") => dictate(&args[1..]),
        Some("meeting") => meeting(&args[1..]),
        Some("meeting-retry") => meeting_retry(&args[1..]),
        _ => anyhow::bail!(
            "usage: cantrip e2e dictate <wav> … | meeting <you.wav> <others.wav> --folder <dir> | meeting-retry --folder <dir>"
        ),
    }
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn staging() -> anyhow::Result<Staging> {
    let root = match std::env::var_os("CANTRIP_STAGING") {
        Some(p) => PathBuf::from(p),
        None => Staging::default_root().with_file_name(format!("v2-e2e-{}", unique_suffix())),
    };
    Ok(Staging::open(&root)?)
}

fn secrets(args: &[String], platform: &platform::Platform) -> Arc<dyn SecretStore> {
    if args.iter().any(|a| a == "--key-env") {
        Arc::new(EnvKey)
    } else {
        platform.secrets.clone()
    }
}

fn dictate(args: &[String]) -> anyhow::Result<()> {
    let wav = PathBuf::from(
        args.first()
            .ok_or_else(|| anyhow::anyhow!("missing <wav>"))?,
    );
    let mode = match flag(args, "--mode").unwrap_or("clean") {
        "raw" => Mode::Raw,
        "clean" => Mode::Clean,
        "elevated" => Mode::Elevated,
        m => anyhow::bail!("unknown mode {m}"),
    };
    let post = flag(args, "--post").unwrap_or("on") != "off";
    let (tx, _rx) = mpsc::channel();
    let (platform, _tray) = platform::detect(tx)?;
    let staging = staging()?;
    let dictation = Dictation::new(DictationDeps {
        recorder: Arc::new(FileRecorder(wav.clone())),
        desktop: platform.desktop.clone(),
        clipboard: platform.clipboard.clone(),
        secrets: secrets(args, &platform),
        local: platform.local.clone(),
        openrouter: OpenRouter::new(platform.transport.clone()),
        staging: staging.clone(),
        notify: Arc::new(|| {}),
    });
    let started = Instant::now();
    dictation.start(TakeConfig {
        mode,
        post_processing: post,
        vocabulary: vocabulary::seed(),
        microphone: None,
    });
    dictation.stop();
    let finished = dictation.wait_idle(Duration::from_secs(120));
    let hud = dictation.hud();
    let report = dictation.last_report();
    let linger: u64 = flag(args, "--linger")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut claims = Vec::new();
    let until = Instant::now() + Duration::from_millis(linger);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
        let claim = dictation.hud().claim();
        if claims.last() != Some(&claim) {
            claims.push(claim);
            eprintln!("[e2e] claim now: {claim:?}");
        }
    }
    let staged: Vec<_> = staging
        .recoverable_dictations()
        .into_iter()
        .map(|d| json!({"id": d.id, "state": format!("{:?}", d.state)}))
        .collect();
    let out = json!({
        "session": platform.session,
        "audio": wav.display().to_string(),
        "audio_source": "injected WAV file (microphone replaced)",
        "mode": mode.label(),
        "post_processing": post,
        "finished": finished,
        "wall_ms": started.elapsed().as_millis() as u64,
        "hud": hud.text(),
        "hud_claim": hud.claim(),
        "hud_claim_changes_during_linger": claims,
        "outcome": report.as_ref().map(|r| r.outcome.clone()),
        "transcribe_ms": report.as_ref().and_then(|r| r.transcribe_ms),
        "rewrite_ms": report.as_ref().and_then(|r| r.rewrite_ms),
        "total_ms": report.as_ref().map(|r| r.total_ms),
        "text": dictation.last_text(),
        "staged_recovery_items": staged,
        "staging_root": staging.root().display().to_string(),
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

fn meeting(args: &[String]) -> anyhow::Result<()> {
    let you = PathBuf::from(
        args.first()
            .ok_or_else(|| anyhow::anyhow!("missing <you.wav>"))?,
    );
    let others = PathBuf::from(
        args.get(1)
            .ok_or_else(|| anyhow::anyhow!("missing <others.wav>"))?,
    );
    let folder =
        PathBuf::from(flag(args, "--folder").ok_or_else(|| anyhow::anyhow!("missing --folder"))?);
    let (tx, _rx) = mpsc::channel();
    let (platform, _tray) = platform::detect(tx)?;
    let staging = staging()?;
    let meetings = Meetings::new(MeetingDeps {
        capture: Arc::new(FileMeeting {
            you: you.clone(),
            others: others.clone(),
        }),
        secrets: secrets(args, &platform),
        openrouter: OpenRouter::new(platform.transport.clone()),
        staging: staging.clone(),
        notify: Arc::new(|| {}),
    });
    let started = Instant::now();
    meetings
        .start(None, vocabulary::seed(), folder.clone())
        .map_err(|m| anyhow::anyhow!(m))?;
    meetings.stop();
    let finished = meetings.wait_idle(Duration::from_secs(600));
    let out = json!({
        "session": platform.session,
        "audio_source": "injected WAV files for You and Others (capture replaced)",
        "finished": finished,
        "wall_ms": started.elapsed().as_millis() as u64,
        "finish": format!("{:?}", meetings.last_finish()),
        "published": meetings.last_published().map(|p| p.display().to_string()),
        "recoverable": meetings.recoverable().iter().map(|m| format!("{:?}", m.kind)).collect::<Vec<_>>(),
        "staging_root": staging.root().display().to_string(),
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

fn meeting_retry(args: &[String]) -> anyhow::Result<()> {
    let folder =
        PathBuf::from(flag(args, "--folder").ok_or_else(|| anyhow::anyhow!("missing --folder"))?);
    if std::env::var_os("CANTRIP_STAGING").is_none() {
        anyhow::bail!("meeting-retry needs CANTRIP_STAGING (the staging root to recover)");
    }
    let (tx, _rx) = mpsc::channel();
    let (platform, _tray) = platform::detect(tx)?;
    let staging = staging()?;
    let meetings = Meetings::new(MeetingDeps {
        capture: Arc::new(FileMeeting {
            you: PathBuf::new(),
            others: PathBuf::new(),
        }),
        secrets: secrets(args, &platform),
        openrouter: OpenRouter::new(platform.transport.clone()),
        staging: staging.clone(),
        notify: Arc::new(|| {}),
    });
    let mut runs = Vec::new();
    for item in meetings.recoverable() {
        meetings.retry(&item.id, folder.clone());
        let finished = meetings.wait_idle(Duration::from_secs(600));
        runs.push(json!({
            "kind_before": format!("{:?}", item.kind),
            "finished": finished,
            "finish": format!("{:?}", meetings.last_finish()),
            "published": meetings.last_published().map(|p| p.display().to_string()),
        }));
    }
    let out = json!({
        "session": platform.session,
        "retries": runs,
        "recoverable_after": meetings.recoverable().iter().map(|m| format!("{:?}", m.kind)).collect::<Vec<_>>(),
        "staging_root": staging.root().display().to_string(),
    });
    println!("{}", serde_json::to_string_pretty(&out)?);
    Ok(())
}

/// The OpenRouter key from the environment (verification hook only).
struct EnvKey;

impl SecretStore for EnvKey {
    fn get_key(&self) -> Result<Option<String>, SecretError> {
        Ok(std::env::var("OPENROUTER_API_KEY")
            .ok()
            .filter(|k| !k.is_empty()))
    }
    fn set_key(&self, _: &str) -> Result<(), SecretError> {
        Err(SecretError::Unavailable("read-only".into()))
    }
    fn delete_key(&self) -> Result<(), SecretError> {
        Err(SecretError::Unavailable("read-only".into()))
    }
}

/// A "microphone" that yields a recorded WAV file.
struct FileRecorder(PathBuf);

struct FileRecording {
    dest: PathBuf,
}

impl Recorder for FileRecorder {
    fn devices(&self) -> Vec<(String, String)> {
        vec![("file".into(), "Injected WAV".into())]
    }
    fn start(&self, _: Option<&str>, wav_path: &Path) -> Result<Box<dyn Recording>, MicError> {
        if !self.0.is_file() {
            return Err(MicError::Unavailable("no such WAV".into()));
        }
        let copy = || -> std::io::Result<()> {
            let mut source = std::fs::File::open(&self.0)?;
            let mut dest = std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(wav_path)?;
            std::io::copy(&mut source, &mut dest)?;
            dest.sync_all()
        };
        copy().map_err(|_| MicError::Unavailable("Cannot stage injected WAV".into()))?;
        Ok(Box::new(FileRecording {
            dest: wav_path.to_path_buf(),
        }))
    }
}

impl Recording for FileRecording {
    fn level(&self) -> f32 {
        0.0
    }
    fn stop(self: Box<Self>) -> Result<PathBuf, String> {
        cantrip_core::wav::repair_tape(&self.dest).map_err(|e| e.to_string())?;
        Ok(self.dest)
    }
}

/// A meeting "capture" that yields two recorded WAV files on one clock.
struct FileMeeting {
    you: PathBuf,
    others: PathBuf,
}

struct FileMeetingRecording {
    sources: (PathBuf, PathBuf),
    dests: (PathBuf, PathBuf),
    started: Instant,
}

impl MeetingCapture for FileMeeting {
    fn start(
        &self,
        _: Option<&str>,
        you_path: &Path,
        others_path: &Path,
    ) -> Result<Box<dyn MeetingRecording>, String> {
        Ok(Box::new(FileMeetingRecording {
            sources: (self.you.clone(), self.others.clone()),
            dests: (you_path.to_path_buf(), others_path.to_path_buf()),
            started: Instant::now(),
        }))
    }
}

impl MeetingRecording for FileMeetingRecording {
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
    fn stop(self: Box<Self>) -> Result<MeetingTracks, String> {
        std::fs::copy(&self.sources.0, &self.dests.0).map_err(|e| e.to_string())?;
        std::fs::copy(&self.sources.1, &self.dests.1).map_err(|e| e.to_string())?;
        Ok(MeetingTracks {
            you: self.dests.0,
            others: self.dests.1,
            you_offset_ms: 0,
            others_offset_ms: 0,
        })
    }
}

// ───────────────────── control of the running app (IPC) ─────────────────────

/// Send one IPC line to the running app.
pub fn remote(line: &str) -> anyhow::Result<()> {
    match crate::ipc::send(line)? {
        true => Ok(()),
        false => anyhow::bail!("Cantrip is not running"),
    }
}

/// `cantrip quit`: ask the running app to quit and wait until it has.
pub fn quit() -> anyhow::Result<()> {
    if !crate::ipc::send("quit")? {
        anyhow::bail!("Cantrip is not running");
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(100));
        if !matches!(crate::ipc::query("status"), Ok(Some(_))) {
            println!("Cantrip quit");
            return Ok(());
        }
    }
    anyhow::bail!("Cantrip did not quit within 8 s")
}

/// The HUD's state name (`LoudError`, `Listening`, …), never its payload.
fn hud_kind(hud: &cantrip_core::surface::Hud) -> String {
    let debug = format!("{hud:?}");
    debug
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_string()
}

/// The running app's `status` reply. Never transcript text (a live partial
/// is reported as `Listening`), clipboard contents or keys.
pub fn status_json(control: &dyn cantrip_core::app::Control, session: &str) -> serde_json::Value {
    use cantrip_core::app::KeyState;
    use cantrip_core::surface::Hud;
    let snap = control.snapshot();
    let text = match &snap.hud {
        Hud::LiveInput { microphone, .. } => format!("Listening · {microphone}"),
        hud => crate::ui::hud::describe(hud),
    };
    json!({
        "running": true,
        "version": env!("CARGO_PKG_VERSION"),
        "pid": std::process::id(),
        "session": session,
        "status": snap.status,
        "dictating": snap.dictating,
        "meeting_active": snap.meeting_active,
        "hud": {
            "state": hud_kind(&snap.hud),
            "visible": snap.hud != Hud::Hidden,
            "text": text,
            "dismissible": snap.hud.is_dismissible(),
            "dwell_ms": snap.hud.dwell_ms(),
        },
        "recovery_count": snap.recovery.iter().count() + snap.other_takes.len(),
        "recovery_newest": snap.recovery.as_ref().map(|r| &r.text),
        "has_last_dictation": snap.has_last_dictation,
        "openrouter_key": match snap.key {
            KeyState::Saved => "saved",
            KeyState::NotSet => "not-set",
            KeyState::Error(_) => "error",
        },
        "local_stt": crate::models::status_json(),
        "tray_menu": crate::platform::tray_menu_labels(),
        "ui": crate::ui::state_json(),
        "socket": crate::ipc::socket_path(),
    })
}

/// `cantrip status [--json]`.
pub fn status(as_json: bool) -> anyhow::Result<()> {
    let value = match crate::ipc::query("status")? {
        Some(reply) => serde_json::from_str(&reply)?,
        None => json!({
            "running": false,
            "version": env!("CARGO_PKG_VERSION"),
            "local_stt": crate::models::status_json(),
            "socket": crate::ipc::socket_path(),
        }),
    };
    if as_json {
        println!("{value}");
        return Ok(());
    }
    let get = |p: &str| value.pointer(p).cloned().unwrap_or(serde_json::Value::Null);
    if value["running"] != true {
        println!("Cantrip is not running");
    } else {
        println!(
            "Cantrip {} (pid {}, {}) · {}",
            get("/version").as_str().unwrap_or("?"),
            get("/pid"),
            get("/session").as_str().unwrap_or("?"),
            get("/status").as_str().unwrap_or("?")
        );
        println!(
            "HUD: {} {}{}",
            get("/hud/state").as_str().unwrap_or("?"),
            get("/hud/text").as_str().unwrap_or(""),
            if get("/hud/dismissible") == true {
                " (dismissible)"
            } else {
                ""
            }
        );
        println!(
            "Popover: {} · Settings: {} · recovery rows: {}",
            if get("/ui/popover_open") == true {
                "open"
            } else {
                "closed"
            },
            if get("/ui/settings_open") == true {
                "open"
            } else {
                "closed"
            },
            get("/recovery_count")
        );
    }
    println!(
        "Local speech: {} · ready: {} · {}",
        get("/local_stt/backend").as_str().unwrap_or("none"),
        get("/local_stt/ready"),
        get("/local_stt/model_dir").as_str().unwrap_or("")
    );
    Ok(())
}

/// `cantrip snapshot-ui <dir>`: the running app saves PNGs of its own
/// windows and `snapshot.json` into `dir`; prints the manifest.
pub fn snapshot_ui(args: &[String]) -> anyhow::Result<()> {
    let dir = args
        .first()
        .ok_or_else(|| anyhow::anyhow!("usage: cantrip snapshot-ui <dir>"))?;
    std::fs::create_dir_all(dir)?;
    let dir = std::fs::canonicalize(dir)?;
    let manifest = dir.join("snapshot.json");
    // Only our own manifest is ever replaced.
    match std::fs::remove_file(&manifest) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    remote(&format!("snapshot-ui {}", dir.display()))?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(8) {
        if let Ok(text) = std::fs::read_to_string(&manifest) {
            if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
                print!("{text}");
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("no snapshot within 8 s")
}

/// `cantrip transcribe <wav> [--clipboard] [--json] [--linger <ms>]`:
/// on-device transcription of a WAV file with the app's own local engine
/// (Parakeet; no key, no network). The text goes to stdout (and, with
/// `--clipboard`, onto the clipboard, read back to verify). `--linger`
/// keeps the process (an X11 clipboard owner) alive afterwards.
pub fn transcribe(args: &[String]) -> anyhow::Result<()> {
    const USAGE: &str = "usage: cantrip transcribe <wav> [--clipboard] [--json] [--linger <ms>]";
    let mut wav = None;
    let (mut clipboard, mut as_json, mut linger) = (false, false, 0u64);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--clipboard" => clipboard = true,
            "--json" => as_json = true,
            "--linger" => {
                linger = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or_else(|| anyhow::anyhow!(USAGE))?
            }
            path if wav.is_none() && !path.starts_with("--") => wav = Some(PathBuf::from(path)),
            _ => anyhow::bail!(USAGE),
        }
    }
    let wav = wav.ok_or_else(|| anyhow::anyhow!(USAGE))?;
    let audio_secs = crate::models::read_wav_16k_mono(&wav)
        .map(|s| s.len() as f64 / 16_000.0)
        .map_err(|e| anyhow::anyhow!(e))?;
    let local = platform::local_speech();
    let started = Instant::now();
    let (text, backend) = local
        .transcribe_file(&wav)
        .map_err(|e| anyhow::anyhow!(e))?;
    let ms = started.elapsed().as_millis() as u64;
    let mut on_clipboard = None;
    if clipboard {
        let clip = platform::clipboard();
        let ok = clip.write_text(&text, false).is_ok()
            && clip.snapshot().is_some_and(|snap| {
                snap.items
                    .iter()
                    .flatten()
                    .any(|(_, bytes)| bytes.as_slice() == text.as_bytes())
            });
        on_clipboard = Some(ok);
    }
    if as_json {
        println!(
            "{}",
            json!({
                "text": text,
                "backend": backend.name(),
                "audio_secs": audio_secs,
                "transcribe_ms": ms,
                "realtime_factor": if audio_secs > 0.0 { ms as f64 / 1000.0 / audio_secs } else { 0.0 },
                "clipboard_verified": on_clipboard,
            })
        );
    } else {
        println!("{text}");
        eprintln!(
            "[cantrip] {} · {audio_secs:.1}s audio in {ms} ms{}",
            backend.name(),
            match on_clipboard {
                Some(true) => " · on the clipboard (verified)",
                Some(false) => " · clipboard write NOT verified",
                None => "",
            }
        );
    }
    if linger > 0 {
        std::thread::sleep(Duration::from_millis(linger));
    }
    if on_clipboard == Some(false) {
        anyhow::bail!("clipboard write not verified");
    }
    Ok(())
}
