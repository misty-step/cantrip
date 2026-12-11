//! Deterministic Stage-1 transcript cleanup (<1 ms), ported from ~/.config/hex/agent-format.js.
//!
//! Preserves literal code fences, inline backticks, quoted strings, URLs, file paths,
//! and dotted/slashed identifiers untouched while repairing spoken mishears, glossary
//! capitalization, stuttered phrases, and explicit topic breaks.

use std::collections::HashMap;
use std::sync::OnceLock;

use regex::Regex;

use super::config::ReplacementRule;

static LITERALS_RE: OnceLock<Regex> = OnceLock::new();
static PROSE_RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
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

fn prose_rules() -> &'static Vec<(Regex, &'static str)> {
    PROSE_RULES.get_or_init(|| {
        vec![
            (
                Regex::new(r"(?i)\b(?:grokbot|rockbot|grok bot)\b").unwrap(),
                "Grok Bot",
            ),
            (
                Regex::new(r"(?i)\bgemini ford and need\b").unwrap(),
                "Gemini 4 Neon",
            ),
            (Regex::new(r"(?i)\bsuper cortex\b").unwrap(), "Supercortex"),
            (Regex::new(r"(?i)\bmisty stack\b").unwrap(), "Mistystack"),
            (
                Regex::new(r"(?i)\b(?:merari|murari|mirarry|mirarri)\b").unwrap(),
                "Mirari",
            ),
            (
                Regex::new(r"(?i)\b(?:qtrip|kantrap|gantrip|can trip)\b").unwrap(),
                "Cantrip",
            ),
            (
                Regex::new(r"(?i)\b(?:persophone|persephoney)\b").unwrap(),
                "Persephone",
            ),
            (Regex::new(r"(?i)\bover mind\b").unwrap(), "Overmind"),
            (Regex::new(r"(?i)\bspell book\b").unwrap(), "Spellbook"),
            (Regex::new(r"(?i)\btwin cast\b").unwrap(), "Twincast"),
            (Regex::new(r"(?i)\bquick js\b").unwrap(), "QuickJS"),
            (Regex::new(r"(?i)\bwork tree\b").unwrap(), "Worktree"),
            (Regex::new(r"(?i)\bplay right\b").unwrap(), "Playwright"),
            (Regex::new(r"(?i)\bread wise\b").unwrap(), "Readwise"),
            (Regex::new(r"(?i)\beleven labs\b").unwrap(), "ElevenLabs"),
            (
                Regex::new(r"(?i)\b(?:i be lick|eye belick)\b").unwrap(),
                "ibelick",
            ),
            (Regex::new(r"\bEXA\b").unwrap(), "Exa"),
            (Regex::new(r"(?i)\bclod code\b").unwrap(), "Claude Code"),
            (Regex::new(r"(?i)\banti gravity\b").unwrap(), "Antigravity"),
            (Regex::new(r"(?i)\bpipe wire\b").unwrap(), "PipeWire"),
        ]
    })
}

/// Applies deterministic Stage-1 cleanup over non-literal spans.
pub fn clean(text: &str, vocabulary: &[String], extra_replacements: &[ReplacementRule]) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }

    let lit = literals_regex();
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;

    // Precompute literal-safe vocabulary & replacement matchers once per call.
    let vocab_map: HashMap<String, &str> = vocabulary
        .iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| (t.to_lowercase(), t.as_str()))
        .collect();
    let vocab_re = build_vocab_regex(vocabulary);
    let custom_re: Vec<(Regex, &str)> = extra_replacements
        .iter()
        .filter(|r| !r.from.trim().is_empty())
        .filter_map(|r| {
            let pat = format!(r"(?i)\b{}\b", regex::escape(r.from.trim()));
            Regex::new(&pat).ok().map(|re| (re, r.to.as_str()))
        })
        .collect();

    for m in lit.find_iter(text) {
        if m.start() > cursor {
            out.push_str(&clean_prose_span(
                &text[cursor..m.start()],
                vocab_re.as_ref(),
                &vocab_map,
                &custom_re,
            ));
        }
        out.push_str(m.as_str());
        cursor = m.end();
    }
    if cursor < text.len() {
        out.push_str(&clean_prose_span(
            &text[cursor..],
            vocab_re.as_ref(),
            &vocab_map,
            &custom_re,
        ));
    }
    out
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
    // Longest first so multi-word terms like "Misty Step" match before single tokens.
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
    for (re, repl) in prose_rules() {
        s = re.replace_all(&s, *repl).into_owned();
    }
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
        s = re
            .replace_all(&s, |caps: &regex::Captures<'_>| {
                let matched = &caps[0];
                vocab_map
                    .get(&matched.to_lowercase())
                    .copied()
                    .unwrap_or(matched)
                    .to_owned()
            })
            .into_owned();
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
    fn repairs_mishears_and_preserves_literals() {
        let vocab = vec![
            "Mirari".to_owned(),
            "Cantrip".to_owned(),
            "Supercortex".to_owned(),
        ];
        let input =
            "Check merari and `merari_cache` at ~/.config/cantrip/config.toml after qtRIP runs.";
        let got = clean(input, &vocab, &[]);
        assert_eq!(
            got,
            "Check Mirari and `merari_cache` at ~/.config/cantrip/config.toml after Cantrip runs."
        );
    }

    #[test]
    fn preserves_quoted_text_and_collapses_stutters() {
        let input = "The recognizer wrote \"qtrip\" and I mean, I mean we need super cortex fixed.";
        let got = clean(input, &["Supercortex".to_owned()], &[]);
        assert_eq!(
            got,
            "The recognizer wrote \"qtrip\" and I mean we need Supercortex fixed."
        );
    }
}
