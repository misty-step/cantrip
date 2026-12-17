//! Shared request handling for speech and cleanup. The engine thread still
//! owns all local inference. Only independent HTTP requests run concurrently.

use color_eyre::eyre::{Result, bail, eyre};

pub(in crate::cantrip) const BATCH: usize = 3;

/// Wisp uses its own caption. Keep the separate notice for alternate
/// styles only, and never cover a more important failure there.
#[cfg(not(test))]
pub(in crate::cantrip) fn progress(
    stage: &'static str,
    done: usize,
    total: usize,
) -> Option<crate::rune_hud::parts::Batch> {
    use crate::cantrip::{checkpoints, health};
    use crate::dictation::indicator::Readout;
    if total < 2 || done >= total || checkpoints::current().is_none() {
        return None;
    }
    let first = done + 1;
    let last = (done + BATCH).min(total);
    // The notch preference only positions Wisp. It still draws its own readout.
    if crate::labs::classic_indicator() || crate::labs::liquid_glass_hud() {
        if !health::last_fallback().is_some_and(|event| {
            crate::history::now_ms().saturating_sub(event.timestamp_ms) < 8_000
        }) {
            crate::rune_ui::live_text::show_progress(stage, first, last, total);
        }
        return None;
    }
    let readout = if stage == "Editing" {
        Readout::Editing
    } else {
        Readout::Transcribing
    };
    Some(crate::rune_hud::parts::show(readout, first, last, total))
}

/// Keep at most one small batch in flight and join in input order, even
/// when a provider retries or returns chunks out of order. The caller does
/// one request itself. If an auxiliary worker cannot start, run it inline.
pub(in crate::cantrip) fn in_order<T: Sync, R: Send>(
    batch: &[T],
    request: impl Fn(usize, &T) -> R + Sync,
) -> Vec<R> {
    assert!(batch.len() <= BATCH);
    let Some((first, others)) = batch.split_first() else {
        return vec![];
    };
    if others.is_empty() {
        return vec![request(0, first)];
    }
    std::thread::scope(|scope| {
        let workers = others
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let request = &request;
                std::thread::Builder::new()
                    .name("cantrip-cloud".into())
                    .spawn_scoped(scope, move || request(i + 1, item))
            })
            .collect::<Vec<_>>();
        let mut results = vec![request(0, first)];
        for (worker, item) in workers.into_iter().zip(others) {
            results.push(match worker {
                Ok(handle) => handle
                    .join()
                    .unwrap_or_else(|err| std::panic::resume_unwind(err)),
                Err(_) => request(results.len(), item),
            });
        }
        results
    })
}

/// Even a successful HTTP response may contain a partial generation.
/// Never echo upstream bodies or error messages into diagnostics: providers
/// can quote arbitrary private input in these fields.
pub(in crate::cantrip) fn openrouter_text(status: u16, body: &str) -> Result<String> {
    if matches!(status, 402 | 403)
        && let Ok(error) = serde_json::from_str::<serde_json::Value>(body)
    {
        // Retain only known categories. Messages can include key identifiers.
        match error["error"]["metadata"]["limit_source"].as_str() {
            Some("openrouter_key_limit") => {
                crate::cantrip::health::set_openrouter_limit_reached(true);
                bail!("OpenRouter HTTP {status}: key spending limit")
            }
            Some("openrouter_in_flight_budget") => {
                bail!("OpenRouter HTTP {status}: concurrent request budget")
            }
            _ => {}
        }
    }
    if !(200..300).contains(&status) {
        bail!("OpenRouter HTTP {status}");
    }
    let response: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| eyre!("Invalid OpenRouter response (HTTP {status})"))?;
    if response.get("error").is_some_and(|value| !value.is_null()) {
        bail!("OpenRouter returned a provider error (HTTP {status})");
    }
    crate::cantrip::health::set_openrouter_limit_reached(false);
    let choice = &response["choices"][0];
    if choice["finish_reason"] != "stop"
        || !choice["error"].is_null()
        || !choice["message"]["refusal"].is_null()
    {
        bail!("OpenRouter returned an incomplete generation");
    }
    choice["message"]["content"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| eyre!("OpenRouter returned an empty response"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credit_errors_only_expose_known_budget_categories() {
        for (source, expected) in [
            (
                "openrouter_key_limit",
                "OpenRouter HTTP 402: key spending limit",
            ),
            (
                "openrouter_in_flight_budget",
                "OpenRouter HTTP 402: concurrent request budget",
            ),
            ("private", "OpenRouter HTTP 402"),
        ] {
            let body = serde_json::json!({"error":{"metadata":{"limit_source":source},"message":"private"}});
            assert_eq!(
                openrouter_text(402, &body.to_string())
                    .unwrap_err()
                    .to_string(),
                expected
            );
        }
    }

    #[test]
    fn key_limit_403_is_distinct_from_a_permissions_error() {
        let limit =
            r#"{"error":{"message":"private","metadata":{"limit_source":"openrouter_key_limit"}}}"#;
        assert_eq!(
            openrouter_text(403, limit).unwrap_err().to_string(),
            "OpenRouter HTTP 403: key spending limit"
        );
        assert_eq!(
            openrouter_text(403, "private").unwrap_err().to_string(),
            "OpenRouter HTTP 403"
        );
    }

    #[test]
    fn never_accepts_or_logs_partial_generation() {
        let body = r#"{"choices":[{"finish_reason":"stop","message":{"content":"sensitive"}}]}"#;
        assert_eq!(openrouter_text(200, body).unwrap(), "sensitive");
        for (status, response) in [
            (400, body.to_owned()),
            (200, body.replace("sensitive", "   ")),
            (200, body.replace(r#""sensitive""#, "123")),
            (
                200,
                body.replace(r#""content""#, r#""refusal":"sensitive","content""#),
            ),
            (
                200,
                body.replace(r#""message""#, r#""error":{"code":500},"message""#),
            ),
            (200, body.replace("stop", "length")),
            (200, body.replace("stop", "content_filter")),
            (200, body.replace("finish_reason", "absent")),
            (200, r#"{"error":{"message":"sensitive"}}"#.to_owned()),
            (200, "sensitive".to_owned()),
        ] {
            let error = openrouter_text(status, &response).unwrap_err();
            assert!(!format!("{error:#}").contains("sensitive"));
        }
    }
}
