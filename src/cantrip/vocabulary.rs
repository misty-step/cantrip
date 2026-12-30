//! Inspect the same ordered provider hints without contacting a provider or
//! initializing the desktop. Vocabulary edits still go through /control.
use color_eyre::eyre::{Result, eyre};
use serde::Serialize;

use super::config::{Config, MAX_GEMINI_VOCAB_TERMS};
use crate::app_settings::AppSettings;

#[derive(Serialize)]
struct Report {
    version: u8,
    terms: Vec<String>,
    omitted: Vec<String>,
    gemini_limit: usize,
    prompt_limit: usize,
    config_replacements: usize,
    desktop_entries: usize,
}

fn report(cfg: &Config, settings: &AppSettings) -> Report {
    let (terms, omitted) = cfg.provider_terms(&settings.vocabulary);
    Report {
        version: 1,
        terms,
        omitted,
        gemini_limit: MAX_GEMINI_VOCAB_TERMS,
        prompt_limit: MAX_GEMINI_VOCAB_TERMS,
        config_replacements: cfg.vocabulary.replacements.len(),
        desktop_entries: settings.vocabulary.len(),
    }
}

pub(super) fn command(json: bool) -> Result<()> {
    let config = Config::load().map_err(|_| eyre!("Check Cantrip config.toml."))?;
    let settings = AppSettings::read()?;
    let output = report(&config, &settings);
    if json {
        println!("{}", serde_json::to_string(&output)?);
    } else {
        println!(
            "{} terms for speech and cleanup, {} omitted (limit {}).",
            output.terms.len(),
            output.omitted.len(),
            output.prompt_limit
        );
        for term in output.terms {
            println!("{term}");
        }
        for term in output.omitted {
            println!("Omitted: {term}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictation::vocabulary::VocabularyEntry;

    #[test]
    fn report_preserves_config_spelling_and_shows_omitted_desktop_terms() {
        let mut config = Config::default();
        config.vocabulary.terms = (0..MAX_GEMINI_VOCAB_TERMS)
            .map(|i| format!("Term{i}"))
            .collect();
        let settings = AppSettings {
            vocabulary: vec![
                VocabularyEntry {
                    term: " term0 ".into(),
                    sounds_like: vec![],
                },
                VocabularyEntry {
                    term: "Ömega".into(),
                    sounds_like: vec!["omega".into()],
                },
            ],
            ..Default::default()
        };
        let result = report(&config, &settings);
        assert_eq!(result.terms, config.effective_vocabulary());
        assert_eq!(result.omitted, ["Ömega"]);
        assert_eq!(result.desktop_entries, 2);
    }
}
