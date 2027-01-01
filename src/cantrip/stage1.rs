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
        // A saved output wins over an ambiguous mishearing, just as on
        // iPhone. The desktop can see the same words before and after a
        // rewrite, so even a second pass must leave the spelling alone.
        for rule in replacements {
            let to = written.get(&heard(&rule.to)).cloned().flatten();
            written
                .entry(heard(&rule.from))
                .or_insert_with(|| Some(to.unwrap_or_else(|| rule.to.clone())));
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
        Self { matcher, written }
    }

    /// Correct whole words outside code, quotes, links and paths. A version
    /// or dotted name changes only as a whole: "next" never edits "next.js".
    pub fn apply(&self, text: &str) -> String {
        let Some(matcher) = &self.matcher else {
            return text.to_owned();
        };
        let quoted = QUOTED_RE.get_or_init(|| Regex::new(QUOTED).expect("valid quoted regex"));
        outside(quoted, text, |span| {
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
                if !whole {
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

    /// Recognition and editors can both run sentences together. Split those
    /// before matching spellings, or "sunveil.We" looks like one identifier.
    pub(super) fn for_edit(&self, text: &str) -> String {
        if !text
            .as_bytes()
            .windows(2)
            .any(|pair| matches!(pair[0], b'.' | b'!' | b'?') && pair[1].is_ascii_uppercase())
        {
            return self.apply(text);
        }
        let quoted = QUOTED_RE.get_or_init(|| Regex::new(QUOTED).expect("valid quoted regex"));
        let spaced = outside(quoted, text, |span| self.space_sentences(span));
        self.apply(&spaced)
    }

    fn space_sentences(&self, span: &str) -> String {
        // A saved phrase may span several words on either side of a join.
        let terms: Vec<_> = self
            .matcher
            .iter()
            .flat_map(|re| re.find_iter(span))
            .filter(|m| phrase_boundary(span, m.start(), m.end()))
            .collect();
        let mut out = String::with_capacity(span.len());
        let mut cursor = 0;
        for (at, mark) in span.match_indices(['.', '!', '?']) {
            let next = at + 1;
            let tail = &span[next..];
            if !tail.starts_with(|c: char| c.is_ascii_uppercase()) {
                continue;
            }
            let head = &span[cursor..at];
            let prefix = head.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            let left = &head[prefix.len()..];
            let end = tail
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(tail.len());
            let (right, rest) = tail.split_at(end);
            // Skip initials, paths, addresses, method calls and longer dotted names.
            if left.len() < 2
                || prefix.ends_with(|c: char| !c.is_whitespace() && c != '(')
                || rest.starts_with(|c: char| !c.is_whitespace() && !".,:;!?')’".contains(c))
                || rest
                    .strip_prefix('.')
                    .is_some_and(|s| s.starts_with(char::is_alphanumeric))
                || self
                    .written
                    .contains_key(&heard(&span[at - left.len()..next + end]))
            {
                continue;
            }
            if mark == "." && !sentence_opener(left, right, &terms, at) {
                continue;
            }
            out.push_str(&span[cursor..next]);
            out.push(' ');
            cursor = next;
        }
        out.push_str(&span[cursor..]);
        out
    }
}

// Keep ambiguous member names like time.Now or errors.Is intact. After
// a pronoun we have stronger evidence of a sentence boundary.
fn sentence_opener(left: &str, right: &str, terms: &[regex::Match<'_>], at: usize) -> bool {
    const OPENERS: &str = "I We You They He She It This That These Those There Here The A An \
        And But So If When Then Also Just Finally Actually However Maybe \
        Are Was Does Did Have Can Could Will Would Should Let Please How What Why \
        Who Where Which My Our Your Its Well Okay OK Yes No Yeah Oh Um Uh Hey \
        Hi Thanks Hello Another Great Once After Before";
    if OPENERS.split_ascii_whitespace().any(|w| w == right)
        || terms
            .binary_search_by_key(&(at + 1), |term| term.start())
            .is_ok()
    {
        return true;
    }
    // Only use the broader keyboard corpus with evidence on the left too.
    // Preserve mixed-case members, which are unlikely to begin prose.
    if !(matches!(left, "it" | "that" | "this" | "them" | "us" | "me" | "you")
        || terms.binary_search_by_key(&at, |term| term.end()).is_ok())
        || right[1..].contains(char::is_uppercase)
    {
        return false;
    }
    static WORDS: OnceLock<std::collections::HashSet<&str>> = OnceLock::new();
    matches!(right, "Is" | "Do" | "In" | "On" | "Go")
        || WORDS
            .get_or_init(|| {
                include_str!("../../resources/english-openers.txt")
                    .lines()
                    .filter(|line| !line.starts_with('#'))
                    .flat_map(str::split_ascii_whitespace)
                    .collect()
            })
            .contains(right.to_ascii_lowercase().as_str())
}

/// Applies deterministic Stage-1 cleanup over non-literal spans.
pub fn clean(text: &str, spellings: &Spellings) -> String {
    if text.trim().is_empty() {
        return text.to_owned();
    }
    let literals = LITERALS_RE.get_or_init(|| {
        Regex::new(&format!("{QUOTED}|{IDENTIFIER}")).expect("valid literals regex")
    });
    outside(literals, &spellings.for_edit(text), clean_prose_span)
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
    fn joined_sentences_do_not_hide_saved_spellings() {
        let spellings = Spellings::new(
            &["SunVale".into(), "Studio.We".into()],
            &[
                ReplacementRule {
                    from: "sunveil".into(),
                    to: "SunVale".into(),
                },
                ReplacementRule {
                    from: "sky song".into(),
                    to: "SkySong".into(),
                },
            ],
        );
        for (input, expected) in [
            (
                "Try sunveil.We can ship it.Then stop.",
                "Try SunVale. We can ship it. Then stop.",
            ),
            (
                "Done?I’m ready!Yeah, let’s go.",
                "Done? I’m ready! Yeah, let’s go.",
            ),
            ("Ready?Yes!Then work.", "Ready? Yes! Then work."),
            ("Try it.Now send it.", "Try it. Now send it."),
            ("Use sky song.Now send it.", "Use SkySong. Now send it."),
            ("Try sky song.Send it.", "Try SkySong. Send it."),
            ("Use sunveil.Try again.", "Use SunVale. Try again."),
            ("See SunVale.SendData here.", "See SunVale.SendData here."),
            ("It works.Sky song is ready.", "It works. SkySong is ready."),
            (
                "Try sunveil.SunVale is ready.",
                "Try SunVale. SunVale is ready.",
            ),
            ("It works.Sunveil is ready.", "It works. SunVale is ready."),
            ("I said it.Um, let’s see.", "I said it. Um, let’s see."),
        ] {
            assert_eq!(clean(input, &spellings), expected);
            assert_eq!(clean(expected, &spellings), expected);
        }
        let technical = r#"See time.Now and errors.Is, A.I., Studio.We, example.com, Foo.Bar, U.S.A., v2.1, a.b, ./notes.We, user@site.It and https://site.It/word.Then. Use `test.We` or "test.So" and keep obj.Do() intact."#;
        assert_eq!(clean(technical, &spellings), technical);
    }

    #[test]
    fn sentence_spacing_does_not_require_a_vocabulary() {
        let input = "Ready.This works.\n\nNext?Yes, I think so.";
        let spellings = Spellings::new(&[], &[]);
        assert_eq!(spellings.apply(input), input);
        assert_eq!(
            clean(input, &spellings),
            "Ready. This works.\n\nNext? Yes, I think so."
        );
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
            rule("first", "second"),
            rule("second", "third"),
        ];
        let spellings = Spellings::new(&terms, &rules);
        for (heard, written) in [
            ("first", "second"),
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
