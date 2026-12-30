//! What happens to a dictation's words after a rewriter, before they paste.

use super::{Processed, ProcessingObservation};
use crate::app_settings::DictationStyle;

/// Every rewriter outside Clean and Elevate hands its text through here, as
/// they do through `settle`. Only a failed generation gives way to the input.
pub(super) fn finish_rewrite(
    said: &str,
    (text, observation): (String, Option<ProcessingObservation>),
) -> (String, Option<ProcessingObservation>) {
    if text == said {
        return (text, observation);
    }
    match crate::cantrip::postproc::finish_rewrite(said, &text) {
        Ok(text) => (text, observation),
        Err(reason) => {
            tracing::warn!(reason, "dictation rewrite set aside");
            let observation = observation.map(|seen| ProcessingObservation {
                fallback: Some(reason.into()),
                ..seen
            });
            (said.to_owned(), observation)
        }
    }
}

pub(super) fn with_style(
    mut processed: Processed,
    style: Option<DictationStyle>,
    is_dictation: bool,
    language: &str,
    tech_terms: Option<&[String]>,
) -> Processed {
    processed.text =
        crate::dictation::style::format_dictation(&processed.text, style, is_dictation, language);
    // Verbatim keeps the model's words exactly as heard.
    if let Some(terms) = tech_terms
        && style != Some(DictationStyle::Verbatim)
    {
        processed.text =
            crate::dictation::tech_words::apply_if(&processed.text, language, true, terms);
    }
    processed
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Neutral voice, Rewrite as a prompt, both cleanups and a mode's own
    /// rewrite share this step. Clean and Elevate have theirs in `postproc`.
    #[test]
    fn mode_rewrites_can_change_names_and_versions() {
        let said = "ask Sonnet 5.6 to review the plan then ship it";
        let seen = |fallback: Option<&str>| {
            Some(ProcessingObservation {
                profile: "Mode".into(),
                latency_ms: 7,
                model: None,
                fallback: fallback.map(String::from),
            })
        };
        for kept in [
            "Ask Sonnet 5.6 to review the plan, then ship it.",
            "Goal: ship the plan\nDone when:\n- Sonnet 5.6 has reviewed it",
            "Pide a Sonnet 5.6 que revise el plan y publícalo.",
        ] {
            assert_eq!(
                finish_rewrite(said, (kept.into(), seen(None))),
                (kept.to_owned(), seen(None))
            );
        }
        let changed = "Ask Claude 3.5 to review the plan.";
        assert_eq!(
            finish_rewrite(said, (changed.into(), seen(None))),
            (changed.into(), seen(None))
        );
        assert_eq!(
            finish_rewrite(said, (" ".into(), seen(None))),
            (said.into(), seen(Some("Empty editor response")))
        );
    }
}
