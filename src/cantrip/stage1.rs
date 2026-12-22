//! Deterministic transcript cleanup. Only the speaker supplies spellings and replacements.
//!
//! Preserves literal code fences, inline backticks, quoted strings, URLs, file paths,
//! and dotted/slashed identifiers untouched while repairing spoken mishears, glossary
//! capitalization, stuttered phrases, and explicit topic breaks.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use super::config::ReplacementRule;

static LITERALS_RE: OnceLock<Regex> = OnceLock::new();
static FALSE_BREAK_RE: OnceLock<Regex> = OnceLock::new();
static STUTTER_RE: OnceLock<Regex> = OnceLock::new();
static TRANSITION_RE: OnceLock<Regex> = OnceLock::new();
static VERSUS_BREAK_RE: OnceLock<Regex> = OnceLock::new();

fn literals_regex() -> &'static Regex {
    LITERALS_RE.get_or_init(|| {
        Regex::new(
            r#"(```[\s\S]*?```|`[^`\n]+`|"[^"\n]*"|“[^”\n]*”|https?://\S+|(?:~?\/|\.\/)[^\s]+|\b[\w-]+(?:[./_][\w-]+)+\b)"#,
        )
        .expect("valid literals regex")
    })
}

/// Applies deterministic Stage-1 cleanup over non-literal spans.
pub fn clean(text: &str, vocabulary: &[String], replacements: &[ReplacementRule]) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }

    // Precompute literal-safe vocabulary & replacement matchers once per call.
    let vocab_map = spellings(vocabulary);
    let vocab_re = build_vocab_regex(vocabulary);
    let custom_re: Vec<(Regex, &str)> = replacements
        .iter()
        .filter(|r| !r.from.trim().is_empty())
        .filter_map(|r| {
            let pat = format!(r"(?i)\b{}\b", regex::escape(r.from.trim()));
            Regex::new(&pat).ok().map(|re| (re, r.to.as_str()))
        })
        .collect();

    outside_literals(text, |span| {
        clean_prose_span(span, vocab_re.as_ref(), &vocab_map, &custom_re)
    })
}

/// Writes each vocabulary term with its own capitals and changes nothing else.
pub fn spell(text: &str, vocabulary: &[String]) -> String {
    let Some(re) = build_vocab_regex(vocabulary) else {
        return text.to_owned();
    };
    let map = spellings(vocabulary);
    outside_literals(text, |span| respell(span, &re, &map))
}

fn outside_literals(text: &str, edit: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for m in literals_regex().find_iter(text) {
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

fn spellings(vocabulary: &[String]) -> HashMap<String, &str> {
    vocabulary
        .iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| (t.to_lowercase(), t.as_str()))
        .collect()
}

fn respell(span: &str, re: &Regex, map: &HashMap<String, &str>) -> String {
    re.replace_all(span, |caps: &regex::Captures<'_>| {
        let matched = &caps[0];
        map.get(&matched.to_lowercase())
            .copied()
            .unwrap_or(matched)
            .to_owned()
    })
    .into_owned()
}

fn build_vocab_regex(vocabulary: &[String]) -> Option<Regex> {
    let mut terms: Vec<String> = vocabulary
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(regex::escape)
        .collect();
    if terms.is_empty() {
        return None;
    }
    // Longest first so multi-word terms like "Red Kite" match before single tokens.
    terms.sort_by_key(|t| std::cmp::Reverse(t.len()));
    Regex::new(&format!(r"(?i)\b(?:{})\b", terms.join("|"))).ok()
}

fn clean_prose_span(
    span: &str,
    vocab_re: Option<&Regex>,
    vocab_map: &HashMap<String, &str>,
    custom_re: &[(Regex, &str)],
) -> String {
    let mut s = span.to_owned();
    for (re, repl) in custom_re {
        s = re.replace_all(&s, *repl).into_owned();
    }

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

    if let Some(re) = vocab_re {
        s = respell(&s, re, vocab_map);
    }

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
        assert_eq!(clean(input, &[], &[]), input);
    }

    #[test]
    fn configured_spellings_apply_only_to_prose() {
        let replacements = [ReplacementRule {
            from: "sun vale".into(),
            to: "SunVale".into(),
        }];
        let input = "Check sun vale and `sun vale` at ./red_kite after red kite runs.";
        let got = clean(input, &["Red Kite".into()], &replacements);
        assert_eq!(
            got,
            "Check SunVale and `sun vale` at ./red_kite after Red Kite runs."
        );
    }

    #[test]
    fn preserves_quoted_text_and_collapses_stutters() {
        let input = r#"The recognizer wrote "red kite" and I mean, I mean we need red kite fixed."#;
        let got = clean(input, &["Red Kite".into()], &[]);
        assert_eq!(
            got,
            r#"The recognizer wrote "red kite" and I mean we need Red Kite fixed."#
        );
    }
}
