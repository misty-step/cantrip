//! Compare values in order. A model name can acquire a hyphen and a spoken
//! count can become a digit. A genuine minus sign, duplicate or version must
//! survive. Error messages are safe to display outside the transcript.
use std::sync::OnceLock;

use regex::Regex;

const SMALL: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];

#[derive(Debug, PartialEq, Eq)]
struct Number<'a> {
    value: &'a str,
    negative: bool,
    // A written-out number can be a pronoun. Only trade it for a digit
    // when the adjacent noun/label agrees on both sides of the edit.
    spoken: bool,
    before: &'a str,
    after: &'a str,
    label: bool,
}

fn tokens(text: &str) -> Vec<Number<'_>> {
    static TOKENS: OnceLock<Regex> = OnceLock::new();
    let pattern = TOKENS.get_or_init(|| Regex::new(r"\d+(?:\.\d+)*|[\p{Alphabetic}_]+").unwrap());
    let words: Vec<_> = pattern.find_iter(text).collect();
    let mut result = Vec::new();
    let mut next_label = 1;
    for (i, word) in words.iter().enumerate() {
        let before = i.checked_sub(1).map_or("", |j| words[j].as_str());
        let after = words.get(i + 1).map_or("", |w| w.as_str());
        let prefix = &text[..word.start()];
        let suffix = &text[word.end()..];
        let spoken = !word.as_str().starts_with(char::is_numeric);
        let value = if spoken {
            const DIGITS: [&str; 20] = [
                "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14",
                "15", "16", "17", "18", "19",
            ];
            let Some(index) = SMALL
                .iter()
                .position(|w| word.as_str().eq_ignore_ascii_case(w))
            else {
                continue;
            };
            // Do not consume a component of "twenty one" or "one hundred"
            // as if it were a standalone 1.
            if [
                "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
                "hundred", "thousand", "million", "billion", "point",
            ]
            .iter()
            .any(|w| before.eq_ignore_ascii_case(w) || after.eq_ignore_ascii_case(w))
            {
                continue;
            }
            DIGITS[index]
        } else {
            word.as_str()
        };
        // The separator in GPT-6.1 is not the sign in "temperature -6.1".
        let negative = prefix.ends_with('−')
            || prefix
                .strip_suffix('-')
                .is_some_and(|left| !left.ends_with(char::is_alphabetic))
            || before.eq_ignore_ascii_case("negative")
            || before.eq_ignore_ascii_case("minus");
        let label = !spoken
            && !negative
            && value.parse::<usize>().ok() == Some(next_label)
            && prefix
                .rsplit('\n')
                .next()
                .is_none_or(|line| line.trim().is_empty())
            && (suffix.starts_with(". ") || suffix.starts_with(") "));
        if label {
            next_label += 1;
        }
        result.push(Number {
            value,
            negative,
            spoken,
            before,
            after,
            label,
        });
    }
    result
}

fn equivalent(left: &Number<'_>, right: &Number<'_>) -> bool {
    if left.value != right.value || left.negative != right.negative {
        return false;
    }
    left.spoken == right.spoken
        || (!left.before.is_empty() && left.before.eq_ignore_ascii_case(right.before))
        || (!left.after.is_empty() && left.after.eq_ignore_ascii_case(right.after))
}

pub(super) fn validate(input: &str, output: &str) -> Result<(), String> {
    let source = tokens(input);
    let candidate = tokens(output);
    let digits = |n: &&Number<'_>| !n.spoken;
    // Ignore edits to prose like "that one" when no digits changed.
    let unchanged = source
        .iter()
        .filter(digits)
        .map(|n| (n.value, n.negative))
        .eq(candidate
            .iter()
            .filter(digits)
            .map(|n| (n.value, n.negative)));
    if unchanged {
        return Ok(());
    }
    // List markers are additional only if an actual list was produced.
    let added_list =
        candidate.iter().filter(|n| n.label).count() >= 2 && !source.iter().any(|n| n.label);
    let mut expected = source.iter().peekable();
    for actual in &candidate {
        if added_list && actual.label {
            continue;
        }
        if expected.next_if(|n| equivalent(n, actual)).is_none() {
            return Err("changed a numeric literal".into());
        }
    }
    if expected.next().is_some() {
        return Err("dropped a numeric literal".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_model_spelling_without_licensing_new_numbers() {
        let input = "Gemini transcribe one and GPT 6.1 Terra with Gemini Transcribe one";
        for output in [
            "Gemini Transcribe 1 and GPT-6.1 Terra with Gemini Transcribe 1.",
            "Gemini Transcribe One and GPT-6.1 Terra with Gemini Transcribe one.",
            "Gemini Transcribe 1 and GPT 6.1 Terra with Gemini Transcribe one.",
        ] {
            assert_eq!(validate(input, output), Ok(()));
        }
        for output in [
            "Gemini Transcribe 1 and GPT-6.2 Terra with Gemini Transcribe 1.",
            "Gemini Transcribe 1 and GPT-6.1 Terra with Gemini Transcribe 2.",
            "Gemini Transcribe and GPT-6.1 Terra with Gemini Transcribe 1.",
            "Gemini Transcribe One and GPT-6.1 Terra with Gemini Transcribe one 77.",
        ] {
            assert!(validate(input, output).is_err());
        }
    }

    #[test]
    fn sign_order_context_multiplicity_and_spurious_labels_are_protected() {
        for (input, output) in [
            ("Set -5 degrees", "Set 5 degrees"),
            ("Set 5 degrees", "Set −5 degrees"),
            ("Use 4 and 4", "Use 4"),
            ("Set 1 then 2", "Set 2 then 1"),
            ("Use one node", "Use two nodes and send 1 alert"),
            ("Use twenty one nodes", "Use 1 node"),
            ("Use one hundred nodes", "Use 1 node"),
            ("Send the note", "99. Send the note"),
            ("Build v3.2.1", "Build v3.2"),
        ] {
            assert!(validate(input, output).is_err());
        }
        assert!(validate("First test then ship", "1. Test\n2. Ship").is_ok());
    }
}
