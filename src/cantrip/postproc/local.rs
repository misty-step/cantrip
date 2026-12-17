//! A per-take editor serializes local inference across independent windows.
//! Each available editor gets the original section once.
mod ollama;
pub(crate) use ollama::stop_children;
use std::time::Duration;

use super::PostProcOutcome;

fn apple_ready() -> bool {
    #[cfg(target_os = "macos")]
    if !cfg!(test) {
        return crate::apple_intelligence::availability().is_available();
    }
    false
}

fn apple(prompt: &str, input: &str, time: Duration) -> Option<String> {
    #[cfg(target_os = "macos")]
    if apple_ready() {
        return crate::apple_intelligence::generate_text(prompt, input, 0.1, time).ok();
    }
    let _ = (prompt, input, time);
    None
}

pub(in crate::cantrip) fn prepare() -> bool {
    apple_ready() || ollama::Server::start(true).is_some()
}

/// Providers check their own completion metadata. A missing or blank
/// answer leaves the previous result intact for the next editor.
fn accept(result: &mut PostProcOutcome, model: &str, answer: Option<String>) -> bool {
    let Some(text) = answer.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    result.text = text.to_owned();
    result.used_model = true;
    result.model = Some(format!("On device · {model}"));
    result.basic_windows = 0;
    result
        .fallback_reason
        .get_or_insert_with(String::new)
        .push_str(&format!("; edited on device with {model}"));
    true
}

#[derive(Default)]
pub(super) struct Session {
    ollama: Option<Option<ollama::Server>>,
    checked_tagger: bool,
}

impl Session {
    pub(super) fn recover(
        &mut self,
        result: &mut PostProcOutcome,
        input: &str,
        prompt: &str,
        language: &str,
        hints: Option<&str>,
    ) {
        // Local decoding can be much slower than a hosted model. Allocate
        // a fresh allowance per section, including cold runtime startup.
        let timeout = Duration::from_millis(60_000 + input.len() as u64 * 80);
        let annotated = hints.map(|s| super::user_content(input, Some(s)));
        let evidence = annotated.as_deref().unwrap_or(input);
        if accept(
            result,
            "Apple Intelligence",
            apple(prompt, evidence, timeout),
        ) {
            return;
        }
        let provision = crate::cantrip::offline::prepare_inline();
        // A child may have exited between two sections of a long take.
        // A missing executable or a failed launch is tried once per take.
        if self
            .ollama
            .as_mut()
            .and_then(Option::as_mut)
            .is_some_and(ollama::Server::stopped)
        {
            self.ollama = None;
        }
        let server = self
            .ollama
            .get_or_insert_with(|| ollama::Server::start(provision));
        if let Some(server) = server
            && accept(
                result,
                &format!("Ollama · {}", server.model),
                server.generate(prompt, evidence, timeout),
            )
        {
            return;
        }
        if crate::dictation::cleanup::applies_to(language) {
            if provision && !self.checked_tagger {
                self.checked_tagger = true;
                crate::dictation::cleanup::prepare_backup();
            }
            if accept(
                result,
                "Cleanup v3",
                crate::dictation::cleanup::backup(input),
            ) {
                return;
            }
        }
        result
            .fallback_reason
            .get_or_insert_with(String::new)
            .push_str("; on-device editing unavailable");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::cleanup::stand_in_v2;

    #[test]
    fn a_complete_rewrite_can_remove_a_repeated_negative() {
        let input = "I never I would never erase the original";
        let mut outcome = PostProcOutcome::basic(input, "offline");
        let rewrite = "I would never erase the original.";
        assert!(accept(&mut outcome, "Editor", Some(rewrite.into())));
        assert_eq!(outcome.text, rewrite);
        assert_eq!(outcome.basic_windows, 0);
        assert!(outcome.used_model);
    }

    #[test]
    fn empty_or_incomplete_results_leave_the_original_for_the_next_editor() {
        for answer in [None, Some(String::new()), Some("  \n ".into())] {
            let mut outcome = PostProcOutcome::basic("keep the original", "offline");
            assert!(!accept(&mut outcome, "Editor", answer));
            assert_eq!(outcome.text, "keep the original");
            assert_eq!(outcome.basic_windows, 1);
            assert!(!outcome.used_model);
            assert_eq!(outcome.fallback_reason.as_deref(), Some("offline"));
        }
    }

    #[test]
    fn tagger_uses_the_original_section_and_reports_recovery() {
        let original = "um keep the 12 copies and do not delete the original";
        let mut outcome = PostProcOutcome::basic(original, "OpenRouter HTTP 503");
        stand_in_v2(Some(Ok(&["um"])));
        Session::default().recover(&mut outcome, original, "", "en-US", None);
        stand_in_v2(None);
        assert!(outcome.used_model);
        assert_eq!(outcome.basic_windows, 0);
        assert!(outcome.text.contains("12") && outcome.text.contains("not"));
        assert_eq!(outcome.model.as_deref(), Some("On device · Cleanup v3"));
        let reason = outcome.fallback_reason.unwrap();
        assert!(reason.contains("503") && reason.contains("edited on device"));
        assert!(!reason.contains("copies"));
    }

    #[test]
    fn no_available_local_runtime_keeps_original_and_allows_retry() {
        let input = "keep all 12 copies";
        for language in ["auto", "en", "de"] {
            let mut outcome = PostProcOutcome::basic(input, "offline");
            Session::default().recover(&mut outcome, input, "", language, None);
            assert!(!outcome.used_model);
            assert_eq!(outcome.text, input);
            assert_eq!(outcome.basic_windows, 1);
            assert!(
                outcome
                    .fallback_reason
                    .unwrap()
                    .contains("on-device editing unavailable")
            );
        }
    }
}
