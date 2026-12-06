//! One take end to end with fakes: pipeline, fallback, gate and retention.
mod support;

use cantrip_core::dictation::*;
use cantrip_core::ports::*;
use cantrip_core::speech::{Mode, OpenRouter};
use cantrip_core::surface::{CopyReason, Hud, HudNote};
use cantrip_core::tape::{TakeState, TapeStore};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::*;

struct Rig {
    d: Dictation,
    desktop: Arc<FakeDesktop>,
    clip: Arc<FakeClipboard>,
    transport: Arc<FakeTransport>,
    local: Arc<FakeLocal>,
    recorder: Arc<FakeRecorder>,
    tapes: TapeStore,
    _dir: tempfile::TempDir,
}

fn rig_with(
    transport: Arc<FakeTransport>,
    secrets: Arc<FakeSecrets>,
    local: LocalAvailability,
) -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let tapes = TapeStore::open(&dir.path().join("takes")).unwrap();
    let desktop = FakeDesktop::new(target_a());
    let clip = FakeClipboard::new();
    *desktop.clipboard.lock().unwrap() = Some(clip.clone());
    let local = FakeLocal::new(local);
    let recorder = FakeRecorder::new();
    let deps = DictationDeps {
        recorder: recorder.clone(),
        desktop: desktop.clone(),
        clipboard: clip.clone(),
        secrets,
        local: local.clone(),
        openrouter: OpenRouter::with_base(transport.clone(), "http://stub"),
        tapes: tapes.clone(),
        alarm: Arc::new(SilentAlarm),
        notify: Arc::new(|| {}),
    };
    Rig {
        d: Dictation::new(deps),
        desktop,
        clip,
        transport,
        local,
        recorder,
        tapes,
        _dir: dir,
    }
}

fn rig(transport: Arc<FakeTransport>) -> Rig {
    rig_with(
        transport,
        FakeSecrets::with_key(),
        LocalAvailability::NoOnDeviceEnglish,
    )
}

fn cfg(mode: Mode, post: bool) -> TakeConfig {
    TakeConfig {
        mode,
        post_processing: post,
        vocabulary: vec!["Scry".into()],
        microphone: None,
        microphone_name: None,
    }
}

fn take(r: &Rig, c: TakeConfig) {
    r.d.start(c);
    assert!(r.d.recording());
    assert_eq!(r.d.hud(), Hud::Listening);
    std::thread::sleep(Duration::from_millis(30));
    r.d.stop();
    assert!(r.d.wait_idle(Duration::from_secs(10)));
}

/// Takes that need recovery (failed, not delivered, interrupted, cancelled).
fn staged(r: &Rig) -> usize {
    recoverable(r).len()
}

fn recoverable(r: &Rig) -> Vec<cantrip_core::tape::Take> {
    r.tapes
        .list()
        .into_iter()
        .filter(|t| t.state.needs_recovery())
        .collect()
}

/// Every retained take's WAV on the tape.
fn wavs(r: &Rig) -> usize {
    std::fs::read_dir(r.tapes.root())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".wav"))
        .count()
}

/// The single take's record.
fn only_take(r: &Rig) -> cantrip_core::tape::Take {
    let all = r.tapes.list();
    assert_eq!(all.len(), 1, "{all:?}");
    all.into_iter().next().unwrap()
}

#[test]
fn clean_take_rewrites_inserts_and_deletes_audio() {
    let r = rig(speech("um open scrum", || {
        ok(&chat_json("Open Scry.", "stop"))
    }));
    take(&r, cfg(Mode::Clean, true));
    assert_eq!(r.desktop.field_text(), "Hello Open Scry.");
    assert_eq!(r.d.hud(), Hud::Inserted);
    assert_eq!(r.d.last_text().as_deref(), Some("Open Scry."));
    assert_eq!(wavs(&r), 1, "delivered audio stays on the tape");
    let t = only_take(&r);
    assert_eq!(
        t.state,
        TakeState::Delivered {
            outcome: "Confirmed".into()
        }
    );
    assert!(t.delivered && !t.incident, "a clean take may expire later");
    assert_eq!(t.duration_ms, 1000);
    assert_eq!(t.chunks.len(), 1);
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(r.tapes.audio_path(&t.id))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600, "the tape is owner-only");
    let tb = &r.transport.bodies("/audio/transcriptions")[0];
    assert_eq!(tb["keyterms"], serde_json::json!(["Scry"]));
    assert_eq!(tb["provider"]["data_collection"], "deny");
    assert!(tb.get("response_format").is_none());
    let rb = &r.transport.bodies("/chat/completions")[0];
    assert_eq!(rb["provider"]["data_collection"], "deny");
    assert!(rb["messages"][0]["content"]
        .as_str()
        .unwrap()
        .starts_with("You clean up dictated text."));
    let rep = r.d.last_report().unwrap();
    assert_eq!(rep.outcome, "Confirmed");
    assert_eq!(rep.chars, 10);
}

#[test]
fn raw_and_post_processing_off_never_call_the_llm() {
    for c in [
        cfg(Mode::Raw, true),
        cfg(Mode::Clean, false),
        cfg(Mode::Elevated, false),
    ] {
        let r = rig(speech("raw words", || panic!("LLM must not be called")));
        take(&r, c);
        assert_eq!(r.transport.count("/chat/completions"), 0);
        assert_eq!(r.desktop.field_text(), "Hello raw words");
    }
}

#[test]
fn elevated_uses_its_prompt() {
    let r = rig(speech("so basically ship it", || {
        ok(&chat_json("Ship it.", "stop"))
    }));
    take(&r, cfg(Mode::Elevated, true));
    let rb = &r.transport.bodies("/chat/completions")[0];
    assert!(rb["messages"][0]["content"]
        .as_str()
        .unwrap()
        .starts_with("You rewrite dictated text into crisp"));
    assert_eq!(r.desktop.field_text(), "Hello Ship it.");
}

#[test]
fn rewrite_failures_deliver_raw_with_cleanup_skipped() {
    let cases: Vec<Box<dyn Fn() -> Result<HttpReply, TransportError> + Send + Sync>> = vec![
        Box::new(|| status(500)),
        Box::new(|| ok(&chat_json("", "stop"))),
        Box::new(|| ok(&chat_json("Cut of", "length"))),
        Box::new(|| Err(TransportError::Failed("reset".into()))),
    ];
    for case in cases {
        let r = rig(speech("raw words", case));
        take(&r, cfg(Mode::Clean, true));
        assert_eq!(r.desktop.field_text(), "Hello raw words");
        assert_eq!(r.d.hud(), Hud::RawCleanupSkipped);
        assert_eq!(wavs(&r), 1);
        assert!(only_take(&r).incident, "a warning protects the take");
    }
}

/// Raw fallback on a copy-only or unconfirmed take: the HUD shows the
/// delivery outcome *and* `Raw (cleanup skipped)`, Raw is what is delivered,
/// and the clipboard claim still drops on a foreign copy.
#[test]
fn raw_fallback_on_copy_only_takes_shows_both_outcome_and_cleanup_skipped() {
    type Rewrite = Box<dyn Fn() -> Result<HttpReply, TransportError> + Send + Sync>;
    let rewrites = || -> Vec<Rewrite> {
        vec![
            Box::new(|| status(500)),
            Box::new(|| ok(&chat_json("", "stop"))),
            Box::new(|| ok(&chat_json("Cut of", "length"))),
            Box::new(|| Err(TransportError::Failed("reset".into()))),
        ]
    };
    // Uncertain target (nothing identifiable captured at start).
    for rw in rewrites() {
        let r = rig(speech("raw words", rw));
        *r.desktop.capture.lock().unwrap() = None;
        take(&r, cfg(Mode::Clean, true));
        let hud = r.d.hud();
        assert_eq!(hud.text(), "Copied — target uncertain");
        assert_eq!(hud.note(), Some("Raw (cleanup skipped)"));
        assert_eq!(hud.claim(), Some("Text is on the clipboard"));
        assert_eq!(
            hud,
            Hud::Noted {
                outcome: Box::new(Hud::Copied {
                    reason: CopyReason::TargetUncertain,
                    on_clipboard: true
                }),
                note: HudNote::RawCleanupSkipped
            }
        );
        assert_eq!(r.clip.text().as_deref(), Some("raw words"), "Raw copied");
        assert!(r.desktop.events().is_empty(), "copy-only: zero key events");
        assert_eq!(wavs(&r), 1);
        // Sticky claim drop still works under the combined state.
        r.clip.external_copy("raw words", false);
        let hud = r.d.hud();
        assert_eq!(hud.claim(), Some("Use Copy last dictation"));
        assert_eq!(hud.note(), Some("Raw (cleanup skipped)"));
        assert_eq!(r.d.hud().claim(), Some("Use Copy last dictation"));
    }
    // Focus changed between start and delivery.
    for rw in rewrites() {
        let r = rig(speech("raw words", rw));
        *r.desktop.focus.lock().unwrap() = Some(focus_b());
        take(&r, cfg(Mode::Elevated, true));
        let hud = r.d.hud();
        assert_eq!(hud.text(), "Copied — focus changed");
        assert_eq!(hud.note(), Some("Raw (cleanup skipped)"));
        assert_eq!(r.clip.text().as_deref(), Some("raw words"));
    }
    // Even the copy failed: Not delivered, still noted.
    let r = rig(speech("raw words", || status(500)));
    *r.desktop.capture.lock().unwrap() = None;
    *r.clip.fail_writes.lock().unwrap() = true;
    take(&r, cfg(Mode::Clean, true));
    assert_eq!(
        r.d.hud(),
        HudNote::RawCleanupSkipped.with(Hud::NotDelivered)
    );
    assert_eq!(staged(&r), 1);
}

#[test]
fn rewrite_timeout_on_an_uncertain_target_shows_both_after_four_seconds() {
    let r = rig(speech("raw words", || {
        std::thread::sleep(Duration::from_secs(6));
        ok(&chat_json("late", "stop"))
    }));
    *r.desktop.capture.lock().unwrap() = None;
    take(&r, cfg(Mode::Clean, true));
    let hud = r.d.hud();
    assert_eq!(hud.text(), "Copied — target uncertain");
    assert_eq!(hud.note(), Some("Raw (cleanup skipped)"));
    assert_eq!(r.clip.text().as_deref(), Some("raw words"));
}

#[test]
fn successful_rewrite_on_a_copy_only_take_has_no_note() {
    let r = rig(speech("raw words", || ok(&chat_json("Raw words.", "stop"))));
    *r.desktop.capture.lock().unwrap() = None;
    take(&r, cfg(Mode::Clean, true));
    let hud = r.d.hud();
    assert_eq!(hud.text(), "Copied — target uncertain");
    assert_eq!(hud.note(), None);
    assert_eq!(r.clip.text().as_deref(), Some("Raw words."));
}

#[test]
fn retry_with_raw_fallback_says_so_beside_the_recovered_copy() {
    let flaky = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let f2 = flaky.clone();
    let t = FakeTransport::new(move |url, _| {
        if url.ends_with("/audio/transcriptions") {
            if f2.swap(false, Ordering::SeqCst) {
                return status(503);
            }
            return ok(&transcript_json("recovered words"));
        }
        status(500)
    });
    let r = rig(t);
    take(&r, cfg(Mode::Clean, true));
    let id = recoverable(&r)[0].id.clone();
    assert!(r.d.retranscribe(&id, cfg(Mode::Clean, true)));
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    assert_eq!(r.clip.text().as_deref(), Some("recovered words"));
    let hud = r.d.hud();
    assert_eq!(hud.text(), RETRY_COPIED);
    assert_eq!(hud.note(), Some("Raw (cleanup skipped)"));
}

#[test]
fn rewrite_timeout_delivers_raw_after_four_seconds() {
    let r = rig(speech("raw words", || {
        std::thread::sleep(Duration::from_secs(6));
        ok(&chat_json("late", "stop"))
    }));
    r.d.start(cfg(Mode::Clean, true));
    std::thread::sleep(Duration::from_millis(20));
    let t = Instant::now();
    r.d.stop();
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    assert!(
        t.elapsed() < Duration::from_millis(4700),
        "{:?}",
        t.elapsed()
    );
    assert_eq!(r.desktop.field_text(), "Hello raw words");
    assert_eq!(r.d.hud(), Hud::RawCleanupSkipped);
}

#[test]
fn no_key_refuses_without_any_request_and_keeps_audio() {
    for (avail, fix) in [
        (
            LocalAvailability::NotAuthorized,
            cantrip_core::offline::FIX_ALLOW,
        ),
        (
            LocalAvailability::NoOnDeviceEnglish,
            cantrip_core::offline::FIX_NO_ON_DEVICE,
        ),
    ] {
        let t = speech("x", || panic!("no request without a key"));
        let r = rig_with(t, FakeSecrets::none(), avail);
        take(&r, cfg(Mode::Clean, true));
        assert_eq!(r.transport.total(), 0);
        assert_eq!(r.d.hud(), Hud::NotTranscribed(fix.into()));
        assert_eq!(staged(&r), 1);
        assert!(r.tapes.audio_path(&recoverable(&r)[0].id).exists());
        assert!(r.desktop.events().is_empty());
        assert_eq!(r.local.runs.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn no_key_with_ready_on_device_recognition_delivers_raw_on_device() {
    let t = speech("x", || panic!("no request without a key"));
    let r = rig_with(t, FakeSecrets::none(), LocalAvailability::Ready);
    take(&r, cfg(Mode::Clean, true));
    assert_eq!(r.transport.total(), 0);
    assert_eq!(r.desktop.field_text(), "Hello local words");
    assert_eq!(r.d.hud(), Hud::OnDevice);
    assert_eq!(wavs(&r), 1);
}

#[test]
fn offline_network_enters_the_local_gate() {
    let t = FakeTransport::new(|_, _| Err(TransportError::Offline("dns".into())));
    let r = rig_with(t, FakeSecrets::with_key(), LocalAvailability::Ready);
    take(&r, cfg(Mode::Clean, true));
    assert_eq!(r.local.runs.load(Ordering::SeqCst), 1);
    assert_eq!(r.desktop.field_text(), "Hello local words");
}

#[test]
fn cloud_error_or_empty_keeps_audio_and_never_runs_local() {
    for t in [
        FakeTransport::new(|_, _| status(500)),
        FakeTransport::new(|_, _| ok(&transcript_json(""))),
        FakeTransport::new(|_, _| Err(TransportError::Failed("reset".into()))),
    ] {
        let r = rig_with(t, FakeSecrets::with_key(), LocalAvailability::Ready);
        take(&r, cfg(Mode::Clean, true));
        assert_eq!(r.local.checks.load(Ordering::SeqCst), 0);
        assert!(matches!(r.d.hud(), Hud::NotTranscribed(_)));
        let items = recoverable(&r);
        assert_eq!(items.len(), 1);
        assert!(matches!(items[0].state, TakeState::Failed { .. }));
        assert!(items[0].incident);
        assert!(r.tapes.audio_path(&items[0].id).exists());
        assert!(r.desktop.events().is_empty());
    }
}

#[test]
fn secret_store_error_is_not_no_key() {
    let t = speech("x", || panic!("no rewrite"));
    let r = rig_with(t, FakeSecrets::broken(), LocalAvailability::Ready);
    take(&r, cfg(Mode::Clean, true));
    assert_eq!(r.transport.total(), 0);
    assert_eq!(
        r.local.checks.load(Ordering::SeqCst),
        0,
        "never local on a keyring error"
    );
    assert_eq!(r.d.hud(), Hud::NotTranscribed(FIX_KEY_UNREADABLE.into()));
    assert_eq!(staged(&r), 1);
}

#[test]
fn escape_keeps_the_tape_and_a_late_response_is_never_delivered() {
    let r = rig(FakeTransport::new(|url, _| {
        if url.ends_with("/audio/transcriptions") {
            std::thread::sleep(Duration::from_millis(300));
        }
        ok(&transcript_json("late words"))
    }));
    // Escape while recording.
    r.d.start(cfg(Mode::Raw, true));
    r.d.cancel();
    assert_eq!(r.d.hud(), Hud::Hidden);
    assert!(!r.d.busy());
    let t = only_take(&r);
    assert_eq!(t.state, TakeState::Cancelled);
    assert!(t.incident);
    assert!(r.tapes.audio_path(&t.id).exists(), "the tape is kept");
    assert_eq!(t.duration_ms, 1000);
    // Escape while transcribing.
    r.d.start(cfg(Mode::Raw, true));
    std::thread::sleep(Duration::from_millis(20));
    r.d.stop();
    std::thread::sleep(Duration::from_millis(100));
    r.d.cancel();
    assert_eq!(r.d.hud(), Hud::Hidden);
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        r.desktop.events().is_empty(),
        "cancelled take never delivered"
    );
    assert_eq!(r.clip.writes.load(Ordering::SeqCst), 0);
    assert_eq!(r.d.last_text(), None);
    assert_eq!(r.d.hud(), Hud::Hidden);
    assert_eq!(wavs(&r), 2);
    assert!(r
        .tapes
        .list()
        .iter()
        .all(|t| t.state == TakeState::Cancelled));
    // A cancelled take is Re-Transcribed from its original recording.
    let id = r.tapes.list()[0].id.clone();
    let before = std::fs::read(r.tapes.audio_path(&id)).unwrap();
    assert!(r.d.retranscribe(&id, cfg(Mode::Raw, true)));
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    assert_eq!(r.clip.text().as_deref(), Some("late words"));
    assert_eq!(std::fs::read(r.tapes.audio_path(&id)).unwrap(), before);
}

#[test]
fn copied_and_unconfirmed_takes_keep_audio_and_are_protected() {
    let r = rig(speech("words", || panic!()));
    *r.desktop.focus.lock().unwrap() = Some(focus_b());
    take(&r, cfg(Mode::Raw, true));
    assert!(matches!(
        r.d.hud(),
        Hud::Copied {
            on_clipboard: true,
            ..
        }
    ));
    let t = only_take(&r);
    assert!(t.delivered && t.incident, "a warned delivery is protected");
    assert!(r.tapes.audio_path(&t.id).exists());

    let r = rig(speech("words", || panic!()));
    *r.desktop.focus.lock().unwrap() = Some(focus_b());
    *r.clip.fail_writes.lock().unwrap() = true;
    take(&r, cfg(Mode::Raw, true));
    assert_eq!(r.d.hud(), Hud::NotDelivered);
    let items = recoverable(&r);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].state, TakeState::NotDelivered);
    assert!(r.tapes.audio_path(&items[0].id).exists());
    assert_eq!(
        r.d.last_text().as_deref(),
        Some("words"),
        "Copy last dictation still holds it"
    );
}

#[test]
fn hud_claim_drops_while_visible() {
    let r = rig(speech("words", || panic!()));
    *r.desktop.focus.lock().unwrap() = Some(focus_b());
    take(&r, cfg(Mode::Raw, true));
    assert_eq!(r.d.hud().claim(), Some("Text is on the clipboard"));
    r.clip.external_copy("words", false); // same text, different owner
    assert_eq!(r.d.hud().claim(), Some("Use Copy last dictation"));
    assert_eq!(r.d.hud().claim(), Some("Use Copy last dictation"));
}

#[test]
fn retranscribe_copies_only_and_keeps_the_original() {
    let flaky = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let f2 = flaky.clone();
    let t = FakeTransport::new(move |url, _| {
        if url.ends_with("/audio/transcriptions") {
            if f2.swap(false, Ordering::SeqCst) {
                return status(503);
            }
            return ok(&transcript_json("recovered words"));
        }
        ok(&chat_json("Recovered words.", "stop"))
    });
    let r = rig(t);
    take(&r, cfg(Mode::Clean, true));
    let items = recoverable(&r);
    assert_eq!(items.len(), 1);
    let before = std::fs::read(r.tapes.audio_path(&items[0].id)).unwrap();
    assert!(r.d.retranscribe(&items[0].id, cfg(Mode::Clean, true)));
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    assert!(
        r.desktop.events().is_empty(),
        "Retry never inserts or pastes"
    );
    assert_eq!(r.clip.text().as_deref(), Some("Recovered words."));
    assert_eq!(r.d.hud(), Hud::Notice(RETRY_COPIED.into()));
    let t = only_take(&r);
    assert_eq!(
        t.state,
        TakeState::Delivered {
            outcome: "Copied".into()
        }
    );
    assert!(t.incident, "the earlier failure still protects it");
    assert_eq!(std::fs::read(r.tapes.audio_path(&t.id)).unwrap(), before);
    assert!(r.d.copy_last());
    // A delivered take can be Re-Transcribed again: a new transcript.
    assert!(r.d.retranscribe(&t.id, cfg(Mode::Raw, true)));
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    assert_eq!(r.clip.text().as_deref(), Some("recovered words"));
    assert_eq!(only_take(&r).chunks.len(), 1);
}

#[test]
fn delete_is_the_explicit_removal_of_a_take() {
    let r = rig(FakeTransport::new(|_, _| status(500)));
    take(&r, cfg(Mode::Raw, true));
    let id = recoverable(&r)[0].id.clone();
    r.d.delete(&id).unwrap();
    assert_eq!(wavs(&r), 0);
    assert!(r.tapes.list().is_empty());
}

#[test]
fn blocked_microphone_stages_nothing() {
    let r = rig(speech("x", || panic!()));
    *r.recorder.blocked.lock().unwrap() = Some(MicError::Blocked);
    r.d.start(cfg(Mode::Raw, true));
    assert_eq!(r.d.hud(), Hud::MicrophoneBlocked);
    assert!(!r.d.busy());
    assert_eq!(wavs(&r), 0, "no audio was captured, so nothing is kept");
}

/// The HUD shows `Listening` (and the UI is woken) before the durable tape
/// write, so the pill never waits on a disk flush; the take exists once started.
#[test]
fn listening_is_published_before_the_tape_write() {
    let dir = tempfile::tempdir().unwrap();
    let tapes = TapeStore::open(&dir.path().join("takes")).unwrap();
    let desktop = FakeDesktop::new(target_a());
    let clip = FakeClipboard::new();
    let recorder = FakeRecorder::new();
    let root = tapes.root().to_path_buf();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let seen2 = seen.clone();
    let deps = DictationDeps {
        recorder: recorder.clone(),
        desktop,
        clipboard: clip,
        secrets: FakeSecrets::with_key(),
        local: FakeLocal::new(LocalAvailability::NoOnDeviceEnglish),
        openrouter: OpenRouter::with_base(FakeTransport::new(|_, _| status(500)), "http://stub"),
        tapes: tapes.clone(),
        alarm: Arc::new(SilentAlarm),
        notify: Arc::new(move || {
            let n = std::fs::read_dir(&root).unwrap().count();
            seen2.lock().unwrap().push(n);
        }),
    };
    let d = Dictation::new(deps);
    d.start(cfg(Mode::Clean, true));
    assert_eq!(d.hud(), Hud::Listening);
    assert!(d.recording());
    let seen = seen.lock().unwrap().clone();
    assert_eq!(
        seen.first(),
        Some(&0),
        "first wake before the take exists: {seen:?}"
    );
    assert_eq!(tapes.list().len(), 1, "the take exists once started");
    d.cancel();
    assert_eq!(tapes.list()[0].state, TakeState::Cancelled);
}

/// Private storage failing after `Listening` was shown: the notice replaces
/// it and the take is not running.
#[test]
fn storage_failure_after_listening_shows_the_notice() {
    let r = rig(FakeTransport::new(|_, _| status(500)));
    let root = r.tapes.root().to_path_buf();
    std::fs::remove_dir_all(&root).unwrap();
    std::fs::write(&root, b"not a directory").unwrap();
    r.d.start(cfg(Mode::Clean, true));
    assert!(!r.d.recording());
    assert!(!r.d.busy());
    assert_eq!(
        r.d.hud(),
        Hud::Notice("Cannot record: private storage unavailable".into())
    );
    std::fs::remove_file(&root).unwrap();
    std::fs::create_dir(&root).unwrap();
    r.d.start(cfg(Mode::Clean, true));
    assert!(r.d.recording(), "recovers once storage works");
    r.d.cancel();
    assert_eq!(wavs(&r), 1);
}

/// A recognizer that returns too few words for long speech, or loops, is
/// rejected loudly: the take is kept and the banner names the failure.
#[test]
fn mangled_transcripts_are_rejected_loudly_and_the_tape_kept() {
    for reply in ["thank you thank you thank you thank you thank you", ""] {
        let r = rig(speech(reply, || panic!("never rewrite a rejected take")));
        take(&r, cfg(Mode::Clean, true));
        let hud = r.d.hud();
        assert!(hud.is_alarm(), "{hud:?}");
        assert!(
            hud.text().contains("no fallback provider"),
            "{}",
            hud.text()
        );
        assert!(hud.text().contains("Re-Transcribe"), "{}", hud.text());
        assert!(r.desktop.events().is_empty());
        assert_eq!(r.clip.writes.load(Ordering::SeqCst), 0);
        let t = only_take(&r);
        assert!(matches!(t.state, TakeState::Failed { .. }));
        assert!(r.tapes.audio_path(&t.id).exists());
        // The banner persists until acknowledged.
        std::thread::sleep(Duration::from_millis(50));
        assert!(r.d.hud().is_alarm());
        r.d.acknowledge_alarm();
        assert_eq!(r.d.hud(), Hud::Hidden);
    }
}

/// A long take is recognized in ≤ 5 min windows with 5 s overlap; each
/// accepted chunk is persisted, and a failure part-way keeps the earlier
/// chunks so Re-Transcribe resumes at the first unfinished one.
#[test]
fn long_takes_are_chunked_persisted_and_resumed() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let fail_third = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (c2, f2) = (calls.clone(), fail_third.clone());
    let t = FakeTransport::new(move |url, body| {
        assert!(url.ends_with("/audio/transcriptions"));
        let n = c2.fetch_add(1, Ordering::SeqCst);
        // Every request fits the window bound: ≤ 5 min of 16 kHz PCM16.
        let b64 = body["input_audio"]["data"].as_str().unwrap_or("");
        assert!(
            b64.len() as u64 <= (300 * 32_000 + 44) * 4 / 3 + 8,
            "{}",
            b64.len()
        );
        if n == 2 && f2.swap(false, Ordering::SeqCst) {
            return status(502);
        }
        ok(&transcript_json(&format!("part {n} words here and more")))
    });
    let r = rig(t);
    // An 11-minute tape on disk, recovered as an interrupted take.
    let id = "d1-long";
    r.tapes.create(id, 1, None).unwrap();
    let samples: Vec<i16> = (0..16_000 * 660)
        .map(|i| ((i as f32 * 0.07).sin() * 8000.0) as i16)
        .collect();
    std::fs::write(
        r.tapes.audio_path(id),
        cantrip_core::wav::encode_pcm16(&samples, 16_000),
    )
    .unwrap();
    let owner = r.tapes.claim().unwrap().expect("sole owner");
    assert_eq!(r.tapes.recover_interrupted(&owner).unwrap(), [id]);
    assert_eq!(r.tapes.get(id).unwrap().state, TakeState::Interrupted);
    assert!(r.d.retranscribe(id, cfg(Mode::Raw, true)));
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    // Windows: [0,300) [295,595) [590,660): the third failed.
    let t = r.tapes.get(id).unwrap();
    assert!(matches!(t.state, TakeState::Failed { .. }));
    assert_eq!(
        t.chunks
            .iter()
            .map(|c| (c.start_ms, c.end_ms))
            .collect::<Vec<_>>(),
        [(0, 300_000), (295_000, 595_000)]
    );
    assert!(r.d.hud().is_alarm());
    // Resume: only the unfinished chunk is requested.
    assert!(r.d.retranscribe(id, cfg(Mode::Raw, true)));
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    let t = r.tapes.get(id).unwrap();
    assert_eq!(t.chunks.len(), 3);
    assert_eq!(t.chunks[2].start_ms, 590_000);
    assert_eq!(t.chunks[2].end_ms, 660_000);
    assert_eq!(
        r.clip.text().as_deref(),
        Some("part 0 words here and more part 1 words here and more part 3 words here and more")
    );
}

/// Capture is never blocked by a Re-Transcribe: the shortcut cancels it
/// (nothing copied, the take back in its earlier state); it cannot start
/// while a take is live, and its take cannot be deleted meanwhile.
#[test]
fn starting_a_take_cancels_a_retranscribe_without_copying() {
    let slow = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s2 = slow.clone();
    let r = rig(FakeTransport::new(move |url, _| {
        if url.ends_with("/audio/transcriptions") && s2.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(600));
        }
        ok(&transcript_json("words"))
    }));
    take(&r, cfg(Mode::Raw, true));
    let id = only_take(&r).id;
    let before = only_take(&r).state;
    let writes = r.clip.writes.load(Ordering::SeqCst);
    slow.store(true, Ordering::SeqCst);
    assert!(r.d.retranscribe(&id, cfg(Mode::Raw, true)));
    assert!(r.d.retranscribing());
    assert!(
        !r.d.retranscribe(&id, cfg(Mode::Raw, true)),
        "one at a time"
    );
    assert!(r.d.delete(&id).is_err(), "in use");
    // The shortcut still records a new take, and the Re-Transcribe yields.
    r.d.start(cfg(Mode::Raw, true));
    assert!(r.d.recording());
    assert_eq!(r.d.hud(), Hud::Listening);
    std::thread::sleep(Duration::from_millis(900));
    assert!(!r.d.retranscribing());
    assert_eq!(r.d.hud(), Hud::Listening, "the live take's HUD is kept");
    assert_eq!(r.clip.writes.load(Ordering::SeqCst), writes, "never copied");
    assert_eq!(
        r.tapes.get(&id).unwrap().state,
        before,
        "earlier state back"
    );
    assert_eq!(
        r.tapes.get(&id).unwrap().chunks.len(),
        1,
        "delivered transcript intact"
    );
    // No Re-Transcribe starts while a take is live.
    assert!(!r.d.retranscribe(&id, cfg(Mode::Raw, true)));
    r.d.cancel();
    assert!(r.d.wait_idle(Duration::from_secs(5)));
    r.d.delete(&id).unwrap();
}

/// In a long take, a window with almost no speech energy that comes back
/// empty is accepted (the take is marked), instead of failing it forever.
#[test]
fn a_quiet_window_of_a_long_take_may_come_back_empty() {
    let n = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let n2 = n.clone();
    let r = rig(FakeTransport::new(move |_, _| {
        let i = n2.fetch_add(1, Ordering::SeqCst);
        ok(&transcript_json(if i == 1 {
            ""
        } else {
            "plenty of words in this window"
        }))
    }));
    let id = "d1-quiet";
    r.tapes.create(id, 1, None).unwrap();
    // 0–300 s speech, 300–600 s faint noise (not digital silence), 600–700 s speech.
    let mut samples: Vec<i16> = (0..16_000 * 300)
        .map(|i| ((i as f32 * 0.07).sin() * 8000.0) as i16)
        .collect();
    samples.extend((0..16_000 * 300).map(|i| (i % 7) as i16 * 3 - 9));
    samples.extend((0..16_000 * 100).map(|i| ((i as f32 * 0.07).sin() * 8000.0) as i16));
    std::fs::write(
        r.tapes.audio_path(id),
        cantrip_core::wav::encode_pcm16(&samples, 16_000),
    )
    .unwrap();
    r.tapes
        .update(id, |t| t.state = TakeState::Interrupted)
        .unwrap();
    assert!(r.d.retranscribe(id, cfg(Mode::Raw, true)));
    assert!(r.d.wait_idle(Duration::from_secs(10)));
    let t = r.tapes.get(id).unwrap();
    assert!(
        matches!(t.state, TakeState::Delivered { .. }),
        "{:?}",
        t.state
    );
    assert_eq!(t.chunks.len(), 3);
    assert!(t.incident, "an empty window marks the take");
    assert_eq!(
        n.load(Ordering::SeqCst),
        3,
        "the quiet window was still sent"
    );
}
