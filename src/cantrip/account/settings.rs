//! What this desktop shares with its account: words, provider choices and
//! preferences that mean the same on every device. Permissions to use the
//! cloud, window context, prompts, keys, devices and shortcuts stay here.
use crate::app_settings::AppSettings;
use crate::cantrip::config::{Config, shared};
use crate::dictation::vocabulary::{self, VocabularyEntry};
use cantrip_account::Settings;
use serde_json::{Value, json};

/// Settings that follow a person rather than a machine. A default value is
/// left out, so an untouched preference never overrides a chosen one.
const PREFERENCES: &[&str] = &[
    "clean_up_what_i_say",
    "chinese_script",
    "cjk_spacing",
    "indicator_style",
    "sound_effects",
    "sound_theme",
    "typing_wpm",
    "vocabulary_boost",
];

pub(super) fn host() {
    cantrip_account::set_host(cantrip_account::Host { read, apply });
}

fn word(entry: &VocabularyEntry) -> (String, Value) {
    let key = format!("vocab/{}", entry.term.to_lowercase());
    (
        key,
        json!({"term":entry.term,"sounds_like":entry.sounds_like}),
    )
}

/// `None` when either file can't be read: silence, never a removal.
fn read() -> Option<Settings> {
    let settings = AppSettings::read().ok()?;
    let config = shared::load().ok()?;
    Some(collect(&settings, config.as_ref()))
}

fn collect(settings: &AppSettings, config: Option<&Config>) -> Settings {
    let mut out: Settings = shared::choices(config);
    let mut words = settings.vocabulary.clone();
    if let Some(config) = config {
        for term in &config.vocabulary.terms {
            let _ = vocabulary::add(&mut words, term, &[]);
        }
        // A replacement is a word and how it is misheard. One too long to be
        // a word, such as a snippet, stays in this device's file.
        for rule in &config.vocabulary.replacements {
            let _ = vocabulary::add(&mut words, &rule.to, std::slice::from_ref(&rule.from));
        }
    }
    out.extend(words.iter().map(word));
    if let (Ok(now), Ok(default)) = (
        serde_json::to_value(settings),
        serde_json::to_value(AppSettings::default()),
    ) {
        for name in PREFERENCES {
            if now[name] != default[name] {
                out.insert(format!("pref/{name}"), now[name].clone());
            }
        }
    }
    out
}

/// Changes only what differs from what this device sent, so an edit made
/// here during the sync is kept.
fn apply(shared: &Settings, sent: &Settings) {
    let changes: Settings = shared
        .iter()
        .filter(|(key, value)| sent.get(*key).unwrap_or(&Value::Null) != *value)
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    if changes.is_empty() {
        return;
    }
    if let Err(error) = shared::apply(&changes) {
        tracing::warn!(%error, "could not save the account's provider choices");
    }
    let saved = AppSettings::load().and_then(|base| {
        let next = adopt(&base, &changes);
        if next == base {
            Ok(base)
        } else {
            base.update(&next)
        }
    });
    if let Err(error) = saved {
        tracing::warn!(%error, "could not save the account's vocabulary");
    }
}

fn adopt(base: &AppSettings, changes: &Settings) -> AppSettings {
    let mut next = base.clone();
    for (key, value) in changes {
        if let Some(name) = key.strip_prefix("vocab/") {
            let at = next
                .vocabulary
                .iter()
                .position(|entry| entry.term.to_lowercase() == name);
            let mut one = Vec::new();
            if let Ok(entry) = serde_json::from_value::<VocabularyEntry>(value.clone()) {
                vocabulary::add_clamped(&mut one, &entry.term, &entry.sounds_like);
            }
            match (at, one.pop()) {
                (Some(at), Some(entry)) => next.vocabulary[at] = entry,
                (Some(at), None) if value.is_null() => {
                    next.vocabulary.remove(at);
                }
                (None, Some(entry)) if next.vocabulary.len() < vocabulary::MAX_ENTRIES => {
                    next.vocabulary.push(entry);
                }
                _ => {}
            }
        } else if let Some(name) = key.strip_prefix("pref/")
            && PREFERENCES.contains(&name)
            && let (Ok(mut all), Ok(default)) = (
                serde_json::to_value(&next),
                serde_json::to_value(AppSettings::default()),
            )
        {
            all[name] = if value.is_null() {
                default[name].clone()
            } else {
                value.clone()
            };
            // A newer Cantrip may send a choice this one doesn't know.
            if let Ok(mut known) = serde_json::from_value::<AppSettings>(all) {
                known.source = base.source.clone();
                next = known;
            }
        }
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::config::ReplacementRule;

    #[test]
    fn studio_words_and_preferences_reach_another_desktop() {
        let mut first = AppSettings {
            typing_wpm: 90,
            ..Default::default()
        };
        for (term, heard) in [("Supercortex", "super cortex"), ("Overmind", "over mind")] {
            vocabulary::add(&mut first.vocabulary, term, &[heard.into()]).unwrap();
        }
        let mut config = Config::default();
        config.vocabulary.terms = vec!["Misty Step".into()];
        config.vocabulary.replacements = vec![
            ReplacementRule {
                from: "mana burn".into(),
                to: "Manaburn".into(),
            },
            ReplacementRule {
                from: "my sign-off".into(),
                to: "A long snippet. ".repeat(20),
            },
        ];
        let sent = collect(&first, Some(&config));
        let words: Vec<_> = sent.keys().filter(|k| k.starts_with("vocab/")).collect();
        assert_eq!(
            words,
            [
                "vocab/manaburn",
                "vocab/misty step",
                "vocab/overmind",
                "vocab/supercortex"
            ]
        );
        let second = adopt(&AppSettings::default(), &sent);
        assert_eq!(second.typing_wpm, 90);
        assert_eq!(second.vocabulary.len(), 4);
        assert_eq!(collect(&second, Some(&Config::default())), {
            let mut expected = sent.clone();
            expected.retain(|k, _| !k.starts_with("config/"));
            expected.extend(shared::choices(Some(&Config::default())));
            expected
        });
    }

    #[test]
    fn removals_and_unknown_values_change_only_what_they_name() {
        let mut base = AppSettings {
            typing_wpm: 90,
            microphone: Some("Desk microphone".into()),
            ..Default::default()
        };
        vocabulary::add(&mut base.vocabulary, "Overmind", &[]).unwrap();
        vocabulary::add(&mut base.vocabulary, "Manaburn", &[]).unwrap();
        let changes = json!({"vocab/overmind":null,"pref/typing_wpm":null,
            "pref/sound_theme":"from-the-future","pref/microphone":"Remote","pref/screen_vocabulary":true,
            "vocab/bad":7});
        let next = adopt(&base, changes.as_object().unwrap());
        assert_eq!(next.vocabulary.len(), 1);
        assert_eq!(next.vocabulary[0].term, "Manaburn");
        assert_eq!(next.typing_wpm, AppSettings::default().typing_wpm);
        assert_eq!(next.sound_theme, base.sound_theme);
        assert_eq!(next.microphone, base.microphone);
        assert_eq!(next.screen_vocabulary, base.screen_vocabulary);
    }
}
