//! Speech/rewrite contract: payloads, prompts, parsing and Raw fallbacks.
mod support;

use cantrip_core::ports::TransportError;
use cantrip_core::speech::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use support::*;

fn terms() -> Vec<String> {
    vec!["Scry".into(), "T3 Code".into()]
}

#[test]
fn transcription_payload_carries_keyterms_language_and_deny() {
    let b = transcription_body(b"RIFFxxxxWAVE", &terms(), false);
    assert_eq!(b["model"], "microsoft/mai-transcribe-2");
    assert_eq!(b["language"], "en");
    assert_eq!(b["keyterms"], serde_json::json!(["Scry", "T3 Code"]));
    assert_eq!(b["provider"]["data_collection"], "deny");
    assert_eq!(b["input_audio"]["format"], "wav");
    assert_eq!(b["input_audio"]["data"], "UklGRnh4eHhXQVZF");
    assert!(b.get("response_format").is_none());
    let t = transcription_body(b"x", &[], true);
    assert!(t.get("keyterms").is_none());
    assert_eq!(t["response_format"], "verbose_json");
    assert_eq!(t["timestamp_granularities"], serde_json::json!(["segment"]));
}

#[test]
fn rewrite_payload_has_model_effort_tokens_deny_and_source() {
    let b = rewrite_body(Mode::Clean, "um hi", &terms()).unwrap();
    assert_eq!(b["model"], "openai/gpt-6-luna");
    assert_eq!(b["reasoning"]["effort"], "none");
    assert_eq!(b["max_tokens"], 400);
    assert_eq!(b["provider"]["data_collection"], "deny");
    assert_eq!(b["messages"][0]["role"], "system");
    assert_eq!(b["messages"][1]["content"], "Source:\num hi");
    assert!(rewrite_body(Mode::Raw, "x", &terms()).is_none());
}

#[test]
fn clean_v4_prompt_is_exact() {
    let p = system_prompt(Mode::Clean, &terms()).unwrap();
    assert!(p.starts_with(
        "You clean up dictated text.\nThe user message is a dictated transcript after \"Source:\"."
    ));
    assert!(p.contains("delete the entire retracted claim or clause together with the correction phrase (\"wait, no\", \"actually, no\") and keep only the speaker's final corrected statement. Never keep both versions."));
    assert!(p.contains("\"Have Serenity review it. Wait, actually, have Persephone do it.\" becomes \"Have Persephone do it.\""));
    assert!(p.contains("Do not summarize, add facts, or make it more formal.\nCustom Vocabulary (canonical spellings): Scry, T3 Code.\n"));
    assert!(p.ends_with(
        "Do not insert an entry the speaker did not say.\nOutput only the cleaned text."
    ));
}

#[test]
fn elevated_prompt_is_exact_and_empty_vocab_omits_block() {
    let p = system_prompt(Mode::Elevated, &terms()).unwrap();
    assert!(p.starts_with(
        "You rewrite dictated text into crisp, direct prose ready for a message, spec, or email."
    ));
    assert!(p.contains("drop the entire retracted claim and keep only the final corrected statement. Preserve every other fact, name, number, request, question, and degree of certainty. Keep the speaker's person."));
    assert!(p.contains("no greetings, sign-offs, headings, filler, or corporate or generic AI phrasing.\nCustom Vocabulary"));
    assert!(p.ends_with("\nOutput only the rewritten text."));
    let bare = system_prompt(Mode::Elevated, &[]).unwrap();
    assert!(!bare.contains("Custom Vocabulary"));
    assert!(bare.ends_with("generic AI phrasing.\nOutput only the rewritten text."));
    assert!(system_prompt(Mode::Raw, &terms()).is_none());
}

#[test]
fn transcript_parsing_handles_whitespace_segments_cost_and_empty() {
    let t = parse_transcript(
        "\n  {\"text\":\" Hi there. \",\"usage\":{\"cost\":0.0003},\"segments\":[{\"start\":0.5,\"end\":1.25,\"text\":\"Hi there.\"}]}",
    )
    .unwrap();
    assert_eq!(t.text, "Hi there.");
    assert_eq!(t.segments[0].start_ms, 500);
    assert_eq!(t.segments[0].end_ms, 1250);
    assert_eq!(t.cost_usd, Some(0.0003));
    assert_eq!(
        parse_transcript("{\"text\":\"  \"}"),
        Err(SpeechError::Empty)
    );
    assert!(matches!(
        parse_transcript("<html>"),
        Err(SpeechError::Malformed(_))
    ));
}

#[test]
fn transcribe_maps_errors() {
    let dir = tempfile::tempdir().unwrap();
    let wav = dir.path().join("a.wav");
    std::fs::write(&wav, b"RIFF").unwrap();
    let or = |r: fn() -> Result<cantrip_core::ports::HttpReply, TransportError>| {
        OpenRouter::with_base(FakeTransport::new(move |_, _| r()), "http://stub/api/v1/")
    };
    assert!(matches!(
        or(|| Err(TransportError::Offline("dns".into()))).transcribe("k", &wav, &[], false),
        Err(SpeechError::Offline(_))
    ));
    assert_eq!(
        or(|| status(503)).transcribe("k", &wav, &[], false),
        Err(SpeechError::Http {
            status: 503,
            retryable: true,
            retry_after: None
        })
    );
    assert!(matches!(
        or(|| status(401)).transcribe("k", &wav, &[], false),
        Err(SpeechError::Http {
            retryable: false,
            ..
        })
    ));
    assert!(matches!(
        or(|| status(429)).transcribe("k", &wav, &[], false),
        Err(SpeechError::Http {
            retryable: true,
            ..
        })
    ));
    let t = FakeTransport::new(|_, _| ok(&transcript_json("hello")));
    let client = OpenRouter::with_base(t.clone(), "http://stub/api/v1/");
    assert_eq!(
        client.transcribe("k", &wav, &[], false).unwrap().text,
        "hello"
    );
    assert_eq!(
        t.calls.lock().unwrap()[0].0,
        "http://stub/api/v1/audio/transcriptions"
    );
}

fn rewrite_with(
    reply: impl Fn() -> Result<cantrip_core::ports::HttpReply, TransportError> + Send + Sync + 'static,
) -> Result<String, RewriteSkip> {
    let t = FakeTransport::new(move |_, _| reply());
    OpenRouter::with_base(t, "http://stub").rewrite("k", Mode::Clean, "x", &[], REWRITE_TIMEOUT)
}

#[test]
fn rewrite_skips_on_error_empty_truncation() {
    assert_eq!(
        rewrite_with(|| ok(&chat_json("Clean text.", "stop"))),
        Ok("Clean text.".into())
    );
    assert!(matches!(
        rewrite_with(|| status(500)),
        Err(RewriteSkip::Error(_))
    ));
    assert!(matches!(
        rewrite_with(|| Err(TransportError::Failed("reset".into()))),
        Err(RewriteSkip::Error(_))
    ));
    assert_eq!(
        rewrite_with(|| ok(&chat_json("   ", "stop"))),
        Err(RewriteSkip::Empty)
    );
    assert_eq!(
        rewrite_with(|| ok(&chat_json("Clean te", "length"))),
        Err(RewriteSkip::Truncated("length".into()))
    );
    assert_eq!(
        rewrite_with(|| Err(TransportError::Timeout)),
        Err(RewriteSkip::Timeout)
    );
}

#[test]
fn rewrite_gives_up_at_the_real_four_second_deadline() {
    let started = Instant::now();
    let r = rewrite_with(|| {
        std::thread::sleep(Duration::from_secs(6));
        ok(&chat_json("late", "stop"))
    });
    let took = started.elapsed();
    assert_eq!(r, Err(RewriteSkip::Timeout));
    assert!(took >= Duration::from_millis(3990), "{took:?}");
    assert!(took < Duration::from_millis(4600), "{took:?}");
}

/// A transport that ignores its timeout and answers after `delay`,
/// counting the calls in flight inside it.
struct SlowTransport {
    delay: Duration,
    live: AtomicUsize,
    peak: AtomicUsize,
    calls: AtomicUsize,
    timeouts: Mutex<Vec<Option<Duration>>>,
}

impl cantrip_core::ports::Transport for SlowTransport {
    fn post_json(
        &self,
        _url: &str,
        _key: &str,
        _body: &serde_json::Value,
        timeout: Option<Duration>,
    ) -> Result<cantrip_core::ports::HttpReply, TransportError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.timeouts.lock().unwrap().push(timeout);
        let n = self.live.fetch_add(1, Ordering::SeqCst) + 1;
        self.peak.fetch_max(n, Ordering::SeqCst);
        std::thread::sleep(self.delay);
        self.live.fetch_sub(1, Ordering::SeqCst);
        ok(&chat_json("late", "stop"))
    }
}

/// Thirteen callers at once against requests that outlive their deadline
/// (600 ms vs 400 ms, the 4.5 s / 4 s case scaled down). Six get transport
/// slots; the other seven wait for one, find none before their own deadline
/// (the six late requests still hold theirs) and give up without ever
/// calling the transport. Every caller times out, at most six requests are
/// ever outstanding, and each one is given only the time its caller has left.
#[test]
fn timed_out_rewrites_keep_their_transport_slot_until_the_request_returns() {
    use cantrip_core::chunker::REWRITE_CONCURRENCY;
    let slow = Arc::new(SlowTransport {
        delay: Duration::from_millis(600),
        live: AtomicUsize::new(0),
        peak: AtomicUsize::new(0),
        calls: AtomicUsize::new(0),
        timeouts: Mutex::new(Vec::new()),
    });
    let or = OpenRouter::with_base(slow.clone(), "http://stub");
    let deadline = Duration::from_millis(400);
    let started = Instant::now();
    let results: Vec<_> = std::thread::scope(|s| {
        let callers: Vec<_> = (0..13)
            .map(|_| s.spawn(|| or.rewrite("k", Mode::Clean, "x", &[], deadline)))
            .collect();
        callers.into_iter().map(|c| c.join().unwrap()).collect()
    });
    let took = started.elapsed();
    assert!(results.iter().all(|r| *r == Err(RewriteSkip::Timeout)));
    assert!(
        took < Duration::from_millis(600),
        "every caller kept its deadline: {took:?}"
    );
    assert_eq!(slow.calls.load(Ordering::SeqCst), REWRITE_CONCURRENCY);
    // The six late requests are still running past their callers' deadline.
    assert_eq!(slow.live.load(Ordering::SeqCst), REWRITE_CONCURRENCY);
    // A new caller now waits for a slot instead of starting a seventh request.
    let r = or.rewrite("k", Mode::Clean, "x", &[], Duration::from_secs(2));
    assert_eq!(r, Ok("late".into()), "served once a late request returned");
    assert!(
        started.elapsed() >= Duration::from_millis(1_200),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(slow.peak.load(Ordering::SeqCst), REWRITE_CONCURRENCY);
    assert_eq!(slow.calls.load(Ordering::SeqCst), REWRITE_CONCURRENCY + 1);
    for t in slow.timeouts.lock().unwrap().iter() {
        let t = t.expect("the transport is always given a timeout");
        assert!(t <= Duration::from_secs(2), "the caller's time left: {t:?}");
    }
    assert!(
        slow.timeouts.lock().unwrap()[REWRITE_CONCURRENCY].unwrap() <= Duration::from_millis(1_900),
        "the slot wait came out of the request's own deadline"
    );
}

#[test]
fn chat_carries_deny_and_returns_content() {
    let t = FakeTransport::new(|_, _| ok(&chat_json("Summary", "stop")));
    let c = OpenRouter::with_base(t.clone(), "http://stub");
    assert_eq!(c.chat("k", "sys", "user", 900, None).unwrap(), "Summary");
    let b = &t.bodies("/chat/completions")[0];
    assert_eq!(b["provider"]["data_collection"], "deny");
    assert_eq!(b["max_tokens"], 900);
    assert_eq!(b["reasoning"]["effort"], "none");
}
