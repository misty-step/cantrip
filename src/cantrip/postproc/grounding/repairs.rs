//! Align spelling changes before applying the ordinary overlap and identity
//! checks. Only the comparison copy changes, never the text to be delivered.
use super::Token;
use crate::dictation::short_terms::{edit_distance, phonetic_skeleton};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

struct Span {
    words: Range<usize>,
    bytes: Range<usize>,
    letters: String,
    title: bool,
}

// Compare a word with a word or a joined phrase. Never borrow an unchanged
// word to dilute a substitution ("Alice Smith" -> "Bob Smith"), cross a
// clause boundary, or let digits participate in a fuzzy match.
fn spans(all: &[Token<'_>], other: &[Token<'_>]) -> Vec<Span> {
    let unchanged: HashSet<_> = other.iter().map(|t| t.value.as_str()).collect();
    let mut spans = Vec::new();
    for (i, first) in all.iter().enumerate() {
        let mut letters = String::new();
        let mut title = false;
        for (n, t) in all[i..].iter().take(3).enumerate() {
            if (n > 0 && !t.joined)
                || t.number
                || unchanged.contains(t.value.as_str())
                || !t.value.chars().all(char::is_alphabetic)
                || letters.len() + t.value.len() > 48
            {
                break;
            }
            letters.push_str(&t.value);
            title |= t.title();
            spans.push(Span {
                words: i..i + n + 1,
                bytes: first.end - first.text.len()..t.end,
                letters: letters.clone(),
                title,
            });
        }
    }
    spans
}

fn sound(letters: &str) -> String {
    // Silent l before k; final dental and labial fricatives are easy to
    // confuse. Fold them before the recognizer's consonant comparison.
    let stem = letters.replace("alk", "ak");
    if let Some(prefix) = stem.strip_suffix("th") {
        phonetic_skeleton(&format!("{prefix}f"))
    } else {
        phonetic_skeleton(&stem)
    }
}

fn onset(span: &Span) -> u8 {
    match span.letters.as_bytes()[0] {
        b'a' | b'e' | b'i' | b'o' | b'u' => b'*',
        other => other,
    }
}

fn plausible(a: &str, b: &str, saved: bool, anchored: bool) -> bool {
    if a == b {
        return true;
    }
    // A vowel-poor acronym or a very short name is not a typo budget.
    if !a.is_ascii() || !b.is_ascii() || a.len().min(b.len()) < 3 {
        return false;
    }
    let len = a.len().max(b.len());
    if a.len().abs_diff(b.len()) > len / 3 {
        return false;
    }
    let (left, right) = (sound(a), sound(b));
    let same_sound = left.len() >= 2 && left == right;
    if len <= 4 {
        return same_sound && (a.starts_with(&b[..2]) || (anchored && left.starts_with('*')));
    }
    let distance = edit_distance(a, b);
    // Keep the onset and most of the spelling, or require the full sound
    // skeleton. Saved spellings can resolve one more ambiguous letter, not
    // introduce arbitrary names from the glossary.
    (same_sound && distance * 2 <= len)
        || (a.starts_with(&b[..2])
            && distance <= len / 3 + usize::from(saved)
            && edit_distance(&left, &right) <= 1)
}

pub(super) fn align<'a>(
    source: &'a str,
    said: &[Token<'_>],
    candidate: &str,
    edited: &[Token<'_>],
    terms: &[String],
) -> Cow<'a, str> {
    let mut targets = HashMap::<_, Vec<Span>>::new();
    for span in spans(edited, said) {
        targets.entry(onset(&span)).or_default().push(span);
    }
    if targets.is_empty() {
        return Cow::Borrowed(source);
    }
    let saved: HashSet<_> = terms.iter().map(|t| t.replace(' ', "")).collect();
    let mut used = vec![false; edited.len()];
    let mut out = String::new();
    let mut last = 0;
    for from in spans(said, edited) {
        if from.bytes.start < last {
            continue;
        }
        let Some(options) = targets.get(&onset(&from)) else {
            continue;
        };
        let Some(to) = options.iter().find(|to| {
            if used[to.words.clone()].contains(&true)
                || (from.words.len() > 1 && to.words.len() > 1)
            {
                return false;
            }
            let saved = saved.contains(&to.letters);
            let anchored = said[..from.words.start]
                .last()
                .zip(edited[..to.words.start].last())
                .is_some_and(|(a, b)| {
                    // A shared compound head can disambiguate a short
                    // vowel-initial tail. A shared preposition cannot.
                    a.value == b.value
                        && b.title()
                        && !super::is_short_english_stopword(&b.value)
                        && said[from.words.start].joined
                        && edited[to.words.start].joined
                });
            (from.title || to.title || saved || from.letters == to.letters)
                && plausible(&from.letters, &to.letters, saved, anchored)
        }) else {
            continue;
        };
        used[to.words.clone()].fill(true);
        out.push_str(&source[last..from.bytes.start]);
        out.push_str(&candidate[to.bytes.clone()]);
        last = from.bytes.end;
    }
    if last == 0 {
        return Cow::Borrowed(source);
    }
    out.push_str(&source[last..]);
    Cow::Owned(out)
}
