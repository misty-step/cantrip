//! Deterministic transcript cleanup. Only the speaker supplies spellings and replacements.
//!
//! Preserves literal code fences, inline backticks, quoted strings, URLs, file paths,
//! and dotted/slashed identifiers untouched while repairing spoken mishears, glossary
//! capitalization, stuttered phrases, and explicit topic breaks.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use super::config::ReplacementRule;
use crate::dictation::text_replacements::phrase_boundary;

static LITERALS_RE: OnceLock<Regex> = OnceLock::new();
static QUOTED_RE: OnceLock<Regex> = OnceLock::new();
static IDENTIFIER_RE: OnceLock<Regex> = OnceLock::new();
static FALSE_BREAK_RE: OnceLock<Regex> = OnceLock::new();
static STUTTER_RE: OnceLock<Regex> = OnceLock::new();
static TRANSITION_RE: OnceLock<Regex> = OnceLock::new();
static VERSUS_BREAK_RE: OnceLock<Regex> = OnceLock::new();

const QUOTED: &str =
    r#"```[\s\S]*?```|`[^`\n]+`|"[^"\n]*"|“[^”\n]*”|https?://\S+|(?:~?\/|\.\/)[^\s]+"#;
/// Scripts written without spaces never extend a version or path.
const IDENTIFIER: &str = r"\b(?:-|[\w&&[^\p{Han}\p{Hiragana}\p{Katakana}\p{Hangul}\p{Thai}]])+(?:[./_](?:-|[\w&&[^\p{Han}\p{Hiragana}\p{Katakana}\p{Hangul}\p{Thai}]])+)+\b";

fn identifier_regex() -> &'static Regex {
    IDENTIFIER_RE.get_or_init(|| Regex::new(IDENTIFIER).expect("valid identifier regex"))
}

/// How the person writes each saved term and what they hear it as. One pass,
/// longest first, so a correction is never corrected again.
pub struct Spellings {
    matcher: Option<Regex>,
    /// `None` keeps the text as written: a replacement's own output must not
    /// be rewritten from inside when an edited section is checked again.
    written: HashMap<String, Option<String>>,
    names: crate::dictation::same_name::Names,
}

/// Case and hyphens vary between recognizers: "gpt 6.3" is "GPT-6.3".
pub(super) fn heard(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .replace('-', " ")
        .replace('’', "'")
}

/// The ways a recognizer may spell out the number in a saved name: "gemini for
/// helium" and "gemini four helium" for "gemini 4 helium". "For" and "to" are
/// ordinary words, so they count only between the name's other words.
fn spelled_out(term: &str) -> Vec<String> {
    const DIGITS: [&str; 10] = [
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
    ];
    let words: Vec<_> = term.split(' ').collect();
    let mut out = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let digit = |part: &str| {
            let n: usize = part.parse().ok().filter(|_| part.len() == 1)?;
            DIGITS.get(n).copied()
        };
        let Some(spoken) = word.split('.').map(digit).collect::<Option<Vec<_>>>() else {
            continue;
        };
        let mut heard = vec![spoken.join(" point ")];
        if at > 0 && at + 1 < words.len() {
            heard.extend(match *word {
                "2" => vec!["to".into(), "too".into()],
                "4" => vec!["for".into()],
                _ => Vec::new(),
            });
        }
        for heard in heard {
            let mut words = words.clone();
            words[at] = &heard;
            out.push(words.join(" "));
        }
    }
    if words.len() > 1 { out } else { Vec::new() }
}

impl Spellings {
    pub fn new(vocabulary: &[String], replacements: &[ReplacementRule]) -> Self {
        let mut written = HashMap::new();
        for rule in replacements {
            written.insert(heard(&rule.to), None);
        }
        for term in vocabulary {
            written.insert(heard(term), Some(term.trim().to_owned()));
        }
        // The file's first rule for a phrase wins, as it is written there.
        for rule in replacements.iter().rev() {
            let to = written.get(&heard(&rule.to)).cloned().flatten();
            written.insert(heard(&rule.from), Some(to.unwrap_or(rule.to.clone())));
        }
        for term in vocabulary {
            for phrase in spelled_out(&heard(term)) {
                written
                    .entry(phrase)
                    .or_insert_with(|| Some(term.trim().to_owned()));
            }
        }
        written.remove("");
        let mut phrases: Vec<_> = written.keys().collect();
        phrases.sort_by_key(|phrase| std::cmp::Reverse(phrase.len()));
        let any = phrases
            .iter()
            .map(|phrase| {
                regex::escape(phrase)
                    .replace(' ', "[ -]")
                    .replace('\'', "['’]")
            })
            .collect::<Vec<_>>()
            .join("|");
        let matcher = (!any.is_empty())
            .then(|| {
                regex::RegexBuilder::new(&any)
                    .case_insensitive(true)
                    .size_limit(64 << 20)
                    .build()
                    .ok()
            })
            .flatten();
        Self {
            matcher,
            written,
            names: crate::dictation::same_name::Names::new(vocabulary),
        }
    }

    /// [`Self::apply`] for an edit of `said`, where a saved name may not take
    /// the place of ordinary words.
    pub fn apply_edited(&self, said: &str, edited: &str) -> String {
        self.names.keep_ordinary(said, self.apply(edited))
    }

    /// Correct whole words outside code, quotes, links and paths. A version
    /// or dotted name changes only as a whole: "next" never edits "next.js".
    pub fn apply(&self, text: &str) -> String {
        let Some(matcher) = &self.matcher else {
            return text.to_owned();
        };
        let quoted = QUOTED_RE.get_or_init(|| Regex::new(QUOTED).expect("valid quoted regex"));
        outside(quoted, text, |span| {
            let span = &*self.names.apply(span);
            let names: Vec<_> = identifier_regex().find_iter(span).collect();
            let mut out = String::with_capacity(span.len());
            let (mut cursor, mut from) = (0, 0);
            while let Some(m) = matcher.find_at(span, from) {
                let written = self.written.get(&heard(m.as_str())).cloned().flatten();
                // "my-red-kite-repo" is one name, not "Red Kite" inside it.
                let part = m.as_str().contains('-')
                    && (span[..m.start()].ends_with('-') || span[m.end()..].starts_with('-'))
                    && written
                        .as_ref()
                        .is_some_and(|w| w.to_lowercase() != m.as_str().to_lowercase());
                let whole = !part
                    && phrase_boundary(span, m.start(), m.end())
                    && !names.iter().any(|name| {
                        name.start() < m.end()
                            && m.start() < name.end()
                            && (name.start() < m.start() || m.end() < name.end())
                    });
                // Only the capital differs, and the word is an everyday one.
                let ordinary = written
                    .as_ref()
                    .is_some_and(|w| w.to_lowercase() == m.as_str().to_lowercase())
                    && crate::dictation::same_name::ordinary(span, m.range());
                if !whole || ordinary {
                    from = span.ceil_char_boundary(m.start() + 1);
                    continue;
                }
                out.push_str(&span[cursor..m.start()]);
                out.push_str(written.as_deref().unwrap_or(m.as_str()));
                cursor = m.end();
                from = m.end();
            }
            out.push_str(&span[cursor..]);
            out
        })
    }
}

/// Applies deterministic Stage-1 cleanup over non-literal spans.
pub fn clean(text: &str, spellings: &Spellings) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }
    let literals = LITERALS_RE.get_or_init(|| {
        Regex::new(&format!("{QUOTED}|{IDENTIFIER}")).expect("valid literals regex")
    });
    outside(literals, &spellings.apply(text), clean_prose_span)
}

fn outside(literals: &Regex, text: &str, edit: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for m in literals.find_iter(text) {
        if m.start() > cursor {
            out.push_str(&edit(&text[cursor..m.start()]));
        }
        out.push_str(m.as_str());
        cursor = m.end();
    }
    if cursor < text.len() {
        out.push_str(&edit(&text[cursor..]));
    }
    out
}

fn clean_prose_span(span: &str) -> String {
    let mut s = span.to_owned();

    // Repair common false period before adverbial continuation:
    // "seems to be. Really" -> "seems to be really"
    let false_break = FALSE_BREAK_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(seems? to be|appears? to be)\. (Really|Perhaps|Quite|Somewhat)\b")
            .expect("valid false break regex")
    });
    s = false_break
        .replace_all(&s, |caps: &regex::Captures<'_>| {
            format!("{} {}", &caps[1], caps[2].to_lowercase())
        })
        .into_owned();

    let transition_re = TRANSITION_RE.get_or_init(|| {
        Regex::new(r"([.!?]) +((?:Now going (?:into|through)|Moving on to|Separately,)\b)")
            .expect("valid transition regex")
    });
    s = transition_re.replace_all(&s, "$1\n\n$2").into_owned();

    let versus_re = VERSUS_BREAK_RE.get_or_init(|| {
        Regex::new(r"([.!?]) +([A-Z][a-z]+ [A-Z][a-z]+ versus [A-Z][a-z]+ [A-Z][a-z]+[.!?])")
            .expect("valid versus regex")
    });
    s = versus_re.replace_all(&s, "$1\n\n$2").into_owned();

    // Collapse stuttered filler phrases ("I mean, I mean" -> "I mean").
    let stutter_re = STUTTER_RE.get_or_init(|| {
        Regex::new(r"(?i)\b(I mean|I want to|I think|it should)(?:,\s+(?:I mean|I want to|I think|it should))+\b")
            .expect("valid stutter regex")
    });
    stutter_re
        .replace_all(&s, |caps: &regex::Captures<'_>| {
            let full = &caps[0];
            let first = &caps[1];
            // Only collapse exact repeated phrases.
            let parts: Vec<&str> = full.split(',').map(str::trim).collect();
            if parts.iter().all(|p| p.eq_ignore_ascii_case(first)) {
                first.to_owned()
            } else {
                full.to_owned()
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_words_are_never_forced_into_product_names() {
        let input = "You can trip if you play right here. I left the spell book open.";
        assert_eq!(clean(input, &Spellings::new(&[], &[])), input);
    }

    #[test]
    fn configured_spellings_apply_only_to_prose() {
        let replacements = [ReplacementRule {
            from: "sun vale".into(),
            to: "SunVale".into(),
        }];
        let input = "Check sun vale and `sun vale` at ./red_kite after red kite runs.";
        let got = clean(input, &Spellings::new(&["Red Kite".into()], &replacements));
        assert_eq!(
            got,
            "Check SunVale and `sun vale` at ./red_kite after Red Kite runs."
        );
    }

    #[test]
    fn preserves_quoted_text_and_collapses_stutters() {
        let input = r#"The recognizer wrote "red kite" and I mean, I mean we need red kite fixed."#;
        let got = clean(input, &Spellings::new(&["Red Kite".into()], &[]));
        assert_eq!(
            got,
            r#"The recognizer wrote "red kite" and I mean we need Red Kite fixed."#
        );
    }

    #[test]
    fn a_number_heard_as_a_word_is_still_the_saved_name() {
        let terms = ["Gemini 4 Helium", "Gemini 4", "Opus 5.6"].map(String::from);
        let spellings = Spellings::new(&terms, &[]);
        for (heard, written) in [
            ("try Gemini for helium first", "try Gemini 4 Helium first"),
            ("try gemini four helium first", "try Gemini 4 Helium first"),
            ("ask opus five point six", "ask Opus 5.6"),
            ("we use Gemini for search", "we use Gemini for search"),
            ("Gemini for Helium's plan", "Gemini 4 Helium's plan"),
        ] {
            assert_eq!(spellings.apply(heard), written);
        }
    }

    #[test]
    fn everyday_words_take_a_saved_capital_only_where_a_name_stands() {
        let terms = [
            "Frantic",
            "Parlor",
            "Proviso",
            "Maelstrom",
            "Overmind",
            "Red Kite",
        ];
        let spellings = Spellings::new(&terms.map(String::from), &[]);
        for ordinary in [
            "The frantic crowd ran past the ice cream parlor.",
            "Frank and Nick are frantic about the test.",
            "She made frantic calls with frantic energy.",
            "He agreed with one proviso.",
            "They were caught in the maelstrom.",
        ] {
            assert_eq!(spellings.apply(ordinary), ordinary);
        }
        for (heard, written) in [
            (
                "Please open parlor and check the build.",
                "Please open Parlor and check the build.",
            ),
            (
                "Use proviso with Sonnet 5.6.",
                "Use Proviso with Sonnet 5.6.",
            ),
            ("Ask frantic, then ship it.", "Ask Frantic, then ship it."),
            (
                "I told Sam that overmind is ready.",
                "I told Sam that Overmind is ready.",
            ),
            ("we need red kite fixed", "we need Red Kite fixed"),
        ] {
            assert_eq!(spellings.apply(heard), written);
        }
    }

    #[test]
    fn versions_and_hyphens_belong_to_the_term_that_names_them() {
        let terms = [
            "Sonnet 5.6",
            "GPT-6.3 Astra",
            "Gemini 4 Helium",
            "Next.js",
            "Red Kite",
        ]
        .map(String::from);
        let rule = |from: &str, to: &str| ReplacementRule {
            from: from.into(),
            to: to.into(),
        };
        let rules = [
            rule("sonnet five point six", "Sonnet 5.6"),
            rule("next", "Next.js"),
            rule("btw", "by the way, btw"),
            rule("cost", "$1"),
            rule("a.b", "wrong"),
        ];
        let spellings = Spellings::new(&terms, &rules);
        for (heard, written) in [
            (
                "ask sonnet 5.6 or gpt 6.3 astra",
                "ask Sonnet 5.6 or GPT-6.3 Astra",
            ),
            (
                "GPT-6.3-ASTRA, then gemini 4 helium.",
                "GPT-6.3 Astra, then Gemini 4 Helium.",
            ),
            ("sonnet five point six's plan", "Sonnet 5.6's plan"),
            // A longer version is a different one.
            (
                "sonnet 5.6.1 and sonnet 5.65",
                "sonnet 5.6.1 and sonnet 5.65",
            ),
            (
                "next, next.js and next.config.ts",
                "Next.js, Next.js and next.config.ts",
            ),
            ("btw it cost", "by the way, btw it $1"),
            (
                "my-red-kite-repo has a red kite",
                "my-red-kite-repo has a Red Kite",
            ),
            ("用sonnet 5.6写", "用Sonnet 5.6写"),
        ] {
            let once = spellings.apply(heard);
            assert_eq!(once, written);
            assert_eq!(spellings.apply(&once), written, "applied again");
        }
    }
}
