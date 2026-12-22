//! What happens to a dictation's words after a rewriter, before they paste.

use super::{Processed, ProcessingObservation};
use crate::app_settings::DictationStyle;

/// Every rewriter outside Clean and Elevate hands its text through here, as
/// they do through `settle`. One that changed a version or a saved word gives
/// way to what was `said`.
pub(super) fn keep_names(
    said: &str,
    (text, observation): (String, Option<ProcessingObservation>),
) -> (String, Option<ProcessingObservation>) {
    if text == said {
        return (text, observation);
    }
    match crate::cantrip::postproc::keep_names(said, &text) {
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
    fn a_rewrite_that_changes_a_version_gives_way_to_what_was_said() {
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
                keep_names(said, (kept.into(), seen(None))),
                (kept.to_owned(), seen(None))
            );
        }
        for changed in [
            "Ask Sonnet 3.5 to review the plan, then ship it.",
            "Pide a Sonnet 3.5 que revise el plan y publícalo.",
            "Ask Claude to review the plan, then ship it.",
        ] {
            assert_eq!(
                keep_names(said, (changed.into(), seen(None))),
                (
                    said.to_owned(),
                    seen(Some("editor changed a name or number"))
                ),
                "{changed}"
            );
        }
    }
}
