//! A second reading is evidence, never an instruction to replace text.
//! Only primary words and already permitted vocabulary can leave the device.

use super::{Attempt, TranscriptionProvider};
use color_eyre::eyre::Result;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

#[derive(Clone, PartialEq, Eq)]
struct Disagreement {
    phrase: String,
    spelling: String,
}

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Names(Arc<OnceLock<Vec<Disagreement>>>);

impl std::fmt::Debug for Names {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Names(..)")
    }
}

impl Names {
    pub(crate) fn hints(&self, window: &str, vocabulary: &[String]) -> Option<String> {
        let pairs = self
            .0
            .get()?
            .iter()
            .filter(|hint| {
                vocabulary.contains(&hint.spelling)
                    && window.matches(&hint.phrase).take(2).count() == 1
            })
            .map(|hint| serde_json::json!({"passage": hint.phrase, "possible_name":hint.spelling}))
            .take(8)
            .collect::<Vec<_>>();
        (!pairs.is_empty()).then(|| {
            let evidence = serde_json::Value::Array(pairs);
            format!("A second reading of the audio suggests these names. Use only where the meaning agrees.\n{evidence}\n\nDictation:")
        })
    }
}

pub(super) struct Review {
    vocabulary: Vec<String>,
    found: Vec<Disagreement>,
}

impl Review {
    pub(super) fn new(vocabulary: Vec<String>) -> Self {
        Self {
            vocabulary,
            found: vec![],
        }
    }
    pub(super) fn finish(self, names: &Names) {
        let _ = names.0.set(self.found);
    }

    /// Only the network batch moves to a worker. The existing engine owns
    /// local inference throughout. Stop scheduling work as soon as the
    /// network replies, even halfway through a long dictation.
    pub(super) fn alongside(
        &mut self,
        batch: &[&[f32]],
        request: impl Fn() -> Vec<Result<Attempt>> + Sync,
        mut listen: impl FnMut(&[f32]) -> Option<String>,
    ) -> Vec<Result<Attempt>> {
        std::thread::scope(|scope| {
            let Ok(remote) = std::thread::Builder::new()
                .name("cantrip-speech".into())
                .spawn_scoped(scope, &request)
            else {
                return request();
            };
            let mut readings = vec![String::new(); batch.len()];
            let mut order: Vec<_> = (0..batch.len()).collect();
            order.sort_by_key(|&i| batch[i].len());
            'listening: for i in order {
                for span in crate::transcription::gguf_session::chunk_ranges(
                    batch[i],
                    30 * super::SAMPLE_RATE_HZ as usize,
                ) {
                    if remote.is_finished() {
                        break 'listening;
                    }
                    let Some(text) = listen(&batch[i][span]) else {
                        break 'listening;
                    };
                    readings[i].push(' ');
                    readings[i].push_str(&text);
                }
            }
            let results = remote
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e));
            for (result, local) in results.iter().zip(readings) {
                if let Ok(Attempt::Complete(primary)) = result
                    && primary.provider != TranscriptionProvider::Local
                    && !local.is_empty()
                {
                    self.compare(&primary.text, &local);
                }
            }
            results
        })
    }

    // Compare short spans bounded by the same two words on both sides.
    // Require unique context and one unambiguous spelling. Ignore insertions,
    // uncertainty and repeated passages instead of trying to repair them.
    fn compare(&mut self, primary: &str, local: &str) {
        let source = words(primary);
        let alternative = words(local);
        let other = passages(&alternative);
        let terms = self
            .vocabulary
            .iter()
            .map(|s| (compact(s), s))
            .collect::<Vec<_>>();
        for (key, span) in passages(&source) {
            let (Some((original, passage)), Some(Some((heard, _)))) = (span, other.get(&key))
            else {
                continue;
            };
            let spoken = compact(heard);
            let main = compact(original);
            if spoken == main
                || !(6..=48).contains(&spoken.len())
                || terms.iter().any(|(t, _)| *t == main)
            {
                continue;
            }
            let mut plausible = terms.iter().filter(|(term, _)| {
                term.len().abs_diff(spoken.len()) <= 1
                    && crate::dictation::short_terms::edit_distance(term, &spoken) <= 1
            });
            let Some((_, spelling)) = plausible.next() else {
                continue;
            };
            if plausible.next().is_some() {
                continue;
            }
            let hint = Disagreement {
                phrase: passage.to_string(),
                spelling: (*spelling).clone(),
            };
            if !self.found.contains(&hint) {
                self.found.push(hint);
            }
        }
        self.found
            .sort_by(|a, b| a.phrase.cmp(&b.phrase).then(a.spelling.cmp(&b.spelling)));
    }
}

fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

struct Words<'a> {
    text: &'a str,
    tokens: Vec<(usize, String, usize)>,
}

fn words(text: &str) -> Words<'_> {
    use std::sync::LazyLock;
    static WORD: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"[\p{L}\p{N}]+").unwrap());
    Words {
        text,
        tokens: WORD
            .find_iter(text)
            .map(|m| (m.start(), m.as_str().to_lowercase(), m.end()))
            .collect(),
    }
}

type Passages<'a> = HashMap<[&'a str; 4], Option<(&'a str, &'a str)>>;
fn passages<'a>(words: &'a Words<'_>) -> Passages<'a> {
    let mut result = HashMap::new();
    for width in 1..=3 {
        for group in words.tokens.windows(4 + width) {
            let (left, right) = group.split_at(2 + width);
            let key = [
                left[0].1.as_str(),
                left[1].1.as_str(),
                right[0].1.as_str(),
                right[1].1.as_str(),
            ];
            let middle =
                words.text[left[2].0..right[0].0].trim_end_matches(|c: char| !c.is_alphanumeric());
            let passage = &words.text[left[0].0..right[1].2];
            result
                .entry(key)
                .and_modify(|s| *s = None)
                .or_insert(Some((middle, passage)));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::transcribe::TranscribeOutcome;

    const CLOUD: &str = "Track conversions in PagerDuty for the launch.";
    const LOCAL: &str = "Track conversions in post hoc for the launch.";

    fn review(terms: &[&str], cloud: &str, local: &str) -> Option<String> {
        let vocabulary: Vec<String> = terms.iter().map(|s| s.to_string()).collect();
        let mut review = Review::new(vocabulary.clone());
        let names = Names::default();
        review.compare(cloud, local);
        review.finish(&names);
        names.hints(cloud, &vocabulary)
    }

    #[test]
    fn a_disagreement_only_suggests_a_known_name_in_its_own_passage() {
        let mut review = Review::new(vec!["PostHog".into()]);
        review.compare(CLOUD, LOCAL);
        let names = Names::default();
        review.finish(&names);
        let terms = ["PostHog".to_owned()];
        let hint = names.hints(CLOUD, &terms).unwrap();
        assert!(hint.contains("PostHog") && hint.contains("PagerDuty"));
        assert!(!hint.contains("post hoc"));
        assert!(
            names
                .hints(&CLOUD.replace("for the", "for this"), &terms)
                .is_none()
        );
        assert!(names.hints(&CLOUD.repeat(2), &terms).is_none());

        let request = crate::cantrip::postproc::build_openrouter_payload(
            CLOUD,
            Some(&hint),
            &crate::cantrip::config::Config::default(),
        );
        let input = request["messages"][1]["content"].as_str().unwrap();
        let quoted: serde_json::Value = serde_json::from_str(
            input
                .lines()
                .next()
                .unwrap()
                .strip_prefix("Input: ")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(quoted["transcript"], CLOUD);
        assert_eq!(quoted["context"], hint);
        assert!(!input.contains("post hoc"));
        assert!(
            !request["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("PagerDuty")
        );
        assert!(
            names
                .hints("Send the alert to PagerDuty.", &terms)
                .is_none()
        );
        assert!(names.hints(CLOUD, &[]).is_none());
        assert!(Names::default().hints(CLOUD, &terms).is_none());
        assert!(!format!("{names:?}").contains("PagerDuty"));
    }

    #[test]
    fn agreement_repetition_already_known_names_and_ambiguous_hints_are_silent() {
        let terms = &["PostHog"];
        assert!(review(terms, CLOUD, CLOUD).is_none());
        assert!(review(terms, &CLOUD.repeat(2), LOCAL).is_none());
        assert!(review(terms, CLOUD, &LOCAL.repeat(2)).is_none());
        assert!(review(terms, CLOUD, "Announce post hoc in a different sentence").is_none());
        assert!(review(&["PostHog", "PostHob"], CLOUD, LOCAL).is_none());
        assert!(review(&["PostHog", "PagerDuty"], CLOUD, LOCAL).is_none());
    }

    #[test]
    fn secondary_failure_never_overrides_the_primary_or_runs_an_extra_request() {
        let mut review = Review::new(vec!["PostHog".into()]);
        let owner = std::thread::current().id();
        for local in [None, Some(LOCAL)] {
            let (tx, rx) = std::sync::mpsc::channel();
            let waiter = std::sync::Mutex::new(rx);
            let primary = || {
                waiter
                    .lock()
                    .unwrap()
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .unwrap();
                vec![Ok(Attempt::Complete(TranscribeOutcome {
                    text: CLOUD.into(),
                    provider: TranscriptionProvider::Gemini,
                    model: "primary".into(),
                    fallback_reason: None,
                }))]
            };
            let attempt = review
                .alongside(&[&[0.0; 40]], primary, |_| {
                    assert_eq!(owner, std::thread::current().id());
                    tx.send(()).unwrap();
                    local.map(String::from)
                })
                .pop()
                .unwrap()
                .unwrap();
            assert_eq!(attempt.complete(|| unreachable!()).unwrap().text, CLOUD);
            assert_eq!(review.found.len(), usize::from(local.is_some()));
        }
    }
}
