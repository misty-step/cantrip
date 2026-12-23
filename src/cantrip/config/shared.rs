//! Provider choices that follow the account. Whether anything may leave this
//! device is not among them: cloud access, editing on or off, the extra
//! cloud route and window context keep the values chosen here.
use std::fs;
use std::path::Path;

use color_eyre::eyre::{Result, bail, ensure};
use serde_json::{Map, Value};
use toml_edit::Item;

use super::{
    Config, PostProcMode, ReplacementRule, TranscriptionProvider, document, update_ui_cache,
};
use crate::dictation::vocabulary::{self, VocabularyEntry};

const CHOICES: &[(&str, &str)] = &[
    ("transcription", "provider"),
    ("transcription", "model"),
    ("transcription", "openrouter_model"),
    ("transcription", "language"),
    ("post_processing", "mode"),
    ("post_processing", "clean_selection"),
    ("post_processing", "elevate_selection"),
    ("post_processing", "model"),
    ("post_processing", "reasoning_effort"),
    ("post_processing", "provider_order"),
    ("post_processing", "elevate_model"),
    ("post_processing", "elevate_reasoning_effort"),
    ("post_processing", "elevate_provider_order"),
    ("post_processing", "fallback_model"),
    ("post_processing", "fallback_reasoning_effort"),
    ("post_processing", "fallback_provider_order"),
];

/// A level saved for one model. Each is its own setting, so two devices can
/// change different models without undoing each other.
const LEVELS: [(&str, &str); 2] = [
    ("clean", "config/post_processing.clean.reasoning/"),
    ("elevate", "config/post_processing.elevate.reasoning/"),
];

/// Local recognition and Raw keep words on this device. The account neither
/// learns nor changes a choice while it stands.
fn kept_here(config: &Config, key: &str) -> bool {
    match key {
        "provider" => config.transcription.provider == TranscriptionProvider::Local,
        "mode" => config.post_processing.mode == PostProcMode::Raw,
        _ => false,
    }
}

pub(crate) fn load() -> Result<Option<Config>> {
    match Config::path() {
        Some(path) if path.try_exists()? => Config::load_from(&path).map(Some),
        _ => Ok(None),
    }
}

/// Each choice that differs from the default, or `null` where this device
/// has no answer.
pub(crate) fn choices(config: Option<&Config>) -> Map<String, Value> {
    let now = config.and_then(|c| serde_json::to_value(c).ok());
    let default = serde_json::to_value(Config::default()).unwrap_or_default();
    let mut out = Map::new();
    for (section, key) in CHOICES {
        let name = format!("config/{section}.{key}");
        match (config, &now) {
            (Some(config), Some(now)) if !kept_here(config, key) => {
                // An empty selection is left out of the file altogether.
                let value = &now[section][key];
                if !value.is_null() && *value != default[section][key] {
                    out.insert(name, value.clone());
                }
            }
            _ => {
                out.insert(name, Value::Null);
            }
        }
    }
    if let Some(edit) = config.map(|c| &c.post_processing) {
        for ((_, prefix), style) in LEVELS.iter().zip([&edit.clean, &edit.elevate]) {
            for (model, level) in &style.reasoning {
                out.insert(format!("{prefix}{model}"), level.as_str().into());
            }
        }
    }
    out
}

/// Save what changed in the account. A device without a config file has not
/// set up providers, so nothing is written for it.
pub(crate) fn apply(changes: &Map<String, Value>) -> Result<()> {
    match Config::path() {
        Some(path) if path.try_exists()? => apply_at(&path, changes),
        _ => Ok(()),
    }
}

fn apply_at(path: &Path, changes: &Map<String, Value>) -> Result<()> {
    let raw = fs::read_to_string(path)?;
    let before = Config::parse(&raw)?;
    let mut text = raw.clone();
    for (key, value) in changes {
        // One value from a newer Cantrip must not block the others.
        if let Ok(next) = change(&text, &before, key, value)
            && Config::parse(&next).is_ok()
        {
            text = next;
        }
    }
    if text == raw {
        return Ok(());
    }
    let after = Config::parse(&text)?;
    let permissions = |c: &Config| {
        let edit = &c.post_processing;
        (
            c.cloud_access,
            edit.enabled,
            edit.provider,
            edit.include_window_context,
            c.transcription.fallback_openrouter,
            c.recording.clone(),
        )
    };
    ensure!(
        permissions(&before) == permissions(&after) && fs::read_to_string(path)? == raw,
        "Cannot safely update Cantrip config.toml."
    );
    crate::durable::write_private(path, text.as_bytes())?;
    update_ui_cache(path, after);
    Ok(())
}

fn change(text: &str, before: &Config, key: &str, value: &Value) -> Result<String> {
    if let Some(term) = key.strip_prefix("vocab/") {
        // Added words live with this desktop's own. Only a removal has to
        // reach the ones listed in the file.
        return if value.is_null() {
            forget(text, term)
        } else {
            Ok(text.to_owned())
        };
    }
    for (style, prefix) in LEVELS {
        if let Some(model) = key.strip_prefix(prefix) {
            return set_level(text, before, style, model, value);
        }
    }
    let Some((section, name)) = CHOICES
        .iter()
        .find(|(section, name)| key == format!("config/{section}.{name}"))
    else {
        return Ok(text.to_owned());
    };
    if kept_here(before, name) {
        return Ok(text.to_owned());
    }
    let default = serde_json::to_value(Config::default())?;
    let value = match value {
        Value::Null => &default[section][name],
        value => value,
    };
    let value: toml_edit::Value = match value {
        Value::Null => "".into(),
        Value::String(s)
            if !matches!((*name, s.as_str()), ("mode", "raw") | ("provider", "local")) =>
        {
            s.as_str().into()
        }
        Value::Array(all) if all.iter().all(Value::is_string) => {
            all.iter().filter_map(Value::as_str).collect()
        }
        _ => bail!("Unknown choice."),
    };
    document::set(text, section, name, value)
}

fn set_level(
    text: &str,
    before: &Config,
    style: &str,
    model: &str,
    value: &Value,
) -> Result<String> {
    let edit = &before.post_processing;
    let saved = if style == "clean" {
        &edit.clean
    } else {
        &edit.elevate
    };
    if value.is_null() && !saved.reasoning.contains_key(model) {
        return Ok(text.to_owned());
    }
    let mut doc = document::parse(text)?;
    let edit = document::section(doc.as_table_mut(), "post_processing")?;
    let levels = document::section(document::section(edit, style)?, "reasoning")?;
    match value {
        Value::Null => {
            levels.remove(model);
        }
        Value::String(level) => document::put(levels, model, level.as_str()),
        _ => bail!("Unknown choice."),
    }
    Ok(doc.to_string())
}

fn forget(text: &str, term: &str) -> Result<String> {
    let mut doc = document::parse(text)?;
    let Some(section) = doc.get_mut("vocabulary").and_then(Item::as_table_like_mut) else {
        return Ok(text.to_owned());
    };
    let other = |word: Option<&str>| word.is_none_or(|w| w.trim().to_lowercase() != term);
    if let Some(terms) = section.get_mut("terms").and_then(Item::as_array_mut) {
        terms.retain(|word| other(word.as_str()));
    }
    let rules = section.get_mut("replacements");
    if let Some(rules) = rules {
        if let Some(rules) = rules.as_array_mut() {
            rules.retain(|rule| other(rule.as_inline_table().and_then(|r| r.get("to")?.as_str())));
        } else if let Some(rules) = rules.as_array_of_tables_mut() {
            rules.retain(|rule| other(rule.get("to").and_then(Item::as_str)));
        }
    }
    Ok(doc.to_string())
}

/// The words in the config file, each with how it is misheard, added to `words`.
pub(crate) fn add_words(config: &Config, words: &mut Vec<VocabularyEntry>) {
    for term in &config.vocabulary.terms {
        let _ = vocabulary::add(words, term, &[]);
    }
    // A replacement is a word and how it is misheard. One too long to be
    // a word, such as a snippet, stays in this device's file.
    for rule in &config.vocabulary.replacements {
        let _ = vocabulary::add(words, &rule.to, std::slice::from_ref(&rule.from));
    }
}

/// Removes a word from the config file; whether it was there.
pub(crate) fn remove_word(term: &str) -> Result<bool> {
    match Config::path() {
        Some(path) if path.try_exists()? => remove_word_at(&path, term),
        _ => Ok(false),
    }
}

fn remove_word_at(path: &Path, term: &str) -> Result<bool> {
    let config = Config::parse(&fs::read_to_string(path)?)?;
    let mut words = vec![];
    add_words(&config, &mut words);
    if !vocabulary::contains(&words, term) {
        return Ok(false);
    }
    let key = format!("vocab/{}", term.trim().to_lowercase());
    apply_at(path, &Map::from_iter([(key, Value::Null)]))?;
    Ok(true)
}

/// Misheard spellings saved with a word, on any device, correct a transcript
/// exactly like the file's own rules. Those come first.
pub(super) fn with_spellings(
    rules: &[ReplacementRule],
    words: &[VocabularyEntry],
) -> Vec<ReplacementRule> {
    let mut all = rules.to_vec();
    for word in words {
        for from in &word.sounds_like {
            if !all
                .iter()
                .any(|r| r.from.to_lowercase() == from.to_lowercase())
            {
                all.push(ReplacementRule {
                    from: from.clone(),
                    to: word.term.clone(),
                });
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::config::CloudAccess;
    use serde_json::json;

    #[test]
    fn an_account_changes_choices_but_never_permissions() {
        let dir = std::env::temp_dir().join(format!("cantrip-shared-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let source = "# mine\ncloud_access = 'local'\n[transcription]\nmodel = 'old' # keep\n\
            [post_processing]\nmode = 'clean'\nprompt_override = 'private'\n\
            [vocabulary]\nterms = ['Overmind', 'Red Kite']\n\
            replacements = [{ from = 'over mind', to = 'Overmind' }, { from = 'a', to = 'b' }]\n";
        fs::write(&path, source).unwrap();
        let sent = choices(Some(&Config::load_from(&path).unwrap()));
        assert_eq!(sent["config/transcription.model"], "old");
        assert!(!json!(sent).to_string().contains("private"));
        let changes = json!({
            "config/transcription.model":"new", "config/transcription.provider":"openrouter",
            "config/post_processing.mode":"elevate",
            "config/post_processing.provider_order":["One","Two"],
            "config/post_processing.reasoning_effort":null,
            "config/transcription.language":{"future":true},
            "config/cloud_access":"both", "config/post_processing.include_window_context":true,
            "config/transcription.fallback_openrouter":true, "vocab/overmind":null
        });
        apply_at(&path, changes.as_object().unwrap()).unwrap();
        let config = Config::load_from(&path).unwrap();
        assert_eq!(config.transcription.model, "new");
        assert_eq!(
            config.transcription.provider,
            TranscriptionProvider::Openrouter
        );
        assert_eq!(config.transcription.language, "en-US");
        assert_eq!(config.post_processing.mode, PostProcMode::Elevate);
        assert_eq!(config.post_processing.provider_order, ["One", "Two"]);
        assert_eq!(config.cloud_access, Some(CloudAccess::Local));
        assert!(!config.post_processing.include_window_context);
        assert!(!config.transcription.fallback_openrouter);
        assert_eq!(config.vocabulary.terms, ["Red Kite"]);
        assert_eq!(config.vocabulary.replacements.len(), 1);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# mine") && text.contains("# keep"));

        // Raw and local recognition stay put, and say nothing to the account.
        fs::write(
            &path,
            "[transcription]\nprovider = 'local'\n[post_processing]\nmode = 'raw'\n",
        )
        .unwrap();
        let before = fs::read_to_string(&path).unwrap();
        let sent = choices(Some(&Config::load_from(&path).unwrap()));
        assert!(sent["config/transcription.provider"].is_null());
        assert!(sent["config/post_processing.mode"].is_null());
        let changes = json!({"config/transcription.provider":"openrouter","config/post_processing.mode":"clean"});
        apply_at(&path, changes.as_object().unwrap()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        assert!(choices(None).values().all(Value::is_null));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_level_for_one_model_travels_without_touching_the_others() {
        let dir = std::env::temp_dir().join(format!("cantrip-levels-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let clean = "config/post_processing.clean.reasoning";
        let source = "[post_processing]\nmode = 'clean'\n\
            [post_processing.clean]\nprompt = 'private'\n\
            [post_processing.clean.reasoning]\n'one/editor-1.2' = 'high' # mine\n";
        fs::write(&path, source).unwrap();
        let sent = choices(Some(&Config::load_from(&path).unwrap()));
        assert_eq!(sent[&format!("{clean}/one/editor-1.2")], "high");
        assert!(!json!(sent).to_string().contains("private"));

        // Removing a level nobody saved here leaves the file alone.
        let nothing = json!({format!("{clean}/two/editor"): null});
        apply_at(&path, nothing.as_object().unwrap()).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), source);

        let changes = json!({
            format!("{clean}/two/editor"): "minimal",
            format!("{clean}/three/editor"): {"future": true},
            "config/post_processing.elevate.reasoning/one/editor-1.2": "low"
        });
        apply_at(&path, changes.as_object().unwrap()).unwrap();
        let edit = Config::load_from(&path).unwrap().post_processing;
        let levels: Vec<_> = edit
            .clean
            .reasoning
            .iter()
            .map(|(model, level)| (model.as_str(), level.as_str()))
            .collect();
        assert_eq!(
            levels,
            [("one/editor-1.2", "high"), ("two/editor", "minimal")]
        );
        assert_eq!(edit.elevate.reasoning["one/editor-1.2"], "low");
        assert_eq!(edit.clean.prompt.as_deref(), Some("private"));
        assert!(fs::read_to_string(&path).unwrap().contains("# mine"));

        let removed = json!({format!("{clean}/one/editor-1.2"): null});
        apply_at(&path, removed.as_object().unwrap()).unwrap();
        let edit = Config::load_from(&path).unwrap().post_processing;
        assert!(!edit.clean.reasoning.contains_key("one/editor-1.2"));
        assert_eq!(edit.clean.reasoning["two/editor"], "minimal");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_word_is_removed_from_the_file_with_its_spellings_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let text = "# Mine\n[vocabulary]\nterms = [\"Teapot\", \"Kettle\"]\nreplacements = [{ from = \"tea pot\", to = \"Teapot\" }, { from = \"ladel\", to = \"Ladle\" }]\n";
        fs::write(&path, text).unwrap();
        assert!(!remove_word_at(&path, "Saucer").unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert!(remove_word_at(&path, " teapot ").unwrap());
        let left = fs::read_to_string(&path).unwrap();
        assert!(left.starts_with("# Mine"));
        let mut words = vec![];
        add_words(&Config::parse(&left).unwrap(), &mut words);
        let terms: Vec<_> = words.iter().map(|word| word.term.as_str()).collect();
        assert_eq!(terms, ["Kettle", "Ladle"]);
    }

    #[test]
    fn studio_words_are_spelled_right_with_or_without_editing() {
        let words = [
            ("Supercortex", "super cortex"),
            ("Overmind", "over mind"),
            ("Manaburn", "mana burn"),
            ("Misty Step", "misty stepp"),
        ]
        .map(|(term, heard)| VocabularyEntry {
            term: term.into(),
            sounds_like: vec![heard.into()],
        });
        let file = [ReplacementRule {
            from: "Over Mind".into(),
            to: "Overmind".into(),
        }];
        let rules = with_spellings(&file, &words);
        assert_eq!(rules.len(), 4);
        let terms = words.map(|w| w.term);
        let text = crate::cantrip::stage1::clean(
            "Ask over mind to run super cortex, then use mana burn at misty stepp. OVERMIND, supercortex and misty step too.",
            &terms,
            &rules,
        );
        assert_eq!(
            text,
            "Ask Overmind to run Supercortex, then use Manaburn at Misty Step. Overmind, Supercortex and Misty Step too."
        );
    }
}
