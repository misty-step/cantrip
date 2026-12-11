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
static LAST_FALLBACK: OnceLock<Mutex<Option<FallbackEvent>>> = OnceLock::new();
static LAST_STT_RUN: OnceLock<Mutex<Option<SttRunMeta>>> = OnceLock::new();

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

pub fn set_last_stt_run(meta: SttRunMeta) {
    *LAST_STT_RUN
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(meta);
}

/// Takes and clears the latest STT fallback reason, if the most recent STT run fell back.
pub fn take_last_stt_fallback() -> Option<(String, String)> {
    let mut guard = LAST_STT_RUN
        .get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let meta = guard.as_mut()?;
    let reason = meta.fallback_reason.take()?;
    Some((meta.model_label.clone(), reason))
}

/// Returns a short display label for a model id (e.g. `openai/gpt-6.1-terra` → `gpt-6.1-terra`).
pub fn short_model_name(model: &str) -> &str {
    model
        .trim()
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(model.trim())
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
    if lower.contains("http 401")
        || lower.contains("http 403")
        || lower.contains("unauthorized")
        || lower.contains("api key not valid")
        || lower.contains("invalid api key")
    {
        return Some(format!("{provider} API key rejected (401/403)"));
    }
    if lower.contains("http 429")
        || lower.contains("rate limit")
        || lower.contains("rate-limit")
        || lower.contains("quota exceeded")
        || lower.contains("resource_exhausted")
    {
        return Some(format!(
            "{provider} rate-limited (429) — try again in a moment"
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
    fn humanizes_cloud_errors_without_losing_provider_context() {
        assert_eq!(
            humanize_cloud_error("Gemini API key not configured. Set GEMINI_API_KEY").as_deref(),
            Some("Gemini API key missing — check Keychain or config")
        );
        assert_eq!(
            humanize_cloud_error("Gemini Transcribe HTTP 401 (gemini-transcribe-1): bad key")
                .as_deref(),
            Some("Gemini API key rejected (401/403)")
        );
        assert_eq!(
            humanize_cloud_error("OpenRouter audio error (HTTP 429): rate limit exceeded")
                .as_deref(),
            Some("OpenRouter rate-limited (429) — try again in a moment")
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
