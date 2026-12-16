//! A useful name before the optional notes writer answers. Use only words
//! already on the device. A failed generation leaves this title in place.

use super::{MeetingManifest, TitleSource, TranscriptEntry};
use crate::app_settings::MeetingSummaries;

/// Classify placeholders only when a new call or calendar entry supplies
/// them. Never guess the origin of an older name or of a manual rename.
pub(super) fn source(title: &str, source: TitleSource) -> TitleSource {
    if matches!(source, TitleSource::Call | TitleSource::Calendar)
        && matches!(
            title.trim().to_ascii_lowercase().as_str(),
            "meeting"
                | "untitled"
                | "untitled meeting"
                | "zoom meeting"
                | "microsoft teams meeting"
                | "teams meeting"
                | "google meet"
        )
    {
        TitleSource::Default
    } else {
        source
    }
}

pub(super) fn at_publication(manifest: &mut MeetingManifest, entries: &[TranscriptEntry]) {
    fill(manifest, entries, crate::app_settings::meeting_summaries());
}

fn fill(manifest: &mut MeetingManifest, entries: &[TranscriptEntry], summaries: MeetingSummaries) {
    if summaries == MeetingSummaries::Off
        || manifest.title_source() != TitleSource::Default
        || manifest.notes.is_some()
        || manifest.provisional_title.is_some()
        || !entries.iter().any(|entry| !entry.text.trim().is_empty())
    {
        return;
    }
    manifest.provisional_title = manifest
        .chapters
        .iter()
        .map(|chapter| chapter.title.trim())
        .find(|title| !title.is_empty())
        .map(str::to_owned)
        .or_else(|| topic(entries));
}

/// Pick a short contiguous phrase whose words recur across the discussion.
/// Never splice distant words into an invented claim. This is just a label
/// while the preferred writer is unavailable or still working.
fn topic(entries: &[TranscriptEntry]) -> Option<String> {
    let mut counts = std::collections::HashMap::<String, usize>::new();
    let mut phrases = Vec::new();
    for clause in entries.iter().flat_map(|e| {
        e.text
            .split(['.', ',', '?', '!', ';', ':', '。', '！', '？', '、'])
    }) {
        let words = clause.split_whitespace().collect::<Vec<_>>();
        for phrase in words.split(|word| {
            let lower = word.to_lowercase();
            word.chars().count() < 3
                || !word.chars().all(|c| c.is_alphabetic() || c == '-')
                || super::chapters::STOP_WORDS.contains(&lower.as_str())
                || matches!(
                    lower.as_str(),
                    "everyone"
                        | "everybody"
                        | "morning"
                        | "afternoon"
                        | "evening"
                        | "thanks"
                        | "thank"
                        | "discuss"
                )
        }) {
            if phrase.is_empty() {
                continue;
            }
            let text = phrase[..phrase.len().min(5)].join(" ");
            let keys = super::chapters::content_words(&text);
            if keys.is_empty() {
                continue;
            }
            for key in &keys {
                *counts.entry(key.clone()).or_default() += 1;
            }
            phrases.push((text, keys));
        }
    }
    // A long subject word beats several short conversational words. Prefer
    // context for recurring topics, otherwise break ties toward later speech.
    let (phrase, _) = phrases.into_iter().max_by_key(|(_, keys)| {
        let weight = keys
            .iter()
            .map(|word| word.chars().count() * counts[word])
            .max();
        let repeated = keys.iter().any(|word| counts[word] > 1);
        (weight, if repeated { keys.len() } else { 0 })
    })?;
    let mut chars = phrase.chars();
    let mut title = chars.next()?.to_uppercase().collect::<String>();
    title.extend(chars.take(71));
    Some(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meeting::{
        MeetingNotes, MeetingSource, default_title, display_title, set_title_source,
    };

    fn meeting() -> MeetingManifest {
        let mut manifest: MeetingManifest = serde_json::from_str(include_str!(
            "../../tests/fixtures/meetings/1790000000000-1001/manifest.json"
        ))
        .unwrap();
        manifest.title = default_title(manifest.app.as_deref(), manifest.created_at_ms);
        manifest.title_source = None;
        manifest.provisional_title = None;
        manifest.notes = None;
        manifest.chapters.clear();
        manifest
    }

    fn speech() -> Vec<TranscriptEntry> {
        vec![
            TranscriptEntry::new(MeetingSource::System, 0, 2000, "Good morning everyone."),
            TranscriptEntry::new(
                MeetingSource::Microphone,
                3000,
                6000,
                "Let's fix the duplicate order confirmations.",
            ),
            TranscriptEntry::new(
                MeetingSource::System,
                7000,
                9500,
                "The order confirmations go out twice.",
            ),
        ]
    }

    #[test]
    fn short_calls_favor_a_concrete_subject_over_small_talk() {
        for (text, expected) in [
            (
                "Good morning everyone. Let's ship checkout.",
                "Ship checkout",
            ),
            (
                "Can you hear me? Can you hear me? We must ship the payments fix. The payments fix is live.",
                "Payments fix",
            ),
            ("The deployment is approved.", "Deployment"),
            (
                "Hey everyone. Good morning everyone. Everyone can hear me? We’re planning the launch. Set the launch date for Friday.",
                "Launch date",
            ),
            (
                "Good afternoon everybody. Thanks for joining. Let’s discuss new website copy. We’ll send drafts on Monday. Thank you so much everybody.",
                "New website copy",
            ),
        ] {
            let line = TranscriptEntry::new(MeetingSource::System, 0, 5_000, text);
            assert_eq!(topic(&[line]).as_deref(), Some(expected));
        }
    }

    #[test]
    fn an_unnamed_call_gets_a_topic_even_without_a_model_then_prefers_the_writers_title() {
        let mut manifest = meeting();
        manifest.title = "Microsoft Teams Meeting".into();
        set_title_source(&mut manifest, TitleSource::Calendar);
        fill(&mut manifest, &speech(), MeetingSummaries::Mac);
        assert_eq!(display_title(&manifest), "Duplicate order confirmations");
        assert!(manifest.notes.is_none());
        manifest.notes = Some(MeetingNotes {
            title: "Fixing duplicate order confirmations".into(),
            ..Default::default()
        });
        manifest.chapters = ["Introductions", "Payment processing"]
            .map(|label| crate::meeting::Chapter {
                title: label.into(),
                ..Default::default()
            })
            .into();
        assert_eq!(
            display_title(&manifest),
            "Fixing duplicate order confirmations"
        );
    }

    #[test]
    fn personal_names_and_meaningful_calendar_and_call_titles_are_preserved() {
        for source in [TitleSource::Call, TitleSource::Calendar, TitleSource::User] {
            let mut manifest = meeting();
            manifest.title = "Weekly design sync".into();
            set_title_source(&mut manifest, source);
            fill(&mut manifest, &speech(), MeetingSummaries::OpenCode);
            assert!(manifest.provisional_title.is_none());
            assert_eq!(display_title(&manifest), "Weekly design sync");
        }
        let mut manifest = meeting();
        set_title_source(&mut manifest, TitleSource::User);
        fill(&mut manifest, &speech(), MeetingSummaries::Mac);
        assert_eq!(manifest.title_source(), TitleSource::User);
        assert!(manifest.provisional_title.is_none());
    }

    #[test]
    fn disabled_notes_silence_and_a_live_title_need_no_fallback() {
        let mut manifest = meeting();
        fill(&mut manifest, &speech(), MeetingSummaries::Off);
        assert!(manifest.provisional_title.is_none());
        fill(&mut manifest, &[], MeetingSummaries::Mac);
        assert!(manifest.provisional_title.is_none());
        manifest.provisional_title = Some("Billing migration".into());
        fill(&mut manifest, &speech(), MeetingSummaries::Mac);
        assert_eq!(display_title(&manifest), "Billing migration");
    }
}
