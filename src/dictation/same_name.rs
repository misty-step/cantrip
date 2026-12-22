//! Writes a saved name the way it was saved when it was heard right and only
//! spelled another way: "Crondle" or "Crondel" for "Chrondle", "Mana Burn" for
//! "Manaburn". Always on, wherever saved words are spelled.
//!
//! It never guesses. An everyday word stays as heard ("Carry the box" with
//! "Cary" saved, "in May" with "Mae"), so do two everyday words in small
//! letters ("a line jam" with "LineJam"), a full name ("John Smith" with "Jon")
//! and anything that isn't English. Names that only sound close belong to Labs
//! › Sound-alike vocabulary ([`super::sound_alike`]).

use std::collections::HashSet;
use std::sync::OnceLock;

use super::sound_alike::{Word, folded, is_vowel, letters, starts_sentence, surface, words};

/// Consonants, in order, that no two names share by chance: these many, or one
/// fewer in a name of three vowels.
const DISTINCT: usize = 5;
/// Shortest name, in letters, that may be heard as separate words.
const MIN_JOINED: usize = 6;
const MAX_JOINED_WORDS: usize = 3;

/// Said as an ordinary word.
fn everyday(word: &str) -> bool {
    listed(&word.to_lowercase())
}

/// SCOWL's American English. Small letters are ordinary words, with the months,
/// days and the best-known countries and languages; capitals are other names.
/// "john" is left out: spoken, it is a name.
pub(crate) fn listed(word: &str) -> bool {
    static WORDS: OnceLock<HashSet<&str>> = OnceLock::new();
    WORDS
        .get_or_init(|| {
            include_str!("../../resources/everyday-words.txt")
                .lines()
                .collect()
        })
        .contains(word)
}

pub(crate) struct Names {
    names: Vec<Name>,
    saved: HashSet<String>,
}

struct Name {
    written: String,
    letters: String,
    spelling: String,
    /// The same with its unstressed vowels evened out, for a name long enough
    /// to be known by its consonants.
    worn: Option<String>,
}

impl Names {
    pub(crate) fn new(vocabulary: &[String]) -> Self {
        let names = vocabulary
            .iter()
            .map(|term| term.trim())
            .filter(|term| {
                term.chars().count() >= 3 && term.chars().all(char::is_alphabetic) && title(term)
            })
            .map(|term| {
                let spelling = spelling(term);
                Name {
                    written: term.to_owned(),
                    letters: letters(term),
                    worn: worn(&spelling),
                    spelling,
                }
            })
            .collect();
        let saved = vocabulary.iter().map(|term| surface(term)).collect();
        Self { names, saved }
    }

    pub(crate) fn apply(&self, text: &str) -> String {
        if self.names.is_empty() {
            return text.to_owned();
        }
        let words = words(text);
        let mut out = String::with_capacity(text.len());
        let (mut copied, mut at) = (0, 0);
        while at < words.len() {
            let found = self
                .joined(&words[at..], text)
                .or_else(|| self.name(&words, at, text).map(|name| (name, 1)))
                .filter(|(_, count)| english(&words, at..at + count));
            let Some((name, count)) = found else {
                at += 1;
                continue;
            };
            let last = &words[at + count - 1];
            out.push_str(&text[copied..words[at].start]);
            out.push_str(&name.written);
            out.push_str(last.possessive);
            copied = last.end;
            at += count;
        }
        out.push_str(&text[copied..]);
        out
    }

    /// `edited` with the everyday words that were `said` where an editor, shown
    /// the saved names, wrote one instead: "a line jam" is not "a LineJam". A
    /// product rarely follows "a" or "the"; without one the editor may be right.
    pub(crate) fn keep_ordinary(&self, said: &str, edited: String) -> String {
        " a an the this these those my your his her its our their some any no ";
        let words = words(said);
        let mut edited = edited;
        for (at, count) in (1..words.len()).flat_map(|at| [(at, 2), (at, 3)]) {
            let Some(group) = words.get(at..at + count) else {
                continue;
            };
            if !after_article(&words[..at])
                || !group
                    .iter()
                    .all(|w| starts_lowercase(w.stem) && everyday(w.stem))
            {
                continue;
            }
            let heard: String = group.iter().map(|word| letters(word.stem)).collect();
            for name in self.names.iter().filter(|name| name.letters == heard) {
                if !said.contains(&name.written) {
                    let ordinary = &said[group[0].start..group[count - 1].end];
                    edited = edited.replace(&name.written, ordinary);
                }
            }
        }
        // Small letters that `said` still holds were judged ordinary already.
        for name in self.names.iter().filter(|name| everyday(&name.written)) {
            let small = name.written.to_lowercase();
            let holds = |word: &str| words.iter().any(|w| w.stem == word);
            if holds(&small) && !holds(&name.written) {
                edited = replace_inside(&edited, &name.written, &small);
            }
        }
        edited
    }

    /// "Mana Burn": each word written as a name, and together exactly the
    /// saved letters.
    fn joined(&self, words: &[Word<'_>], text: &str) -> Option<(&Name, usize)> {
        (2..=MAX_JOINED_WORDS).find_map(|count| {
            let group = words.get(..count)?;
            let whole = group.iter().all(|word| {
                !word.locked && title(word.stem) && !self.saved.contains(&surface(word.stem))
            }) && group.windows(2).all(|pair| {
                pair[0].possessive.is_empty()
                    && matches!(&text[pair[0].end..pair[1].start], " " | "-")
            });
            let heard: String = group.iter().map(|word| letters(word.stem)).collect();
            (whole && heard.len() >= MIN_JOINED)
                .then(|| only(self.names.iter().filter(|name| name.letters == heard)))
                .flatten()
                .map(|name| (name, count))
        })
    }

    fn name(&self, words: &[Word<'_>], at: usize, text: &str) -> Option<&Name> {
        let word = &words[at];
        if word.locked
            || word.stem.chars().count() < 3
            || !word.stem.chars().all(char::is_alphabetic)
            || !title(word.stem)
            || self.saved.contains(&surface(word.stem))
            || everyday(word.stem)
        {
            return None;
        }
        let heard = spelling(word.stem);
        let name = only(self.names.iter().filter(|name| name.spelling == heard)).or_else(|| {
            // "Brendan" is a name of its own, not a worn "Brandon".
            let heard = worn(&heard).filter(|_| !listed(word.stem))?;
            only(
                self.names
                    .iter()
                    .filter(|name| name.worn.as_ref() == Some(&heard)),
            )
        })?;
        // "John Smith" is someone else than the saved "Jon".
        let full_name = |other: usize, gap: std::ops::Range<usize>| {
            let other = &words[other];
            &text[gap] == " "
                && title(other.stem)
                && other.stem.len() > 1
                && !starts_sentence(other.start, text)
                && !self.saved.contains(&surface(other.stem))
        };
        let beside = (at > 0 && full_name(at - 1, words[at - 1].end..word.start))
            || (at + 1 < words.len() && full_name(at + 1, word.end..words[at + 1].start));
        (name.worn.is_some() || !beside).then_some(name)
    }
}

/// Whether an everyday word heard in small letters at `at` is only that, and
/// doesn't stand where a name would: "open parlor and check" is the saved
/// "Parlor", "the frantic crowd" and "an ice cream parlor" are not. In doubt
/// it stays as heard. A saved phrase said in full is always meant.
pub(crate) fn ordinary(text: &str, at: std::ops::Range<usize>) -> bool {
    const BEFORE: &str = " open use ask try check launch start run build ship update deploy fix \
        test install close call show see with to for from about via and or ";
    const AFTER: &str = " and or with is was has needs for to from in on at by then as so now next \
        today tomorrow yesterday first again before after when while but because can will should ";
    let heard = &text[at.clone()];
    if heard.chars().any(char::is_uppercase) || !everyday(heard) {
        return false;
    }
    let words = words(text);
    let (before, rest) = words.split_at(words.partition_point(|word| word.start < at.start));
    if after_article(before) {
        return true;
    }
    let listed = |list: &str, word: &str| list.contains(&format!(" {} ", word.to_lowercase()));
    let begins = before
        .last()
        .is_some_and(|word| &text[word.end..at.start] == " " && listed(BEFORE, word.stem));
    let ends = rest
        .iter()
        .find(|word| word.start >= at.end)
        .is_none_or(|word| {
            text[at.end..word.start].contains(['.', '!', '?', ',', ';', ':'])
                || listed(AFTER, word.stem)
        });
    !(begins && ends)
}

/// Whether one of the last three words makes the next an ordinary noun.
fn after_article(before: &[Word<'_>]) -> bool {
    const ARTICLES: &str =
        " a an the this that these those my your his her its our their some any no ";
    before[before.len().saturating_sub(3)..]
        .iter()
        .any(|word| ARTICLES.contains(&format!(" {} ", word.stem.to_lowercase())))
}

/// `from` as `to` in every whole word of `text` that doesn't open a sentence.
fn replace_inside(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for word in words(text) {
        if word.stem == from && !word.locked && !starts_sentence(word.start, text) {
            out.push_str(&text[copied..word.start]);
            out.push_str(to);
            copied = word.start + from.len();
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Starts with a capital and isn't all capitals.
fn title(word: &str) -> bool {
    word.starts_with(char::is_uppercase) && word.chars().any(char::is_lowercase)
}

/// Whether most of the words around `found` are English.
fn english(words: &[Word<'_>], found: std::ops::Range<usize>) -> bool {
    let near = found.start.saturating_sub(20)..words.len().min(found.end + 20);
    let (mut known, mut all) = (0, 0);
    for at in near.filter(|at| !found.contains(at)) {
        let stem = words[at].stem;
        if stem.chars().count() > 2 && !title(stem) || starts_lowercase(stem) {
            all += 1;
            known += usize::from(stem.len() < 3 || everyday(stem));
        }
    }
    known * 2 >= all
}

fn starts_lowercase(word: &str) -> bool {
    word.chars().count() > 2 && word.starts_with(char::is_lowercase)
}

/// One name, or none when two different ones fit.
fn only<'a>(mut fits: impl Iterator<Item = &'a Name>) -> Option<&'a Name> {
    let first = fits.next()?;
    fits.all(|other| other.written == first.written)
        .then_some(first)
}

/// A name's letters with the spellings that never change its sound evened
/// out. "Kay" and "Kai", "Michel" and "Michael", "Lisa" and "Lissa" differ.
fn spelling(word: &str) -> String {
    let mut word = letters(word);
    for (pair, kept) in [("ay", "aj"), ("oy", "oj"), ("uy", "uj"), ("ae", "aj")] {
        word = word.replace(pair, kept);
    }
    // "Scry" rhymes with "fly", "scree" with "flee".
    if word.ends_with("ee") && word.bytes().filter(|c| is_vowel(*c) || *c == b'y').count() == 2 {
        word.push('j');
    }
    let b = word.as_bytes();
    if let [.., a, c, v] = b
        && a == c
        && !is_vowel(*a)
        && is_vowel(*v)
    {
        word.insert(b.len() - 1, 'q');
    }
    let mut same = folded(&word);
    if let [.., before, b'l', b'e'] = same.as_bytes()
        && !is_vowel(*before)
    {
        same.truncate(same.len() - 2);
        same.push_str("el");
    }
    same
}

fn worn(spelling: &str) -> Option<String> {
    let b = spelling.as_bytes();
    let vowels = b.iter().filter(|c| is_vowel(**c)).count();
    let long = vowels >= 3;
    if b.len() - vowels + usize::from(long) < DISTINCT {
        return None;
    }
    let first = b.iter().position(|c| is_vowel(*c))?;
    let alone = |at: usize| {
        at > 0
            && at + 1 < b.len()
            && (long || at > first)
            && !is_vowel(b[at - 1])
            && !is_vowel(b[at + 1])
    };
    let even = |(at, &c): (usize, &u8)| {
        if is_vowel(c) && alone(at) {
            'e'
        } else {
            c as char
        }
    };
    Some(b.iter().enumerate().map(even).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STUDIO: &str = "Supercortex PitchRail Proviso Chrondle Manaburn Overmind Moku \
        Maelstrom LineJam Parlor Frantic Scry Persephone Mirrodin";

    fn spell(saved: &str, text: &str) -> String {
        let saved: Vec<_> = saved.split_whitespace().map(String::from).collect();
        Names::new(&saved).apply(text)
    }

    #[test]
    fn a_saved_name_spelled_another_way_is_put_right() {
        for (heard, written) in [
            (
                "Use Crondle with Sonnet 5.6.",
                "Use Chrondle with Sonnet 5.6.",
            ),
            (
                "Use Crondel with Sonnet 5.6.",
                "Use Chrondle with Sonnet 5.6.",
            ),
            (
                "Crondell's build, then Krondal",
                "Chrondle's build, then Chrondle",
            ),
            ("Open Skry and Mirodin", "Open Scry and Mirrodin"),
            (
                "Meridin and Monoburn are next",
                "Mirrodin and Manaburn are next",
            ),
            ("Open Mana Burn and check", "Open Manaburn and check"),
            ("Line Jam needs a release", "LineJam needs a release"),
            (
                "I told Sam that Super Cortex is up",
                "I told Sam that Supercortex is up",
            ),
        ] {
            assert_eq!(spell(STUDIO, heard), written);
        }
        assert_eq!(
            spell("Stacey Jon Kris", "Chris asked Stacy and John to come."),
            "Kris asked Stacey and Jon to come."
        );
    }

    /// Heard from synthetic voices or written to break it.
    #[test]
    fn ordinary_sentences_are_never_changed() {
        for said in [
            "I spread lime jam on my toast this morning.",
            "The paper mill had a line jam on Tuesday.",
            "She sent the pitch mail to every investor.",
            "He leaned on the pitch rail beside the field.",
            "The man I burn candles with is my uncle.",
            "Turn the matter over, mind you, before you answer.",
            "She drank a mocha and a coffee.",
            "Polar bears sleep near the harbor.",
            "Meridian Street is closed for repairs.",
            "Scree covered the side of the mountain.",
            "Ronald and Kendall came for dinner.",
            "Trundle the cart down to the shed.",
        ] {
            assert_eq!(spell(STUDIO, said), said);
        }
        for (saved, said) in [
            ("Cary", "Carry the box to the kitchen, please."),
            ("Phil", "Fill out the form and send it back."),
            ("Wil", "Will you come?"),
            ("Marc", "Mark the spot where the ball landed."),
            ("Mae", "See you in May."),
            ("Chyna", "We will be in China in March."),
            ("Joon", "June is warmer than April this year."),
            ("Kai", "I asked Kay about it."),
            ("Jan", "I met Jane."),
            ("Ross", "I met Rose."),
            ("Mario", "I met Maria."),
            ("Simon", "I met Simone."),
            ("Jon", "I met Joan."),
            ("Mick", "I met Mike."),
            ("Nick", "I bought Nike shoes."),
            ("Kristen", "I met Christian."),
            ("Brandon", "I met Brendan."),
            ("Merton", "I met Martin and Marlon."),
            ("Michael", "I met Michel."),
            ("Lissa", "I met Lisa."),
            ("Jon", "We read about John Smith in class."),
            (
                "OpenCode",
                "You can open code in the editor. Open code review next.",
            ),
            ("HiveMind", "The ants share a hive mind."),
            ("TypeGPU", "What type GPU do you have?"),
            ("Mahler", "Ich glaube, der Maler kommt heute nicht."),
        ] {
            assert_eq!(spell(saved, said), said, "{saved}");
        }
    }

    /// What a small on-device editor really wrote for the first two.
    #[test]
    fn an_editor_cannot_turn_ordinary_words_into_a_saved_name() {
        let saved: Vec<_> = STUDIO.split_whitespace().map(String::from).collect();
        let names = Names::new(&saved);
        for (said, edited, kept) in [
            (
                "The paper mill had a line jam on Tuesday.",
                "The paper mill had a LineJam on Tuesday.",
                "The paper mill had a line jam on Tuesday.",
            ),
            (
                "He leaned on the old pitch rail beside the field.",
                "He leaned on the old PitchRail beside the field.",
                "He leaned on the old pitch rail beside the field.",
            ),
            (
                "The frantic crowd ran past the ice cream parlor.",
                "The Frantic crowd ran past the ice cream Parlor.",
                "The frantic crowd ran past the ice cream parlor.",
            ),
            (
                "please open line jam and check it",
                "Please open LineJam and check it.",
                "Please open LineJam and check it.",
            ),
        ] {
            assert_eq!(names.keep_ordinary(said, edited.into()), kept);
        }
    }

    #[test]
    fn two_saved_names_that_fit_leave_the_word_as_heard() {
        assert_eq!(spell("Stacey Stacie", "Ask Stacy."), "Ask Stacy.");
        assert_eq!(spell("Sara Sarah", "Ask Sarah."), "Ask Sarah.");
    }
}
