//! The running app's control surface, driven exactly as the UI and hotkey
//! backends drive it: shortcut events in, commands in, snapshots out.
mod support;

use cantrip_core::app::*;
use cantrip_core::dictation::DictationDeps;
use cantrip_core::meeting::{MeetingDeps, FOLDER_OVERLAP, NEED_KEY};
use cantrip_core::ports::*;
use cantrip_core::settings::Settings;
use cantrip_core::shortcut::KeyEvent;
use cantrip_core::speech::{Mode, OpenRouter};
use cantrip_core::staging::Staging;
use cantrip_core::surface::{Hud, RecoveryAction};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use support::*;

struct NoMeetingCapture;
impl MeetingCapture for NoMeetingCapture {
    fn start(
        &self,
        _: Option<&str>,
        _: &Path,
        _: &Path,
    ) -> Result<Box<dyn MeetingRecording>, String> {
        Err("no capture in this test".into())
    }
}

#[derive(Default)]
struct FakeLogin(AtomicBool);
impl LoginItem for FakeLogin {
    fn enabled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> Result<(), String> {
        self.0.store(on, Ordering::SeqCst);
        Ok(())
    }
}

struct Rig {
    app: AppCore,
    desktop: Arc<FakeDesktop>,
    clip: Arc<FakeClipboard>,
    transport: Arc<FakeTransport>,
    staging: Staging,
    settings_path: std::path::PathBuf,
    dir: tempfile::TempDir,
}

/// Writes one second of silence per track when stopped.
struct SilentMeetingCapture;
struct SilentRecording(std::path::PathBuf, std::path::PathBuf, Instant);
impl MeetingRecording for SilentRecording {
    fn elapsed(&self) -> Duration {
        self.2.elapsed()
    }
    fn stop(self: Box<Self>) -> Result<MeetingTracks, String> {
        for p in [&self.0, &self.1] {
            std::fs::write(p, cantrip_core::wav::encode_pcm16(&[0; 16_000], 16_000)).unwrap();
        }
        Ok(MeetingTracks {
            you: self.0.clone(),
            others: self.1.clone(),
            you_offset_ms: 0,
            others_offset_ms: 0,
        })
    }
}
impl MeetingCapture for SilentMeetingCapture {
    fn start(
        &self,
        _: Option<&str>,
        you: &Path,
        others: &Path,
    ) -> Result<Box<dyn MeetingRecording>, String> {
        Ok(Box::new(SilentRecording(
            you.to_path_buf(),
            others.to_path_buf(),
            Instant::now(),
        )))
    }
}

fn rig(transport: Arc<FakeTransport>, secrets: Arc<FakeSecrets>) -> Rig {
    rig_with_capture(transport, secrets, Arc::new(NoMeetingCapture))
}

fn rig_with_capture(
    transport: Arc<FakeTransport>,
    secrets: Arc<FakeSecrets>,
    capture: Arc<dyn MeetingCapture>,
) -> Rig {
    rig_in(tempfile::tempdir().unwrap(), transport, secrets, capture)
}

/// The app over `dir`: a relaunch when `dir` already holds staging.
fn rig_in(
    dir: tempfile::TempDir,
    transport: Arc<FakeTransport>,
    secrets: Arc<FakeSecrets>,
    capture: Arc<dyn MeetingCapture>,
) -> Rig {
    let staging = Staging::open(&dir.path().join("stage")).unwrap();
    let desktop = FakeDesktop::new(target_a());
    let clip = FakeClipboard::new();
    *desktop.clipboard.lock().unwrap() = Some(clip.clone());
    let clipboard = clip.clone();
    let openrouter = OpenRouter::with_base(transport.clone(), "http://stub");
    let settings_path = dir.path().join("config/settings.json");
    std::fs::create_dir_all(settings_path.parent().unwrap()).unwrap();
    let app = AppCore::new(AppDeps {
        dictation: DictationDeps {
            recorder: FakeRecorder::new(),
            desktop: desktop.clone(),
            clipboard: clip,
            secrets: secrets.clone(),
            local: FakeLocal::new(LocalAvailability::NoOnDeviceEnglish),
            openrouter: openrouter.clone(),
            staging: staging.clone(),
            notify: Arc::new(|| {}),
        },
        meeting: MeetingDeps {
            capture,
            secrets: secrets.clone(),
            openrouter,
            staging: staging.clone(),
            notify: Arc::new(|| {}),
        },
        recorder: FakeRecorder::new(),
        secrets,
        login: Arc::new(FakeLogin::default()),
        settings_path: settings_path.clone(),
        home: dir.path().to_path_buf(),
    })
    .unwrap();
    Rig {
        app,
        desktop,
        clip: clipboard,
        transport,
        staging,
        settings_path,
        dir,
    }
}

fn clean_speech() -> Arc<FakeTransport> {
    speech("open scrum and search", || {
        ok(&chat_json("Open Scry and search.", "stop"))
    })
}

fn idle(r: &Rig) {
    assert!(r.app.dictation().wait_idle(Duration::from_secs(10)));
}

#[test]
fn hold_to_talk_through_the_shortcut_inserts_the_rewrite() {
    let r = rig(clean_speech(), FakeSecrets::with_key());
    let t = Instant::now();
    r.app.on_key(KeyEvent::Pressed(t));
    assert_eq!(r.app.snapshot().hud, Hud::Listening);
    assert!(r.app.wants_escape());
    r.app
        .on_key(KeyEvent::Released(t + Duration::from_millis(450)));
    idle(&r);
    assert_eq!(r.app.snapshot().hud, Hud::Inserted);
    assert!(!r.app.wants_escape(), "a passive pill never grabs Escape");
    assert!(r.desktop.field_text().contains("Open Scry and search."));
    assert!(r.app.snapshot().has_last_dictation);
    assert!(r
        .app
        .snapshot()
        .recovery
        .unwrap()
        .text
        .ends_with("delivered"));
}

#[test]
fn tap_starts_and_the_next_press_stops() {
    let r = rig(clean_speech(), FakeSecrets::with_key());
    let t = Instant::now();
    r.app.on_key(KeyEvent::Pressed(t));
    r.app
        .on_key(KeyEvent::Released(t + Duration::from_millis(120)));
    assert!(r.app.dictation().recording(), "a tap keeps recording");
    r.app.on_key(KeyEvent::Pressed(t + Duration::from_secs(3)));
    r.app
        .on_key(KeyEvent::Released(t + Duration::from_millis(3100)));
    idle(&r);
    assert_eq!(r.desktop.inserts(), 1);
}

#[test]
fn escape_while_transcribing_preserves_the_take() {
    let t = FakeTransport::new(|url, _| {
        std::thread::sleep(Duration::from_millis(400));
        if url.ends_with("/audio/transcriptions") {
            ok(&transcript_json("late words"))
        } else {
            ok(&chat_json("Late words.", "stop"))
        }
    });
    let r = rig(t, FakeSecrets::with_key());
    let now = Instant::now();
    r.app.on_key(KeyEvent::Pressed(now));
    r.app
        .on_key(KeyEvent::Released(now + Duration::from_millis(500)));
    std::thread::sleep(Duration::from_millis(50));
    assert!(r.app.wants_escape(), "Escape is grabbed while transcribing");
    r.app.on_key(KeyEvent::Escape);
    idle(&r);
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(r.desktop.inserts() + r.desktop.pastes(), 0);
    assert!(r
        .app
        .snapshot()
        .recovery
        .unwrap()
        .text
        .ends_with("cancelled"));
    assert_eq!(r.app.snapshot().hud, Hud::Hidden);
    assert!(!r.app.wants_escape());
}

#[test]
fn failed_take_shows_one_recovery_row_and_confirmed_discard_clears_it() {
    let r = rig(
        FakeTransport::new(|_, _| status(500)),
        FakeSecrets::with_key(),
    );
    assert!(r.app.snapshot().recovery.is_none());
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::ToggleDictation);
    idle(&r);
    let row = r
        .app
        .snapshot()
        .recovery
        .expect("staged item shows the row");
    assert!(row.text.starts_with("Dictation ") && row.text.ends_with(" failed"));
    assert_eq!(
        row.actions,
        vec![RecoveryAction::Retranscribe, RecoveryAction::Discard]
    );
    r.app.send(Command::Recovery {
        item_id: row.item_id,
        action: RecoveryAction::Discard,
    });
    assert!(r.app.snapshot().recovery.is_none());
    assert!(r.staging.recoverable_dictations().is_empty());
}

#[test]
fn after_restart_copy_last_and_take_copy_repaste_from_disk_with_zero_ram() {
    let r = rig(clean_speech(), FakeSecrets::with_key());
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::ToggleDictation);
    idle(&r);
    assert!(r.desktop.field_text().contains("Open Scry and search."));
    let id = r.app.snapshot().recovery.unwrap().item_id;
    let Rig { app, dir, .. } = r;
    drop(app);

    // Relaunch: new process state, no network, nothing in RAM.
    let r = rig_in(
        dir,
        FakeTransport::new(|_, _| panic!("re-paste must not hit the network")),
        FakeSecrets::with_key(),
        Arc::new(NoMeetingCapture),
    );
    assert_eq!(r.app.dictation().last_text(), None);
    let snap = r.app.snapshot();
    assert!(snap.has_last_dictation, "Copy last enabled from history");
    let row = snap.recovery.unwrap();
    assert_eq!(row.item_id, id);
    assert_eq!(
        row.actions,
        vec![
            RecoveryAction::Copy,
            RecoveryAction::Retranscribe,
            RecoveryAction::Discard
        ]
    );
    r.app.send(Command::CopyLastDictation);
    assert_eq!(r.clip.text().as_deref(), Some("Open Scry and search."));

    r.clip.external_copy("something else", false);
    r.app.send(Command::Recovery {
        item_id: id,
        action: RecoveryAction::Copy,
    });
    assert_eq!(r.clip.text().as_deref(), Some("Open Scry and search."));
    assert_eq!(r.desktop.inserts() + r.desktop.pastes(), 0, "copy only");
    assert_eq!(r.transport.total(), 0);
}

#[test]
fn copy_on_a_take_without_text_re_transcribes_it_to_the_clipboard() {
    let fail = Arc::new(AtomicBool::new(true));
    let f = fail.clone();
    let t = FakeTransport::new(move |url, _| {
        if f.load(Ordering::SeqCst) {
            status(500)
        } else if url.ends_with("/audio/transcriptions") {
            ok(&transcript_json("hello"))
        } else {
            ok(&chat_json("Hello.", "stop"))
        }
    });
    let r = rig(t, FakeSecrets::with_key());
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::ToggleDictation);
    idle(&r);
    let snap = r.app.snapshot();
    assert!(!snap.has_last_dictation, "no text anywhere yet");
    let row = snap.recovery.unwrap();
    assert!(!row.actions.contains(&RecoveryAction::Copy));
    fail.store(false, Ordering::SeqCst);
    r.app.send(Command::Recovery {
        item_id: row.item_id.clone(),
        action: RecoveryAction::Copy,
    });
    idle(&r);
    assert_eq!(r.clip.text().as_deref(), Some("Hello."));
    assert_eq!(r.desktop.inserts() + r.desktop.pastes(), 0, "copy only");
    let snap = r.app.snapshot();
    assert!(snap.has_last_dictation);
    assert!(snap
        .recovery
        .unwrap()
        .actions
        .contains(&RecoveryAction::Copy));
}

#[test]
fn retry_from_the_row_copies_and_retains_the_item() {
    let fail = Arc::new(AtomicBool::new(true));
    let f = fail.clone();
    let t = FakeTransport::new(move |url, _| {
        if f.load(Ordering::SeqCst) {
            status(503)
        } else if url.ends_with("/audio/transcriptions") {
            ok(&transcript_json("hello"))
        } else {
            ok(&chat_json("Hello.", "stop"))
        }
    });
    let r = rig(t, FakeSecrets::with_key());
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::ToggleDictation);
    idle(&r);
    let row = r.app.snapshot().recovery.unwrap();
    fail.store(false, Ordering::SeqCst);
    r.app.send(Command::Recovery {
        item_id: row.item_id,
        action: RecoveryAction::Retry,
    });
    idle(&r);
    assert!(r
        .app
        .snapshot()
        .recovery
        .unwrap()
        .text
        .ends_with("delivered"));
    assert_eq!(
        r.desktop.inserts() + r.desktop.pastes(),
        0,
        "Retry never pastes"
    );
}

#[test]
fn mode_and_post_processing_persist_and_raw_skips_the_llm() {
    let r = rig(clean_speech(), FakeSecrets::with_key());
    r.app.send(Command::SetMode(Mode::Raw));
    let saved = Settings::load(&r.settings_path).unwrap();
    assert_eq!(saved.mode, Mode::Raw);
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::ToggleDictation);
    idle(&r);
    assert_eq!(r.transport.count("/chat/completions"), 0);
    r.app.send(Command::SetMode(Mode::Clean));
    r.app.send(Command::SetPostProcessing(false));
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::ToggleDictation);
    idle(&r);
    assert_eq!(r.transport.count("/chat/completions"), 0);
    assert!(!Settings::load(&r.settings_path).unwrap().post_processing);
}

#[test]
fn meeting_folder_inside_staging_is_rejected_inline() {
    let r = rig(clean_speech(), FakeSecrets::with_key());
    let before = r.app.snapshot().meeting_folder;
    r.app.send(Command::ChooseMeetingFolder(
        r.staging.root().join("meetings"),
    ));
    let s = r.app.snapshot();
    assert_eq!(s.folder_error.as_deref(), Some(FOLDER_OVERLAP));
    assert_eq!(s.meeting_folder, before);
    let good = r.dir.path().join("notes");
    std::fs::create_dir(&good).unwrap();
    r.app.send(Command::ChooseMeetingFolder(good.clone()));
    let s = r.app.snapshot();
    assert!(s.folder_error.is_none());
    assert_eq!(s.meeting_folder, good);
}

#[test]
fn meeting_without_a_key_refuses_on_the_hud() {
    let r = rig(clean_speech(), FakeSecrets::none());
    r.app.send(Command::ToggleMeeting);
    assert!(!r.app.snapshot().meeting_active);
    assert_eq!(r.app.snapshot().hud, Hud::Notice(NEED_KEY.into()));
}

#[test]
fn key_state_is_saved_never_shown_and_store_errors_are_errors() {
    let r = rig(clean_speech(), FakeSecrets::none());
    r.app.refresh();
    assert_eq!(r.app.snapshot().key, KeyState::NotSet);
    r.app.send(Command::SaveKey("  sk-or-new  ".into()));
    std::thread::sleep(Duration::from_millis(100)); // saved off the UI thread
    let s = r.app.snapshot();
    assert_eq!(s.key, KeyState::Saved);
    assert!(
        !format!("{s:?}").contains("sk-or-new"),
        "the key never reaches the UI"
    );
    r.app.send(Command::RemoveKey);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(r.app.snapshot().key, KeyState::NotSet);

    let broken = rig(clean_speech(), FakeSecrets::broken());
    broken.app.refresh();
    assert!(matches!(broken.app.snapshot().key, KeyState::Error(_)));
}

#[test]
fn vocabulary_shortcut_and_login_commands_update_settings() {
    let r = rig(clean_speech(), FakeSecrets::with_key());
    r.app.send(Command::AddTerm("Hex Board".into()));
    r.app.send(Command::RemoveTerm("Scry".into()));
    let v = r.app.snapshot().vocabulary;
    assert!(v.contains(&"Hex Board".to_string()) && !v.contains(&"Scry".to_string()));
    let mut chord = r.app.snapshot().shortcut;
    chord.key = "D".into();
    r.app.send(Command::SetShortcut(chord.clone()));
    assert_eq!(r.app.take_shortcut_change(), Some(chord.clone()));
    assert_eq!(r.app.take_shortcut_change(), None);
    r.app.send(Command::SetOpenAtLogin(true));
    assert!(r.app.snapshot().open_at_login);
    let saved = Settings::load(&r.settings_path).unwrap();
    assert_eq!(saved.shortcut, chord);
    assert!(saved.open_at_login);
}

#[test]
fn quit_cancels_a_recording_take() {
    let r = rig(clean_speech(), FakeSecrets::with_key());
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::Quit);
    assert!(r.app.quit_requested());
    idle(&r);
    assert_eq!(r.desktop.inserts(), 0);
}

#[test]
fn system_sleep_stops_an_active_meeting_with_a_message() {
    let r = rig_with_capture(
        clean_speech(),
        FakeSecrets::with_key(),
        Arc::new(SilentMeetingCapture),
    );
    // Nothing active: sleep is a no-op.
    r.app.on_system_sleep();
    assert_eq!(r.app.snapshot().hud, Hud::Hidden);

    let notes = r.dir.path().join("notes");
    std::fs::create_dir(&notes).unwrap();
    r.app.send(Command::ChooseMeetingFolder(notes.clone()));
    r.app.send(Command::ToggleMeeting);
    assert!(r.app.snapshot().meeting_active);
    r.app.on_system_sleep();
    let s = r.app.snapshot();
    assert!(!s.meeting_active, "sleep stopped the meeting");
    assert_eq!(s.hud, Hud::Notice(MEETING_STOPPED_SLEEP.into()));
    // Its audio was finalized and handed to processing (not lost): the
    // silent meeting completes and is archived without any speech call.
    assert!(r.app.meetings().wait_idle(Duration::from_secs(20)));
    // The outcome notice that follows keeps the reason in view.
    assert_eq!(
        r.app.snapshot().hud,
        Hud::Notice(format!(
            "{MEETING_STOPPED_BY_SLEEP_PREFIX} Meeting notes saved"
        ))
    );
    let finish = r.app.meetings().last_finish();
    assert!(
        matches!(&finish, Some(cantrip_core::meeting::process::Finish::Archived(p)) if p.starts_with(&notes)),
        "{finish:?}"
    );
}

#[test]
fn cold_boot_with_failed_and_interrupted_takes_is_quiet_but_offers_re_transcribe() {
    // Run 1: a take fails loudly (speech service down).
    let r = rig(
        FakeTransport::new(|_, _| status(500)),
        FakeSecrets::with_key(),
    );
    r.app.send(Command::ToggleDictation);
    r.app.send(Command::ToggleDictation);
    idle(&r);
    assert!(matches!(r.app.snapshot().hud, Hud::LoudError { .. }));
    let failed = r.app.snapshot().recovery.unwrap().item_id;
    // A crash left an older take interrupted, too.
    let (item, path) = r.staging.new_dictation(1).unwrap();
    std::fs::write(
        &path,
        cantrip_core::wav::encode_pcm16(&[5000; 16_000], 16_000),
    )
    .unwrap();
    r.staging
        .set_dictation_state(&item.id, cantrip_core::staging::DictationState::Interrupted)
        .unwrap();
    let Rig { app, dir, .. } = r;
    drop(app);

    // Cold launch: no red pill, but the recovery row still offers the take.
    let r = rig_in(
        dir,
        clean_speech(),
        FakeSecrets::with_key(),
        Arc::new(NoMeetingCapture),
    );
    let snap = r.app.snapshot();
    assert_eq!(snap.hud, Hud::Hidden, "never an alarm on cold launch");
    let row = snap.recovery.unwrap();
    assert_eq!(row.item_id, failed);
    assert!(row.actions.contains(&RecoveryAction::Retranscribe));
    assert!(snap.other_takes.iter().any(|t| t.item_id == item.id));
    assert_eq!(r.staging.recoverable_dictations().len(), 2);

    // Escape with no take, and an explicit dismiss, are both harmless.
    r.app.on_key(KeyEvent::Escape);
    r.app.dismiss_hud();
    assert_eq!(r.app.snapshot().hud, Hud::Hidden);
    assert_eq!(r.staging.recoverable_dictations().len(), 2);

    // The tray's Re-Transcribe Last acts on the newest recoverable take.
    assert_eq!(r.app.last_retranscribable(), Some(failed.clone()));
    r.app.send(Command::RetranscribeLast);
    idle(&r);
    assert!(r.clip.text().is_some(), "re-transcribed onto the clipboard");
    assert_eq!(r.staging.recoverable_dictations().len(), 1);
}

#[test]
fn dismissing_a_failure_pill_keeps_the_take_and_escape_dismisses_when_idle() {
    let r = rig(
        FakeTransport::new(|_, _| status(500)),
        FakeSecrets::with_key(),
    );
    for dismiss in [true, false] {
        r.app.send(Command::ToggleDictation);
        r.app.send(Command::ToggleDictation);
        idle(&r);
        assert!(r.app.snapshot().hud.is_dismissible());
        // The HUD never takes focus: Escape reaches Cantrip only through
        // the grab, so it must be held while the failure pill shows.
        assert!(
            r.app.wants_escape(),
            "Escape is grabbed for the failure pill"
        );
        if dismiss {
            r.app.send(Command::DismissHud);
        } else {
            r.app.on_key(KeyEvent::Escape);
        }
        assert_eq!(r.app.snapshot().hud, Hud::Hidden);
        assert!(!r.app.wants_escape(), "released once the pill is gone");
    }
    assert_eq!(r.staging.recoverable_dictations().len(), 2);
    assert!(r.app.snapshot().recovery.is_some());
}
