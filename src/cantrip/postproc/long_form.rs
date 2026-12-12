//! Request sizing and ordered assembly. A failed chunk retains its own
//! deterministic text. Other successful chunks still reach the user.
use super::PostProcOutcome;
use crate::cantrip::transcribe::cloud;

const WINDOW_BYTES: usize = 4 * 1024;

/// A byte per token covers even punctuation-heavy identifiers. Leave room
/// for expanded spellings, paragraph formatting and reasoning. Each request
/// is bounded by the input window, never by the total length of the take.
pub(super) fn output_tokens(text: &str) -> usize {
    text.len().saturating_add(512)
}

/// Existing config files contain a 6s timeout. Treat this as a floor and
/// budget an extra 15ms per input byte for generation on *both* models.
pub(super) fn timeout_ms(configured: u64, text: &str) -> u64 {
    configured
        .max(12_000)
        .saturating_add((text.len() as u64).saturating_mul(15))
}

/// Prefer the end of a sentence in the latter half of the window. Keep
/// separators with their original span, including paragraph breaks.
fn split(mut text: &str) -> Vec<&str> {
    let mut windows = Vec::new();
    while text.len() > WINDOW_BYTES {
        let head = &text[..text.floor_char_boundary(WINDOW_BYTES)];
        let mut sentence = None;
        let mut word = None;
        for (i, c) in head.char_indices() {
            if c.is_whitespace() {
                word = Some(i + c.len_utf8());
                if head[..i].ends_with(['.', '?', '!']) || c == '\n' {
                    sentence = word;
                }
            } else if matches!(c, '。' | '？' | '！') {
                sentence = Some(i + c.len_utf8());
            }
        }
        let end = sentence
            .filter(|&i| i >= WINDOW_BYTES / 2)
            .or(word)
            .unwrap_or(head.len());
        let (chunk, tail) = text.split_at(end);
        windows.push(chunk);
        text = tail;
    }
    if !text.is_empty() {
        windows.push(text);
    }
    windows
}

pub(super) fn process_windows(
    input: &str,
    request: impl Fn(usize, &str, bool) -> PostProcOutcome + Sync,
) -> PostProcOutcome {
    if input.len() <= WINDOW_BYTES {
        return request(0, input, false);
    }
    let windows = split(input);
    let mut text = String::with_capacity(input.len());
    let mut models = Vec::new();
    let mut failures = Vec::new();
    let mut basic = 0;
    let mut rejected = false;
    let mut skip_cloud = false;
    for (batch_index, batch) in windows.chunks(cloud::BATCH).enumerate() {
        let start = batch_index * cloud::BATCH;
        #[cfg(not(test))]
        cloud::progress("Cleaning up", start, windows.len());
        let results = cloud::in_order(batch, |offset, chunk| {
            let body = chunk.trim();
            (!body.is_empty()).then(|| request(start + offset, body, skip_cloud))
        });
        let all_failed = results
            .iter()
            .all(|result| result.as_ref().is_some_and(PostProcOutcome::cloud_failed));
        for (offset, (chunk, result)) in batch.iter().zip(results).enumerate() {
            let Some(result) = result else {
                text.push_str(chunk);
                continue;
            };
            rejected |= result.rejected;
            if let Some(model) = result.model {
                if !models.contains(&model) {
                    models.push(model);
                }
            } else {
                basic += 1;
            }
            if let Some(reason) = result.fallback_reason {
                failures.push(format!("Part {}: {reason}", start + offset + 1));
            }
            text.push_str(&chunk[..chunk.len() - chunk.trim_start().len()]);
            text.push_str(&result.text);
            text.push_str(&chunk[chunk.trim_end().len()..]);
        }
        // A full batch of provider failures skips cloud requests for the
        // rest of this take. Local models and valid checkpoints still run.
        skip_cloud |= all_failed;
    }
    if basic != 0 {
        failures.push(format!(
            "Basic cleanup on {basic} of {} parts",
            windows.len()
        ));
    }
    let model = match models.as_slice() {
        [] => None,
        [model] => Some(model.to_owned()),
        multiple => Some(
            multiple
                .iter()
                .map(|m| crate::cantrip::health::short_model_name(m))
                .collect::<Vec<_>>()
                .join(" + "),
        ),
    };
    PostProcOutcome {
        text,
        used_model: model.is_some(),
        basic_windows: basic,
        rejected,
        model,
        fallback_reason: (!failures.is_empty()).then(|| failures.join("; ")),
        latency_ms: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::config::PostProcMode;
    use color_eyre::eyre::eyre;

    #[test]
    fn sixty_minute_take_preserves_order_paragraphs_and_failed_part() {
        let input = (0..9_000)
            .map(|n| format!("word{n}.  \n"))
            .collect::<String>();
        let output = process_windows(&input, |_, chunk, _| {
            assert!(chunk.len() <= WINDOW_BYTES);
            super::super::run_with_fallback(
                chunk,
                PostProcMode::Clean,
                ("one", "", &[]),
                Some(("two", "", &[])),
                |(model, _, _, deadline), _| {
                    assert!(deadline > 12_000);
                    if chunk.contains("word3500.") || model == "one" && chunk.contains("word5410.")
                    {
                        return Err(eyre!("timeout"));
                    }
                    Ok(chunk.to_owned())
                },
                timeout_ms(6_000, chunk),
                None,
            )
        });
        assert_eq!(output.text, input);
        assert!(output.used_model);
        assert_eq!(output.basic_windows, 1);
        assert_eq!(output.model.as_deref(), Some("one + two"));
        let reason = output.fallback_reason.unwrap();
        assert!(reason.contains("used two"));
        assert!(reason.contains("Basic cleanup on 1 of"));
    }

    #[test]
    fn a_batch_of_rejected_edits_does_not_disable_cleaning_later_sections() {
        let input = "Keep 12. ".repeat(2500);
        let output = process_windows(&input, |index, chunk, _| {
            super::super::run_with_fallback(
                chunk,
                PostProcMode::Clean,
                ("clean", "", &[]),
                None,
                |_, _| {
                    Ok(if index < cloud::BATCH {
                        chunk.replace("12", "120")
                    } else {
                        chunk.replace("Keep", "KEEP")
                    })
                },
                12_000,
                None,
            )
        });
        assert!(output.used_model && output.rejected);
        assert_eq!(output.basic_windows, cloud::BATCH);
        assert!(output.text.starts_with("Keep 12."));
        assert!(output.text.trim().ends_with("KEEP 12."));
        assert_eq!(output.text.matches("12.").count(), 2500);
    }

    #[test]
    fn outage_short_circuits_and_preserves_every_byte_including_unicode() {
        let input = "語".repeat(WINDOW_BYTES * 4) + "。\n\n  Last words.";
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let output = process_windows(&input, |_, chunk, skip| {
            if skip {
                return PostProcOutcome::basic(chunk, "offline");
            }
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            super::super::run_with_fallback(
                chunk,
                PostProcMode::Clean,
                ("one", "", &[]),
                Some(("two", "", &[])),
                |_, _| Err(eyre!("timeout")),
                timeout_ms(6_000, chunk),
                None,
            )
        });
        assert_eq!(
            calls.load(std::sync::atomic::Ordering::Relaxed),
            cloud::BATCH
        );
        assert_eq!(output.text, input);
        assert_eq!(output.model, None);
        assert!(!output.used_model);
    }

    #[test]
    fn after_a_provider_outage_every_remaining_section_still_runs_locally() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let original = "save the 12 copies. ".repeat(3500) + "Last sentence.";
        let calls = AtomicUsize::new(0);
        let recovered = AtomicUsize::new(0);
        let result = process_windows(&original, |_, input, skip| {
            if !skip {
                calls.fetch_add(1, Ordering::Relaxed);
            }
            recovered.fetch_add(1, Ordering::Relaxed);
            let mut outcome = PostProcOutcome::basic(input, "cloud unavailable");
            outcome.model = Some("On device · Test".to_owned());
            outcome.used_model = true;
            outcome.basic_windows = 0;
            outcome.text = input.to_uppercase();
            outcome
        });
        assert_eq!(calls.load(Ordering::Relaxed), cloud::BATCH);
        assert_eq!(recovered.load(Ordering::Relaxed), split(&original).len());
        assert_eq!(result.text, original.to_uppercase());
        assert_eq!(result.basic_windows, 0);
    }

    #[test]
    fn legacy_timeout_grows_for_long_requests_and_token_budget_scales() {
        let words = "continue speaking ".repeat(249);
        assert!(timeout_ms(6_000, &words) > 60_000);
        assert!(timeout_ms(90_000, &words) > 90_000);
        assert!(output_tokens(&words) > 1_200);
        assert!(output_tokens("hello") < output_tokens(&words));
    }
}
