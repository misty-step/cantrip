//! Exercise the real disk format, guards, provider routing and controller.
mod support;
use cantrip_core::{
    dictation::{Dictation, DictationDeps, TakeConfig},
    guards::{check_transcript, InputSignal, MangleError},
    ports::*,
    speech::{Mode, OpenRouter, Provider},
    staging::{DictationState, Retention, Staging, MIN_RETENTION_DAYS},
    surface::{Hud, Tone},
    wav::{self, TapeWriter},
};
use serde_json::{json, Value};
use std::fs;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use support::*;

struct Keys(Vec<Provider>);
impl SecretStore for Keys {
    fn provider_key(&self, p: Provider) -> Result<Option<String>, SecretError> {
        Ok(self.0.contains(&p).then(|| "test".into()))
    }
    fn get_key(&self) -> Result<Option<String>, SecretError> {
        self.provider_key(Provider::OpenRouter)
    }
    fn set_key(&self, _: &str) -> Result<(), SecretError> {
        unreachable!()
    }
    fn delete_key(&self) -> Result<(), SecretError> {
        unreachable!()
    }
}

/// The test feeds the same durable writer as a native capture callback.
#[derive(Default)]
struct Mic(Mutex<Option<TapeWriter>>);
struct Capture(PathBuf, Arc<Mutex<InputSignal>>);
impl Recording for Capture {
    fn microphone(&self) -> &str {
        "Test microphone"
    }
    fn signal(&self) -> Option<Arc<Mutex<InputSignal>>> {
        Some(self.1.clone())
    }
    fn level(&self) -> f32 {
        self.1.lock().unwrap().level
    }
    fn stop(self: Box<Self>) -> Result<PathBuf, String> {
        wav::repair_tape(&self.0).unwrap();
        Ok(self.0)
    }
}
impl Recorder for Mic {
    fn devices(&self) -> Vec<(String, String)> {
        vec![]
    }
    fn start(&self, _: Option<&str>, path: &Path) -> Result<Box<dyn Recording>, MicError> {
        let writer = TapeWriter::open(path).unwrap();
        let rec = Capture(path.into(), writer.signal.clone());
        *self.0.lock().unwrap() = Some(writer);
        Ok(Box::new(rec))
    }
}
impl Mic {
    fn feed(&self, samples: usize, level: i16) {
        let bytes: Vec<_> = (0..samples)
            .flat_map(|i| if i % 2 == 0 { level } else { -level }.to_le_bytes())
            .collect();
        self.0
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .append(&bytes)
            .unwrap()
    }
}

fn controller(
    staging: &Staging,
    transport: Arc<dyn Transport>,
    mic: Arc<Mic>,
    providers: Vec<Provider>,
) -> Dictation {
    Dictation::new(DictationDeps {
        staging: staging.clone(),
        desktop: FakeDesktop::new(target_a()),
        clipboard: FakeClipboard::new(),
        recorder: mic,
        secrets: Arc::new(Keys(providers)),
        local: FakeLocal::new(LocalAvailability::NoOnDeviceEnglish),
        openrouter: OpenRouter::with_base(transport, "http://fixture"),
        notify: Arc::new(|| {}),
    })
}
fn raw() -> TakeConfig {
    TakeConfig {
        mode: Mode::Raw,
        post_processing: false,
        vocabulary: vec![],
        microphone: None,
    }
}
fn idle(d: &Dictation) {
    assert!(d.wait_idle(Duration::from_secs(30)))
}

#[test]
fn alarm_fires_on_flat_pcm_and_stalled_callbacks_recovers_and_preserves_cancelled_audio() {
    let dir = tempfile::tempdir().unwrap();
    let stage = Staging::new(dir.path()).unwrap();
    let mic = Arc::new(Mic::default());
    let d = controller(
        &stage,
        FakeTransport::new(|_, _| ok(&transcript_json("some speech"))),
        mic.clone(),
        vec![],
    );
    d.start(raw());
    let id = d.list_takes()[0].id.clone();
    assert!(matches!(d.hud(), Hud::LiveInput { .. }));
    mic.feed(24000, 0);
    assert_eq!(
        d.hud(),
        Hud::DeadMicAlarm {
            reason: "Test microphone".into()
        }
    );
    assert_eq!(d.hud().tone(), Tone::Alarm);
    mic.feed(160, 1000);
    assert!(matches!(d.hud(), Hud::LiveInput { .. }));
    std::thread::sleep(Duration::from_millis(1510));
    assert!(matches!(d.hud(), Hud::DeadMicAlarm { .. }));
    let second = Staging::new(dir.path()).unwrap();
    assert_eq!(
        second.dictation(&id).unwrap().state,
        DictationState::Recording
    );
    assert!(second.delete_take(&id).is_err());
    d.cancel();
    assert_eq!(d.hud(), Hud::Hidden);
    assert_eq!(
        stage.dictation(&id).unwrap().state,
        DictationState::Cancelled
    );
    assert_eq!(
        wav::read_pcm16(&stage.dictation_audio(&id))
            .unwrap()
            .0
            .len(),
        24160
    );
}

#[test]
fn live_words_come_from_committed_audio_and_never_deliver() {
    let dir = tempfile::tempdir().unwrap();
    let stage = Staging::new(dir.path()).unwrap();
    let mic = Arc::new(Mic::default());
    let transport = FakeTransport::new(|_, body| {
        assert_eq!(body["provider"]["data_collection"], "deny");
        ok(&transcript_json("provisional words"))
    });
    let d = controller(&stage, transport, mic.clone(), vec![Provider::OpenRouter]);
    d.start(raw());
    mic.feed(32000, 8000);
    let until = Instant::now() + Duration::from_secs(2);
    while !matches!(d.hud(),Hud::LiveInput{partial_text:Some(ref t),..} if t=="provisional words") {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(d.last_text().is_none());
    d.cancel();
    assert!(d.list_takes()[0].chunks.is_empty());
}

struct Fallback {
    calls: Mutex<Vec<Provider>>,
    fail: AtomicBool,
}
impl Transport for Fallback {
    fn post_json(
        &self,
        _: &str,
        _: &str,
        b: &Value,
        _: Option<Duration>,
    ) -> Result<HttpReply, TransportError> {
        self.calls.lock().unwrap().push(Provider::OpenRouter);
        assert_eq!(b["provider"]["data_collection"], "deny");
        ok(&transcript_json("two words"))
    }
    fn post_bytes(
        &self,
        url: &str,
        auth: (&str, &str),
        mime: &str,
        data: &[u8],
    ) -> Result<HttpReply, TransportError> {
        if url.starts_with("https://api.deepgram.com/") {
            assert_eq!(auth, ("Authorization", "Token test"));
            assert_eq!(mime, "audio/wav");
            self.calls.lock().unwrap().push(Provider::Deepgram);
            let text = "thank you for watching ".repeat(12);
            return ok(
                &json!({"results":{"channels":[{"alternatives":[{"transcript":text}]}]}})
                    .to_string(),
            );
        }
        assert_eq!(auth, ("xi-api-key", "test"));
        assert_eq!(url, "https://api.elevenlabs.io/v1/speech-to-text");
        assert!(mime.starts_with("multipart/form-data; boundary="));
        assert!(data.windows(9).any(|s| s == b"scribe_v1"));
        assert!(data.windows(4).any(|s| s == b"RIFF"));
        self.calls.lock().unwrap().push(Provider::ElevenLabs);
        if self.fail.load(Ordering::SeqCst) {
            status(503)
        } else {
            ok(&transcript_json("this is a complete accepted transcript"))
        }
    }
}
#[test]
fn rejected_cloud_candidates_fall_back_per_chunk_and_exhaustion_can_be_retried() {
    for exhaust in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let stage = Staging::new(dir.path()).unwrap();
        let (item, path) = stage.new_dictation(1).unwrap();
        fs::write(&path, wav::encode_pcm16(&vec![5000; 45 * 16000], 16000)).unwrap();
        stage
            .set_dictation_state(&item.id, DictationState::Interrupted)
            .unwrap();
        let transport = Arc::new(Fallback {
            calls: Mutex::new(vec![]),
            fail: AtomicBool::new(exhaust),
        });
        let d = controller(
            &stage,
            transport.clone(),
            Arc::default(),
            Provider::ALL.to_vec(),
        );
        d.retranscribe_take(&item.id, None).unwrap();
        idle(&d);
        assert_eq!(*transport.calls.lock().unwrap(), Provider::ALL);
        if exhaust {
            assert!(matches!(d.hud(),Hud::LoudError{take_id,..} if take_id==item.id));
            assert_eq!(d.hud().tone(), Tone::Alarm);
            assert_eq!(
                d.hud().dwell_ms(),
                Some(cantrip_core::surface::ERROR_DWELL_MS),
                "loud but never sticky"
            );
            assert!(d.hud().is_dismissible());
            assert!(d.last_text().is_none());
            assert!(stage.dictation(&item.id).unwrap().chunks.is_empty());
            transport.fail.store(false, Ordering::SeqCst);
            d.retranscribe_take(&item.id, Some(Provider::ElevenLabs))
                .unwrap();
            idle(&d);
            assert_eq!(transport.calls.lock().unwrap()[3..], [Provider::ElevenLabs]);
        }
        assert_eq!(fs::metadata(path).unwrap().len(), 44 + 45 * 32000);
        assert!(stage.dictation(&item.id).unwrap().incident);
        assert_eq!(
            d.last_text().unwrap(),
            "this is a complete accepted transcript"
        );
    }
}

#[test]
fn crash_repairs_physical_pcm_prefix_and_opt_in_retention_only_expires_clean_short_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let stage = Staging::new(dir.path()).unwrap();
    let (crashed, path) = stage.new_dictation(100).unwrap();
    let mut writer = TapeWriter::open(&path).unwrap();
    writer.append(&[42, 0].repeat(16000)).unwrap();
    drop(writer);
    let mut file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    for offset in [4, 40] {
        file.seek(SeekFrom::Start(offset)).unwrap();
        file.write_all(&u32::MAX.to_le_bytes()).unwrap()
    }
    drop(file);
    let stage = Staging::new(dir.path()).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(bytes, wav::encode_pcm16(&vec![42; 16000], 16000));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        stage.dictation(&crashed.id).unwrap().state,
        DictationState::Interrupted
    );
    let d = controller(
        &stage,
        FakeTransport::new(|_, _| ok(&transcript_json("recovered"))),
        Arc::default(),
        vec![Provider::OpenRouter],
    );
    d.retranscribe_take(&crashed.id, None).unwrap();
    idle(&d);
    assert_eq!(d.last_text().as_deref(), Some("recovered"));
    assert_eq!(fs::read(&path).unwrap(), bytes);
    let age = MIN_RETENTION_DAYS * 86400;
    let mut protected = vec![crashed.id];
    for state in [
        DictationState::Failed {
            reason: "test".into(),
        },
        DictationState::NotDelivered,
        DictationState::Cancelled,
        DictationState::Interrupted,
    ] {
        let (item, _) = stage.new_dictation(100).unwrap();
        stage.set_dictation_state(&item.id, state).unwrap();
        protected.push(item.id);
    }
    let create = |samples, incident| {
        let (i, p) = stage.new_dictation(100).unwrap();
        fs::write(p, wav::encode_pcm16(&vec![100; samples], 16000)).unwrap();
        if incident {
            stage.mark_incident(&i.id).unwrap()
        }
        stage
            .set_dictation_state(&i.id, DictationState::Delivered)
            .unwrap();
        i.id
    };
    protected.push(create(30 * 16000 + 1, false));
    protected.push(create(100, true));
    let clean = create(30 * 16000, false);
    // Default: keep everything, at any age.
    for now in [100 + age, 100 + 10 * age, u64::MAX] {
        stage.sweep_retention(now, Retention::default()).unwrap();
        assert!(stage.dictation_audio(&clean).exists());
    }
    // Opting in below the 30-day floor is raised to it.
    stage
        .sweep_retention(100 + age - 1, Retention::Days(1))
        .unwrap();
    assert!(stage.dictation_audio(&clean).exists());
    stage
        .sweep_retention(100 + age - 1, Retention::from_days(Some(30)))
        .unwrap();
    assert!(stage.dictation_audio(&clean).exists());
    stage
        .sweep_retention(100 + age, Retention::from_days(Some(30)))
        .unwrap();
    assert!(!stage.dictation_audio(&clean).exists());
    for id in protected {
        assert!(stage.dictation_audio(&id).exists());
        assert!(stage.dictation(&id).is_some(), "metadata kept too");
        stage.delete_take(&id).unwrap();
        assert!(!stage.dictation_audio(&id).exists());
    }
    assert!(stage.delete_take("../takes").is_err());
}

struct LongTake {
    starts: Mutex<Vec<u64>>,
    fail_once: AtomicBool,
}
impl Transport for LongTake {
    fn post_json(
        &self,
        _: &str,
        _: &str,
        _: &Value,
        _: Option<Duration>,
    ) -> Result<HttpReply, TransportError> {
        unreachable!()
    }
    fn post_bytes(
        &self,
        _: &str,
        _: (&str, &str),
        _: &str,
        bytes: &[u8],
    ) -> Result<HttpReply, TransportError> {
        let samples = (bytes.len() - 44) / 2;
        assert!(samples <= 180 * 16000 && samples.is_multiple_of(16000));
        assert_eq!(
            u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize,
            samples * 2
        );
        // The PCM amplitude encodes its absolute second in the original tape.
        let second = |pos: usize| {
            (i16::from_le_bytes(bytes[pos..pos + 2].try_into().unwrap()) - 2000) as u64
        };
        let start = second(44);
        self.starts.lock().unwrap().push(start);
        if start == 5 * 176 && self.fail_once.swap(false, Ordering::SeqCst) {
            return status(503);
        }
        let mut words = vec![];
        for i in 0..samples / 16000 {
            let sec = second(44 + i * 32000);
            assert_eq!(sec, start + i as u64);
            // Each succeeding window changes case and punctuation in the overlap.
            words.push(if start > 0 && i < 4 {
                format!("SECOND{sec},")
            } else {
                format!("second{sec}")
            });
        }
        ok(
            &json!({"results":{"channels":[{"alternatives":[{"transcript":words.join(" ")}]}]}})
                .to_string(),
        )
    }
}
#[test]
fn thirty_five_minutes_resume_at_first_unfinished_chunk_and_stitch_every_second_exactly_once() {
    let dir = tempfile::tempdir().unwrap();
    let stage = Staging::new(dir.path()).unwrap();
    let (item, path) = stage.new_dictation(100).unwrap();
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    for sec in 0..2100i16 {
        file.write_all(&(2000 + sec).to_le_bytes().repeat(16000))
            .unwrap()
    }
    file.sync_all().unwrap();
    drop(file);
    let stage = Staging::new(dir.path()).unwrap();
    let transport = Arc::new(LongTake {
        starts: Mutex::new(vec![]),
        fail_once: true.into(),
    });
    let run = |stage: &Staging| {
        let d = controller(
            stage,
            transport.clone(),
            Arc::default(),
            vec![Provider::Deepgram],
        );
        d.retranscribe_take(&item.id, None).unwrap();
        idle(&d);
        d
    };
    let failed = run(&stage);
    assert!(matches!(failed.hud(), Hud::LoudError { .. }));
    assert_eq!(stage.dictation(&item.id).unwrap().chunks.len(), 5);
    drop(failed);
    let stage = Staging::new(dir.path()).unwrap();
    let done = run(&stage);
    let words = (0..2100)
        .map(|s| format!("second{s}"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(done.last_text().unwrap(), words);
    let saved = stage.dictation(&item.id).unwrap();
    assert_eq!(saved.chunks.len(), 12);
    assert_eq!(saved.state, DictationState::Delivered);
    let mut expected: Vec<_> = (0..12).map(|i| i * 176).collect();
    expected.insert(5, 880);
    assert_eq!(*transport.starts.lock().unwrap(), expected);
    assert_eq!(fs::metadata(path).unwrap().len(), 44 + 2100 * 32000);
    // Retrying a completed tape starts from zero, independent of old text.
    let before = transport.starts.lock().unwrap().len();
    run(&stage);
    assert_eq!(transport.starts.lock().unwrap()[before], 0);
}

#[test]
fn mangle_guard_checks_duration_loops_and_symbol_soup() {
    assert_eq!(
        check_transcript("two words", 45.0),
        Err(MangleError::UnderWordCount)
    );
    assert_eq!(check_transcript("", 10.0), Err(MangleError::UnderWordCount));
    for text in [
        "Thank you. ".repeat(4),
        "Thanks for watching. ".repeat(10),
        "thank you for watching ".repeat(12),
    ] {
        assert_eq!(
            check_transcript(&text, 45.0),
            Err(MangleError::RepetitionLoop)
        );
    }
    assert_eq!(
        check_transcript("!@% !! ^&&", 0.0),
        Err(MangleError::GarbageOutput)
    );
    assert_eq!(
        check_transcript("sensible words\0", 0.0),
        Err(MangleError::GarbageOutput)
    );
    assert_eq!(
        check_transcript("[Music] [silence]", 1.0),
        Err(MangleError::GarbageOutput)
    );
    let dominant="we heard a clear voice speaking today then came a pause we heard a clear voice speaking today at the end";
    assert_eq!(
        check_transcript(dominant, 20.0),
        Err(MangleError::RepetitionLoop)
    );
    assert_eq!(check_transcript("今日は晴れです。", 1.0), Ok(()));
}

/// Default retention keeps every take forever: a clean, short, delivered
/// take from 1970 keeps its tape, raw text and cleaned text through reopen
/// and sweeps at any age. Only an explicit opt-in prunes it.
#[test]
fn default_retention_preserves_every_take_at_any_age() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("stage");
    let stage = Staging::new(&root).unwrap();
    let mut ids = vec![];
    for started in [0, 1, 86_400, 365 * 86_400] {
        let (mut item, wav_path) = stage.new_dictation(started).unwrap();
        fs::write(&wav_path, wav::encode_pcm16(&[7; 16_000], 16_000)).unwrap();
        item.state = DictationState::Delivered;
        item.raw_text = Some(format!("um raw take {started}"));
        item.text = Some(format!("Clean take {started}."));
        let json = root.join("dictations").join(&item.id).join("item.json");
        fs::write(json, serde_json::to_vec(&item).unwrap()).unwrap();
        ids.push((item.id, started));
    }
    let far_future = 100 * 365 * 86_400;
    let stage = Staging::new(&root).unwrap(); // reopening never prunes
    stage
        .sweep_retention(far_future, Retention::KeepAll)
        .unwrap();
    stage
        .sweep_retention(far_future, Retention::from_days(None))
        .unwrap();
    stage.sweep_now(Retention::default()).unwrap();
    for (id, started) in &ids {
        assert_eq!(
            fs::read(stage.dictation_audio(id)).unwrap(),
            wav::encode_pcm16(&[7; 16_000], 16_000)
        );
        let item = stage.dictation(id).unwrap();
        assert_eq!(item.raw_text, Some(format!("um raw take {started}")));
        assert_eq!(item.text, Some(format!("Clean take {started}.")));
    }
    // Opt in to 90 days: everything is older, so every clean take expires.
    stage
        .sweep_retention(far_future, Retention::from_days(Some(90)))
        .unwrap();
    for (id, _) in &ids {
        assert!(!stage.dictation_audio(id).exists());
        assert!(stage.dictation(id).is_none());
    }
}
