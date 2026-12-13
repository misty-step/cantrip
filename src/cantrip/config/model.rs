//! Expose only the requested preference. Editing a model cannot activate it,
//! change providers for speech or grant permission to send anything.
use std::fs;
use std::path::Path;

use color_eyre::eyre::{Result, eyre};
use serde::Serialize;

use super::{
    Config, PostProcMode, PostProcProvider, Provider, catalog, render_default_toml,
    update_ui_cache, upsert_toml_key,
};

#[derive(Clone, Copy, Debug, clap::ValueEnum, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelSlot {
    GeminiSpeech,
    OpenrouterSpeech,
    Clean,
    Elevate,
}

impl ModelSlot {
    fn id(self, mut config: Config) -> String {
        match self {
            Self::GeminiSpeech => config.transcription.model,
            Self::OpenrouterSpeech => config.transcription.openrouter_model,
            Self::Clean | Self::Elevate => {
                // Show the requested profile even when another style is active.
                config.post_processing.mode = match self {
                    Self::Clean => PostProcMode::Clean,
                    _ => PostProcMode::Elevate,
                };
                config.post_processing.effective_target().0.to_owned()
            }
        }
    }

    fn update(self, path: &Path, id: Option<&str>, preview: bool) -> Result<(Config, bool)> {
        let Some(id) = id else {
            return Ok((Config::load_or_fresh(path)?, false));
        };
        match self {
            Self::GeminiSpeech => choose_speech(path, Provider::Gemini, id, preview),
            Self::OpenrouterSpeech => choose_speech(path, Provider::OpenRouter, id, preview),
            Self::Clean => choose_editor(path, PostProcMode::Clean, id, preview),
            Self::Elevate => choose_editor(path, PostProcMode::Elevate, id, preview),
        }
    }
}

pub(in crate::cantrip) fn command(
    slot: ModelSlot,
    id: Option<&str>,
    dry_run: bool,
    json: bool,
) -> Result<()> {
    let path = Config::path().ok_or_else(|| eyre!("Cantrip config path unavailable."))?;
    let (config, changed) = slot.update(&path, id, dry_run).map_err(|_| {
        eyre!("Check the model ID and config.toml. To change an editor, select that style first.")
    })?;
    let model = slot.id(config);
    if json {
        println!(
            "{}",
            serde_json::json!({
                "version": 1,
                "slot": slot,
                "id": model,
                "changed": changed && !dry_run,
                "would_change": changed,
                "dry_run": dry_run,
            })
        );
    } else if dry_run {
        println!("Preview: {model}");
    } else {
        println!("{model}");
    }
    Ok(())
}

/// Change only the active style's preference, keeping both configured
/// primary profiles, the fallback and their provider-specific settings.
pub fn set_postproc_model(path: &Path, mode: PostProcMode, model: &str) -> Result<Config> {
    Ok(choose_editor(path, mode, model, false)?.0)
}

fn choose_editor(
    path: &Path,
    mode: PostProcMode,
    model: &str,
    preview: bool,
) -> Result<(Config, bool)> {
    let raw = fs::read_to_string(path)?;
    let mut config = Config::parse(&raw)?;
    let pp = &mut config.post_processing;
    if pp.mode != mode
        || mode == PostProcMode::Raw
        || !pp.enabled
        || pp.provider == PostProcProvider::None
        || (!pp.model_choices().contains(&model)
            && !catalog::valid_id(catalog::cleanup_provider(model), catalog::display_id(model)))
    {
        color_eyre::eyre::bail!("Cleanup settings changed. Choose the model again.");
    }
    let selected = if pp.routes()[0].0 == model { "" } else { model };
    let key = if mode == PostProcMode::Elevate {
        pp.elevate_selection = selected.to_owned();
        "elevate_selection"
    } else {
        pp.clean_selection = selected.to_owned();
        "clean_selection"
    };
    save_model(
        path,
        &raw,
        config,
        "post_processing",
        key,
        selected,
        preview,
    )
}

/// Desktop provider choice stays in settings.json. Keep the other provider's
/// speech model, optional fallback, and CLI provider preference intact.
pub(crate) fn set_speech_model(path: &Path, model: &catalog::Model) -> Result<Config> {
    Ok(choose_speech(path, model.provider, &model.id, false)?.0)
}

fn choose_speech(
    path: &Path,
    provider: Provider,
    id: &str,
    preview: bool,
) -> Result<(Config, bool)> {
    if !catalog::valid_id(provider, id) {
        color_eyre::eyre::bail!("Invalid speech model");
    }
    let raw = match fs::read_to_string(path) {
        Ok(raw) => Some(raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let mut config = if let Some(raw) = &raw {
        Config::parse(raw)?
    } else {
        Config::without_editor()
    };
    let key = match provider {
        Provider::Gemini => {
            id.clone_into(&mut config.transcription.model);
            "model"
        }
        Provider::OpenRouter => {
            id.clone_into(&mut config.transcription.openrouter_model);
            "openrouter_model"
        }
    };
    if let Some(raw) = raw {
        return save_model(path, &raw, config, "transcription", key, id, preview);
    }
    if preview {
        return Ok((config, true));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if path.try_exists()? {
        color_eyre::eyre::bail!("Speech settings changed. Choose the model again.");
    }
    crate::durable::write_private(path, render_default_toml(&config)?.as_bytes())?;
    update_ui_cache(path, config.clone());
    Ok((config, true))
}

fn save_model(
    path: &Path,
    raw: &str,
    config: Config,
    section: &str,
    key: &str,
    value: &str,
    preview: bool,
) -> Result<(Config, bool)> {
    if Config::parse(raw)? == config {
        return Ok((config, false));
    }
    let literal = toml::Value::String(value.to_owned()).to_string();
    let updated = upsert_toml_key(raw, section, key, &literal);
    // A multi-line prompt can contain text that resembles a TOML assignment.
    // Validate the complete result before replacing anything on disk.
    if Config::parse(&updated)? != config || fs::read_to_string(path)? != raw {
        color_eyre::eyre::bail!("Cannot safely update the model. Check config.toml.");
    }
    if !preview {
        crate::durable::write_private(path, updated.as_bytes())?;
        update_ui_cache(path, config.clone());
    }
    Ok((config, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::config::{CloudAccess, set_postproc_mode};

    #[test]
    fn model_previews_and_writes_leave_consent_and_inactive_routes_alone() {
        use ModelSlot::*;
        let dir = std::env::temp_dir().join(format!("cantrip-model-cli-{}", std::process::id()));
        let path = dir.join("config.toml");
        let model = Some("gemini-test");
        assert!(GeminiSpeech.update(&path, model, true).unwrap().1);
        assert!(!dir.exists());
        let (speech, changed) = GeminiSpeech.update(&path, model, false).unwrap();
        assert!(changed);
        assert!(!GeminiSpeech.update(&path, model, false).unwrap().1);
        assert_eq!(speech.cloud_access, Some(CloudAccess::Local));
        assert_eq!(speech.post_processing.mode, PostProcMode::Raw);
        assert!(Clean.update(&path, Some("test/editor"), false).is_err());
        let before = set_postproc_mode(&path, PostProcMode::Clean).unwrap();
        let source = fs::read(&path).unwrap();
        let editor = "gemini:gemini-test";
        assert!(Elevate.update(&path, Some(editor), false).is_err());
        assert!(GeminiSpeech.update(&path, Some("bad id"), true).is_err());
        let (preview, changed) = Clean.update(&path, Some(editor), true).unwrap();
        assert!(changed);
        assert_eq!(fs::read(&path).unwrap(), source);
        let (saved, changed) = Clean.update(&path, Some(editor), false).unwrap();
        assert!(changed);
        assert_eq!(saved, preview);
        assert_eq!(saved.cloud_access, Some(CloudAccess::Local));
        assert_eq!(before.transcription, saved.transcription);
        assert_eq!(Elevate.id(before), Elevate.id(saved));
        let (read, changed) = Clean.update(&path, None, false).unwrap();
        assert!(!changed);
        assert_eq!(Clean.id(read), editor);
        fs::remove_dir_all(dir).unwrap();
    }
}
