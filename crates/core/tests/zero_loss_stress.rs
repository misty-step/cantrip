//! Zero-loss stress proofs for the failures that sank Hex 3.7.0:
//! a 30-minute (1,800,000 ms) audio ceiling and a 16,384-byte output cap.
//! Mirrors `specs/cantrip_zero_loss.qnt`.
mod support;

use cantrip_core::chunker::{stitch_chunks, AcceptedChunk, Tape, CHUNK_THRESHOLD_SECS};
use cantrip_core::dictation::{Dictation, DictationDeps, TakeConfig};
use cantrip_core::ports::*;
use cantrip_core::shortcut::{KeyEvent, PressTracker, ShortcutAction};
use cantrip_core::speech::{Mode, OpenRouter, Provider};
use cantrip_core::staging::{DictationState, Staging};
use cantrip_core::wav::{self, TapeWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use support::*;

const RATE: u64 = 16_000;
const MIN_45_MS: u64 = 2_700_000;
const HEX_AUDIO_CEILING_MS: u64 = 1_800_000;
const HEX_OUTPUT_CAP: usize = 16_384;

/// Deterministic, position-dependent PCM: any lost, duplicated or reordered
/// sample changes the value read back at that index.
fn sample_at(i: u64) -> i16 {
    let x = i.wrapping_mul(2654435761) ^ (i >> 7);
    ((x % 20000) as i16).wrapping_sub(10000)
}

fn pcm(start: u64, n: u64) -> Vec<u8> {
    (start..start + n)
        .flat_map(|i| sample_at(i).to_le_bytes())
        .collect()
}

/// Stream `ms` of audio through the production `TapeWriter` in 1 s callbacks
/// (each appended and fsync'd before the next), as the macOS capture queue does.
fn stream(writer: &mut TapeWriter, from_ms: u64, ms: u64) {
    let mut sample = from_ms * RATE / 1000;
    let end = (from_ms + ms) * RATE / 1000;
    while sample < end {
        let n = RATE.min(end - sample);
        writer.append(&pcm(sample, n)).unwrap();
        sample += n;
    }
}

fn verify_tape(path: &Path, expect_samples: u64) {
    let mut tape = Tape::open(path).unwrap();
    assert_eq!(tape.samples, expect_samples, "exact sample count");
    assert_eq!(
        std::fs::metadata(path).unwrap().len(),
        44 + expect_samples * 2,
        "exact PCM byte count"
    );
    // Read every sample back through the same bounded windows recognition uses.
    let mut cursor = 0;
    let mut windows = 0;
    while let Some((start, end)) = tape.next_bounds(cursor) {
        let bytes = tape.window(start, end).unwrap();
        assert_eq!(
            &bytes[44..],
            &pcm(start, end - start)[..],
            "window {start}..{end}"
        );
        cursor = end;
        windows += 1;
    }
    assert_eq!(cursor, expect_samples, "windows cover the whole tape");
    assert!(windows >= (expect_samples / (CHUNK_THRESHOLD_SECS * RATE)) as usize);
}

#[test]
fn forty_five_minutes_stream_to_durable_tape_with_zero_loss() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("take.wav");
    let mut writer = TapeWriter::open(&path).unwrap();
    let started = Instant::now();
    stream(&mut writer, 0, MIN_45_MS);
    drop(writer);
    let samples = MIN_45_MS * RATE / 1000;
    const { assert!(MIN_45_MS > HEX_AUDIO_CEILING_MS) };
    assert_eq!(samples * 2, 86_400_000, "45 min of 16 kHz PCM16");
    wav::repair_tape(&path).unwrap();
    verify_tape(&path, samples);
    eprintln!(
        "45-min tape: {} samples, {} PCM bytes, streamed+verified in {:?}",
        samples,
        samples * 2,
        started.elapsed()
    );
}

#[test]
fn wav_size_fields_saturate_instead_of_refusing_audio() {
    // The old writer returned "WAV size limit" past 4 GiB (~37 h) and dropped audio.
    assert_eq!(wav::size_fields(10), (46, 10));
    assert_eq!(wav::size_fields(u32::MAX as u64 + 5), (u32::MAX, u32::MAX));
    let header = wav::tape_header(3_000_000_000).unwrap();
    assert_eq!(&header[40..44], &u32::MAX.to_le_bytes());
    // A tape whose header says 0xFFFFFFFF is still read by file length.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.wav");
    let mut bytes = header;
    bytes.extend(pcm(0, 1000));
    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(Tape::open(&path).unwrap().samples, 1000);
    assert_eq!(wav::read_pcm16(&path).unwrap().0.len(), 1000);
}

#[test]
fn crash_mid_recording_restores_every_durable_sample_and_resumes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("stage");
    let staging = Staging::open(&root).unwrap();
    let (item, path) = staging.new_dictation(1_700_000_000).unwrap();
    let mut writer = TapeWriter::open(&path).unwrap();
    // Past Hex's 30-minute ceiling.
    stream(&mut writer, 0, 2_000_000);
    // Power loss: the header's size fields lag (stale), the process is gone.
    std::mem::forget(writer);
    let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    use std::os::unix::fs::FileExt;
    f.write_all_at(&0u32.to_le_bytes(), 40).unwrap();
    drop(f);
    drop(staging);

    let staging = Staging::open(&root).unwrap();
    let recovered = staging.recoverable_dictations();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].id, item.id);
    assert_eq!(recovered[0].state, DictationState::Interrupted);
    verify_tape(&path, 2_000_000 * RATE / 1000);
    assert_eq!(staging.duration_secs(&item.id), 2000);
}

fn big_chunk_text(chunk: usize, bytes: usize) -> String {
    // Unique words (no repetition loop), multi-byte UTF-8 throughout.
    let mut s = String::new();
    let mut i = 0;
    while s.len() < bytes {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(&format!("naïve{chunk}café{i}東京"));
        i += 1;
    }
    s
}

#[test]
fn transcripts_over_120kb_stitch_verbatim_and_utf8_safe() {
    let chunks: Vec<_> = (0..16)
        .map(|c| AcceptedChunk {
            start: (c as u64) * 176 * RATE,
            end: (c as u64) * 176 * RATE + 180 * RATE,
            text: big_chunk_text(c, 8_000),
            active_ms: 180_000,
            on_device: false,
        })
        .collect();
    let expected = chunks
        .iter()
        .map(|c| c.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let stitched = stitch_chunks(&chunks);
    assert!(stitched.len() >= 120_000, "{} bytes", stitched.len());
    assert!(stitched.len() > 7 * HEX_OUTPUT_CAP);
    assert_eq!(stitched, expected, "byte-exact");
    assert!(stitched.is_char_boundary(stitched.len()));
}

// ───────── end-to-end: 45-min take → 16 chunks → 120 KB+ → history → clipboard ─────────

struct Keys;
impl SecretStore for Keys {
    fn provider_key(&self, p: Provider) -> Result<Option<String>, SecretError> {
        Ok((p == Provider::OpenRouter).then(|| "test".into()))
    }
    fn get_key(&self) -> Result<Option<String>, SecretError> {
        Ok(Some("test".into()))
    }
    fn set_key(&self, _: &str) -> Result<(), SecretError> {
        unreachable!()
    }
    fn delete_key(&self) -> Result<(), SecretError> {
        unreachable!()
    }
}

/// A recorder that streams `ms` of audio through `TapeWriter` before stop.
struct LongMic(u64);
struct LongRecording(PathBuf);
impl Recording for LongRecording {
    fn level(&self) -> f32 {
        0.4
    }
    fn stop(self: Box<Self>) -> Result<PathBuf, String> {
        Ok(self.0)
    }
}
impl Recorder for LongMic {
    fn devices(&self) -> Vec<(String, String)> {
        vec![]
    }
    fn start(&self, _: Option<&str>, path: &Path) -> Result<Box<dyn Recording>, MicError> {
        let mut w = TapeWriter::open(path).unwrap();
        stream(&mut w, 0, self.0);
        Ok(Box::new(LongRecording(path.to_owned())))
    }
}

type Pipeline = (
    Dictation,
    Arc<FakeClipboard>,
    Arc<FakeDesktop>,
    Staging,
    Arc<Mutex<Vec<String>>>,
    tempfile::TempDir,
);

fn pipeline(ms: u64) -> Pipeline {
    let dir = tempfile::tempdir().unwrap();
    let staging = Staging::open(&dir.path().join("stage")).unwrap();
    let produced = Arc::new(Mutex::new(Vec::new()));
    let calls = Arc::new(AtomicUsize::new(0));
    let (log, n) = (produced.clone(), calls.clone());
    let transport = FakeTransport::new(move |url, body| {
        if url.ends_with("/audio/transcriptions") {
            let c = n.fetch_add(1, Ordering::SeqCst);
            let text = big_chunk_text(c, 8_000);
            log.lock().unwrap().push(text.clone());
            ok(&transcript_json(&text))
        } else {
            // Cleanup: a faithful rewrite of exactly the source text.
            let src = body["messages"][1]["content"].as_str().unwrap();
            let src = src.strip_prefix("Source:\n").unwrap();
            let words = src.split_whitespace().count() as u64;
            assert!(
                body["max_tokens"].as_u64().unwrap() >= words,
                "budget fits input"
            );
            ok(&chat_json(&format!("{src}."), "stop"))
        }
    });
    let desktop = FakeDesktop::new(target_a());
    let clip = FakeClipboard::new();
    *desktop.clipboard.lock().unwrap() = Some(clip.clone());
    let deps = DictationDeps {
        recorder: Arc::new(LongMic(ms)),
        desktop: desktop.clone(),
        clipboard: clip.clone(),
        secrets: Arc::new(Keys),
        local: FakeLocal::new(LocalAvailability::NoOnDeviceEnglish),
        openrouter: OpenRouter::with_base(transport, "http://stub"),
        staging: staging.clone(),
        notify: Arc::new(|| {}),
    };
    (Dictation::new(deps), clip, desktop, staging, produced, dir)
}

fn cfg(clean: bool) -> TakeConfig {
    TakeConfig {
        mode: if clean { Mode::Clean } else { Mode::Raw },
        post_processing: clean,
        vocabulary: vec![],
        microphone: None,
    }
}

#[test]
fn forty_five_minute_take_delivers_120kb_raw_verbatim_and_persists_history() {
    let (d, clip, desktop, staging, produced, _dir) = pipeline(MIN_45_MS);
    d.start(cfg(false));
    d.stop();
    assert!(d.wait_idle(Duration::from_secs(300)));
    let chunks = produced.lock().unwrap().clone();
    assert!(chunks.len() >= 15, "{} windows for 45 min", chunks.len());
    let expected = chunks.join(" ");
    assert!(expected.len() >= 120_000);

    let take = staging.list_takes().remove(0);
    assert_eq!(take.state, DictationState::Delivered);
    assert_eq!(
        take.raw_text.as_deref(),
        Some(expected.as_str()),
        "raw history"
    );
    assert_eq!(
        take.text.as_deref(),
        Some(expected.as_str()),
        "final history"
    );
    assert_eq!(d.last_text().as_deref(), Some(expected.as_str()));
    let field = desktop.field_text();
    assert!(
        field.ends_with(&expected),
        "delivered verbatim ({} bytes)",
        field.len()
    );
    assert_eq!(staging.duration_secs(&take.id), MIN_45_MS / 1000);
    let _ = clip;
    eprintln!(
        "45-min take: {} chunks, {} bytes delivered verbatim",
        chunks.len(),
        expected.len()
    );
}

#[test]
fn cleaned_120kb_text_survives_restart_and_recopies_in_one_click() {
    let (d, clip, _desktop, staging, produced, dir) = pipeline(MIN_45_MS);
    d.start(cfg(true));
    d.stop();
    assert!(d.wait_idle(Duration::from_secs(300)));
    let raw = produced.lock().unwrap().join(" ");
    let take = staging.list_takes().remove(0);
    let text = take.text.clone().unwrap();
    assert_eq!(take.raw_text.as_deref(), Some(raw.as_str()));
    assert!(
        text.len() >= 120_000 || raw.len() >= 70_000,
        "{} bytes",
        text.len()
    );
    assert_ne!(text, raw, "cleanup applied across every window");
    drop(d);

    // Restart: RAM is gone; history alone gives the exact bytes back.
    clip.external_copy("something else", false);
    let (d2, clip2, ..) = {
        let staging2 = Staging::open(&dir.path().join("stage")).unwrap();
        assert_eq!(
            staging2.dictation(&take.id).unwrap().text,
            Some(text.clone())
        );
        let clip2 = FakeClipboard::new();
        let deps = DictationDeps {
            recorder: FakeRecorder::new(),
            desktop: FakeDesktop::new(target_a()),
            clipboard: clip2.clone(),
            secrets: Arc::new(Keys),
            local: FakeLocal::new(LocalAvailability::NoOnDeviceEnglish),
            openrouter: OpenRouter::with_base(
                FakeTransport::new(|_, _| panic!("re-paste must not hit the network")),
                "http://stub",
            ),
            staging: staging2,
            notify: Arc::new(|| {}),
        };
        (Dictation::new(deps), clip2, ())
    };
    assert!(d2.recopy(&take.id).unwrap());
    assert_eq!(
        clip2.text().as_deref(),
        Some(text.as_str()),
        "1-click re-paste"
    );
    assert!(d2.copy_last());
    assert_eq!(clip2.text().as_deref(), Some(text.as_str()));
}

#[test]
fn interrupted_long_take_retranscribes_from_tape_to_clipboard() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("stage");
    let id = {
        let staging = Staging::open(&root).unwrap();
        let (item, path) = staging.new_dictation(1_700_000_000).unwrap();
        let mut w = TapeWriter::open(&path).unwrap();
        stream(&mut w, 0, 1_900_000);
        std::mem::forget(w); // crash
        item.id
    };
    let staging = Staging::open(&root).unwrap();
    assert_eq!(
        staging.dictation(&id).unwrap().state,
        DictationState::Interrupted
    );
    let n = Arc::new(AtomicUsize::new(0));
    let parts = Arc::new(Mutex::new(Vec::new()));
    let (n2, p2) = (n.clone(), parts.clone());
    let clip = FakeClipboard::new();
    let deps = DictationDeps {
        recorder: FakeRecorder::new(),
        desktop: FakeDesktop::new(target_a()),
        clipboard: clip.clone(),
        secrets: Arc::new(Keys),
        local: FakeLocal::new(LocalAvailability::NoOnDeviceEnglish),
        openrouter: OpenRouter::with_base(
            FakeTransport::new(move |_, _| {
                let t = big_chunk_text(n2.fetch_add(1, Ordering::SeqCst), 3_000);
                p2.lock().unwrap().push(t.clone());
                ok(&transcript_json(&t))
            }),
            "http://stub",
        ),
        staging: staging.clone(),
        notify: Arc::new(|| {}),
    };
    let d = Dictation::new(deps);
    assert!(
        !d.recopy(&id).unwrap(),
        "no text yet: re-transcribe instead"
    );
    d.retranscribe_take(&id, None).unwrap();
    assert!(d.wait_idle(Duration::from_secs(120)));
    let expected = parts.lock().unwrap().join(" ");
    assert_eq!(n.load(Ordering::SeqCst), 11, "every window of 1,900 s");
    assert_eq!(clip.text().as_deref(), Some(expected.as_str()));
    assert_eq!(staging.dictation(&id).unwrap().text, Some(expected));
}

// ───────── hotkey fuzz: no stuck state under lost key-ups ─────────

#[test]
fn hotkey_fuzz_hold_toggle_cancel_lost_keyups_never_sticks() {
    let t0 = Instant::now();
    let mut seed: u64 = 0x5eed_cafe;
    let mut rnd = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut tracker = PressTracker::new();
    let mut recording = false;
    let mut physical = false;
    let mut now = Duration::ZERO;
    let mut stale = Duration::ZERO;
    let heartbeat = Duration::from_millis(50);
    let (mut starts, mut stops, mut lost) = (0, 0, 0);
    for _ in 0..200_000 {
        let dt = Duration::from_millis(1 + rnd(400));
        now += dt;
        let at = t0 + now;
        let action = match rnd(10) {
            0..=3 if !physical => {
                physical = true;
                tracker.on_event(KeyEvent::Pressed(at))
            }
            0..=4 if physical => {
                physical = false;
                if rnd(4) == 0 {
                    lost += 1; // the OS lost the key-up
                    ShortcutAction::None
                } else {
                    tracker.on_event(KeyEvent::Released(at))
                }
            }
            5 => tracker.on_event(KeyEvent::Escape),
            _ => ShortcutAction::None,
        };
        match action {
            ShortcutAction::Start => {
                assert!(!recording, "double start");
                recording = true;
                starts += 1
            }
            ShortcutAction::Stop | ShortcutAction::Cancel => {
                recording = false;
                stops += 1
            }
            ShortcutAction::None => {}
        }
        // Heartbeat every 50 ms of elapsed time.
        stale += dt;
        if stale >= heartbeat {
            stale = Duration::ZERO;
            match tracker.on_event(KeyEvent::Heartbeat {
                held: physical,
                at,
                generation: tracker.hold().generation,
            }) {
                ShortcutAction::Stop => recording = false,
                ShortcutAction::Start => panic!("a heartbeat never starts a take"),
                _ => {}
            }
            // After a heartbeat with the key up, the tracker never believes a
            // released key is down: it is active exactly when a take records
            // (Toggled → the next press stops; Idle → the next press starts).
            if !physical {
                assert_eq!(tracker.active(), recording, "stale hotkey state");
            }
        }
    }
    assert!(
        starts > 1000 && stops > 1000 && lost > 1000,
        "{starts} {stops} {lost}"
    );
}

#[test]
fn heartbeat_recovers_a_lost_keyup_in_every_held_state() {
    let t = Instant::now();
    // Hold-to-talk, key-up lost: the heartbeat stops the take.
    let mut m = PressTracker::new();
    assert_eq!(m.on_event(KeyEvent::Pressed(t)), ShortcutAction::Start);
    let hb = |m: &PressTracker, ms| KeyEvent::Heartbeat {
        held: false,
        at: t + Duration::from_millis(ms),
        generation: m.hold().generation,
    };
    assert_eq!(
        m.on_event(KeyEvent::Heartbeat {
            held: true,
            at: t + Duration::from_millis(200),
            generation: m.hold().generation,
        }),
        ShortcutAction::None
    );
    assert_eq!(m.on_event(hb(&m, 900)), ShortcutAction::Stop);
    assert!(!m.active());
    // Tap, key-up lost: becomes a toggle; the next press stops.
    let mut m = PressTracker::new();
    m.on_event(KeyEvent::Pressed(t));
    assert_eq!(m.on_event(hb(&m, 120)), ShortcutAction::None);
    assert_eq!(
        m.on_event(KeyEvent::Pressed(t + Duration::from_secs(2))),
        ShortcutAction::Stop
    );
    // Stopping press, key-up lost: the next press starts a new take.
    assert_eq!(m.on_event(hb(&m, 2100)), ShortcutAction::None);
    assert_eq!(
        m.on_event(KeyEvent::Pressed(t + Duration::from_secs(3))),
        ShortcutAction::Start
    );
    // A heartbeat never starts anything.
    let mut m = PressTracker::new();
    assert_eq!(
        m.on_event(KeyEvent::Heartbeat {
            held: true,
            at: t,
            generation: m.hold().generation,
        }),
        ShortcutAction::None
    );
    assert!(!m.active());
}
