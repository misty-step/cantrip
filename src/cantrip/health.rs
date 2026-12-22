//! Runtime health, fallback tracking, and cloud error humanization for Cantrip.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct KeyReadiness {
    pub gemini_ok: bool,
    pub openrouter_ok: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FallbackEvent {
    pub timestamp_ms: u64,
    pub stage: &'static str,
    pub summary: String,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SttRunMeta {
    pub provider_label: String,
    pub model_label: String,
    pub fallback_reason: Option<String>,
}

struct CachedReadiness {
    checked_at: Instant,
    value: KeyReadiness,
}

static READINESS_CACHE: OnceLock<Mutex<Option<CachedReadiness>>> = OnceLock::new();
static OPENROUTER_LIMIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn openrouter_limit_reached() -> bool {
    OPENROUTER_LIMIT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_openrouter_limit_reached(reached: bool) {
    OPENROUTER_LIMIT.store(reached, std::sync::atomic::Ordering::Relaxed);
}

static LAST_FALLBACK: OnceLock<Mutex<Option<FallbackEvent>>> = OnceLock::new();
thread_local! {
    static STT_RUN: std::cell::RefCell<Option<SttRunMeta>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn invalidate_key_readiness() {
    if let Some(cache) = READINESS_CACHE.get() {
        *cache.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Returns cached API key readiness (15 s TTL) safe to call from the UI loop.
pub fn key_readiness() -> KeyReadiness {
    if cfg!(test) {
        return KeyReadiness {
            gemini_ok: true,
            openrouter_ok: true,
        };
    }
    let cache = READINESS_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if let Some(cached) = guard.as_ref()
        && now.duration_since(cached.checked_at) < Duration::from_secs(15)
    {
        return cached.value;
    }
    let value = KeyReadiness {
        gemini_ok: super::secrets::has_gemini_key_fast(),
        openrouter_ok: super::secrets::has_openrouter_key_fast(),
    };
    *guard = Some(CachedReadiness {
        checked_at: now,
        value,
    });
    value
}

pub fn record_fallback(stage: &'static str, summary: impl Into<String>, detail: impl Into<String>) {
    let slot = LAST_FALLBACK.get_or_init(|| Mutex::new(None));
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(FallbackEvent {
        timestamp_ms: crate::history::now_ms(),
        stage,
        summary: summary.into(),
        detail: detail.into(),
    });
}

pub fn last_fallback() -> Option<FallbackEvent> {
    LAST_FALLBACK
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

pub fn clear_fallback() {
    *LAST_FALLBACK
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn clear_cleanup_warning() {
    let mut event = LAST_FALLBACK
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if event.as_ref().is_some_and(|e| e.stage == "Post-processing") {
        *event = None;
    }
}

pub(super) fn needs_cleanup_attention(reason: &str, basic: usize) -> bool {
    basic > 0 || reason.contains("edited on device with Cleanup v3")
}

/// Give the speaker the resolution. History retains the individual model results.
pub fn cleanup_message(reason: &str, basic: usize) -> (&'static str, &'static str) {
    let reason = reason.to_ascii_lowercase();
    // The name of a routed OpenRouter model may also contain "gemini".
    // Use the actual provider error to identify the credential.
    let gemini = reason.contains("gemini http ") || reason.contains("gemini api key ");
    if reason.contains("editor departed from transcript") {
        return (
            "Kept your words",
            "The edit strayed from the transcript. Retry in History.",
        );
    }
    if reason.contains(super::postproc::CHANGED_NAMES) {
        return (
            "Kept your words",
            "The edit changed a name or number you said. Retry in History.",
        );
    }
    if basic == 0 && reason.contains("edited on device with cleanup v3") {
        (
            "Used local cleanup",
            "The on-device editor checked the wording. Retry in History for a full rewrite.",
        )
    } else if basic == 0 && reason.contains("edited on device") {
        (
            "Edited on this device",
            "Your text is ready. History shows which model handled the backup.",
        )
    } else if basic == 0 {
        (
            "Edit complete",
            "Your edited text is ready. History shows which model finished it.",
        )
    } else if reason.contains("http 401")
        || reason.contains("api key not configured")
        || reason.contains("api key not valid")
        || reason.contains("invalid api key")
    {
        (
            if gemini {
                "Check your Gemini key"
            } else {
                "Check your OpenRouter key"
            },
            "Speech recognition worked. Update the cleanup key, then retry in History.",
        )
    } else if reason.contains("key spending limit") {
        (
            "OpenRouter key limit",
            "Check the spending limit on the OpenRouter key, then retry in History.",
        )
    } else if reason.contains("concurrent request budget") {
        (
            "OpenRouter is busy",
            "Wait for other requests to finish, then retry in History.",
        )
    } else if reason.contains("http 402") {
        (
            if gemini {
                "Check Gemini billing"
            } else {
                "Check OpenRouter billing"
            },
            "Check your billing settings, then retry cleanup in History.",
        )
    } else if reason.contains("http 403") {
        (
            if gemini {
                "Gemini denied access"
            } else {
                "OpenRouter denied access"
            },
            "Check model access and privacy settings, then retry cleanup in History.",
        )
    } else if reason.contains("http 429") {
        (
            if gemini {
                "Gemini rate limit (429)"
            } else {
                "OpenRouter rate limit (429)"
            },
            "Your transcript is intact. Check your quota or retry later in History.",
        )
    } else if reason.contains("timeout") || reason.contains("timed out") {
        (
            "Cleanup took too long",
            "Your transcript is intact. Retry cleanup in History when the connection improves.",
        )
    } else if reason.contains("incomplete") || reason.contains("truncat") {
        (
            "Cleanup stopped early",
            "Your transcript is intact. Retry cleanup in History.",
        )
    } else {
        (
            "Used basic cleanup",
            "Your transcript is intact. Review the details or retry cleanup in History.",
        )
    }
}

pub fn set_last_stt_run(meta: SttRunMeta) {
    STT_RUN.replace(Some(meta));
}

/// Capture metadata on the inference thread. It travels with the transcript,
/// even when other jobs finish while this one is waiting to be processed.
pub fn take_stt_fallback() -> Option<String> {
    let meta = STT_RUN.take()?;
    Some(format!(
        "Transcription used {} ({})",
        short_model_name(&meta.model_label),
        meta.fallback_reason?
    ))
}

/// Returns a short display label for a model id (e.g. `openai/gpt-6.1-terra` → `gpt-6.1-terra`).
pub fn short_model_name(model: &str) -> &str {
    super::catalog::display_id(model.trim())
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(model.trim())
}

/// Keep the recovery outcome and explain why it was needed. Emit only
/// recognized categories, never upstream messages, model IDs or request data.
pub(super) fn cleanup_diagnostic(reason: &str, basic: usize) -> String {
    let (summary, detail) = cleanup_message(reason, basic);
    let mut causes = Vec::new();
    for failure in reason.split(';') {
        let Some((at, provider)) = ["Gemini HTTP ", "OpenRouter HTTP "]
            .iter()
            .find_map(|provider| failure.find(provider).map(|pos| (pos, provider)))
        else {
            continue;
        };
        let status = &failure[at + provider.len()..];
        if (status.starts_with("403") || status.starts_with("429"))
            && let Some(cause) = humanize_cloud_error(&failure[at..])
            && !causes.contains(&cause)
        {
            causes.push(cause);
        }
    }
    if causes.is_empty() {
        return format!("{summary} — {detail}");
    }
    let outcome = if basic == 0 {
        summary
    } else {
        "Used basic cleanup"
    };
    format!("{outcome} — {}", causes.join("; "))
}

/// Maps raw Gemini / OpenRouter / HTTP error strings into calm, actionable one-liners.
pub fn humanize_cloud_error(raw: &str) -> Option<String> {
    let lower = raw.to_ascii_lowercase();
    let is_gemini = lower.contains("gemini");
    let is_openrouter = lower.contains("openrouter");
    let is_cloud = is_gemini || is_openrouter || lower.contains("cloud transcription");

    if !is_cloud {
        return None;
    }

    let provider = if is_gemini && is_openrouter {
        "Cloud"
    } else if is_gemini {
        "Gemini"
    } else if is_openrouter {
        "OpenRouter"
    } else {
        "Cloud"
    };

    if lower.contains("api key not configured") || lower.contains("api key missing") {
        return Some(if is_gemini && !is_openrouter {
            "Gemini API key missing — check Keychain or config".to_owned()
        } else if is_openrouter && !is_gemini {
            "OpenRouter API key missing — check Keychain or config".to_owned()
        } else {
            "Cloud API key missing — check Keychain or config".to_owned()
        });
    }
    if lower.contains("http 403") {
        let action = if lower.contains("key spending limit") {
            "check your key spending limit"
        } else if lower.contains("concurrent request budget") {
            "wait for other requests to finish"
        } else {
            "check model access and provider privacy settings"
        };
        return Some(format!("{provider} denied access (403) — {action}"));
    }
    if lower.contains("http 401")
        || lower.contains("unauthorized")
        || lower.contains("api key not valid")
        || lower.contains("invalid api key")
    {
        return Some(format!("{provider} API key rejected (401)"));
    }
    if lower.contains("http 429")
        || lower.contains("rate limit")
        || lower.contains("rate-limit")
        || lower.contains("quota exceeded")
        || lower.contains("resource_exhausted")
    {
        return Some(format!(
            "{provider} rate-limited (429) — retry later or check your quota"
        ));
    }
    if lower.contains("http 500")
        || lower.contains("http 502")
        || lower.contains("http 503")
        || lower.contains("http 504")
        || lower.contains("service unavailable")
        || lower.contains("bad gateway")
    {
        return Some(format!("{provider} service temporarily unavailable"));
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return Some(format!("{provider} transcription timed out"));
    }
    if lower.contains("dns")
        || lower.contains("connection refused")
        || lower.contains("network is unreachable")
        || lower.contains("failed to connect")
        || lower.contains("connection reset")
    {
        return Some("No internet connection for cloud transcription".to_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_limits_are_actionable_even_after_a_successful_backup() {
        let message = cleanup_diagnostic(
            "Gemini HTTP 429; gemini-test failed (OpenRouter HTTP 403: private); edited on device",
            0,
        );
        assert!(message.starts_with("Edited on this device"));
        assert!(message.contains("Gemini rate-limited (429)"));
        assert!(message.contains("OpenRouter denied access (403)"));
        assert!(message.contains("model access"));
        assert!(!message.contains("private"));
        assert!(!message.contains("gemini-test"));
        assert!(
            humanize_cloud_error("OpenRouter HTTP 403: key spending limit")
                .unwrap()
                .contains("key spending limit")
        );
    }

    #[test]
    fn complete_edits_stay_quiet_but_reduced_results_need_attention() {
        assert!(!needs_cleanup_attention(
            "failed (OpenRouter HTTP 402); used editor",
            0
        ));
        assert!(!needs_cleanup_attention(
            "edited on device with Apple Intelligence",
            0
        ));
        assert!(needs_cleanup_attention(
            "Part 2: edited on device with Cleanup v3",
            0
        ));
        assert!(needs_cleanup_attention("Basic cleanup on 1 of 3 parts", 1));
        assert_eq!(
            cleanup_message("OpenRouter HTTP 402: key spending limit", 1).0,
            "OpenRouter key limit"
        );
    }

    #[test]
    fn cleanup_guidance_separates_incomplete_edits_auth_and_rate_limits() {
        assert_eq!(
            cleanup_message("OpenRouter returned an incomplete generation", 1).0,
            "Cleanup stopped early"
        );
        assert_eq!(
            cleanup_message("OpenRouter HTTP 401", 1).0,
            "Check your OpenRouter key"
        );
        assert_eq!(
            cleanup_message("OpenRouter HTTP 429", 1).0,
            "OpenRouter rate limit (429)"
        );
        assert_eq!(
            cleanup_message("gemini-flash failed (Gemini API key not valid)", 1).0,
            "Check your Gemini key"
        );
        assert_eq!(
            cleanup_message("gemini-flash failed (OpenRouter HTTP 403)", 1).0,
            "OpenRouter denied access"
        );
        assert_eq!(
            cleanup_message("Gemini HTTP 429", 1).0,
            "Gemini rate limit (429)"
        );
        assert_eq!(cleanup_message("OpenRouter HTTP 503", 0).0, "Edit complete");
    }

    #[test]
    fn humanizes_cloud_errors_without_losing_provider_context() {
        assert_eq!(
            humanize_cloud_error("Gemini API key not configured. Set GEMINI_API_KEY").as_deref(),
            Some("Gemini API key missing — check Keychain or config")
        );
        assert_eq!(
            humanize_cloud_error("Gemini Transcribe HTTP 401 (gemini-transcribe-1): bad key")
                .as_deref(),
            Some("Gemini API key rejected (401)")
        );
        assert_eq!(
            humanize_cloud_error("OpenRouter audio error (HTTP 429): rate limit exceeded")
                .as_deref(),
            Some("OpenRouter rate-limited (429) — retry later or check your quota")
        );
        assert_eq!(
            humanize_cloud_error("Gemini Transcribe HTTP 503: upstream unavailable").as_deref(),
            Some("Gemini service temporarily unavailable")
        );
        assert_eq!(
            humanize_cloud_error("Gemini Transcribe request failed: operation timed out")
                .as_deref(),
            Some("Gemini transcription timed out")
        );
        assert_eq!(
            humanize_cloud_error("OpenRouter audio request failed: dns failed").as_deref(),
            Some("No internet connection for cloud transcription")
        );
        assert_eq!(humanize_cloud_error("No microphone is available"), None);
    }

    #[test]
    fn records_and_clears_fallback_events() {
        clear_fallback();
        assert_eq!(last_fallback(), None);
        record_fallback("Transcription", "Used OpenRouter fallback", "HTTP 503");
        let ev = last_fallback().expect("recorded");
        assert_eq!(ev.stage, "Transcription");
        assert_eq!(ev.summary, "Used OpenRouter fallback");
        clear_fallback();
        assert_eq!(last_fallback(), None);
    }

    #[test]
    fn short_model_name_strips_org_prefix() {
        assert_eq!(short_model_name("openai/gpt-6.1-terra"), "gpt-6.1-terra");
        assert_eq!(
            short_model_name("gemini-transcribe-1"),
            "gemini-transcribe-1"
        );
    }
}
