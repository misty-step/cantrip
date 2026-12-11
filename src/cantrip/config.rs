//! Single declarative configuration for Cantrip (`~/.config/cantrip/config.toml`).
//!
//! Consolidates speech provider, model, post-processing, Misty Step glossary,
//! deterministic mishear replacements, and safety recording defaults into one
//! human-editable TOML file without touching stock Hex's `settings.json`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use color_eyre::eyre::{Result, WrapErr};
use serde::{Deserialize, Serialize};

pub const ENV_CONFIG_PATH: &str = "CANTRIP_CONFIG";
pub const MAX_GEMINI_VOCAB_TERMS: usize = 1_000;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionProvider {
    #[default]
    Gemini,
    Openrouter,
    Local,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PostProcProvider {
    #[default]
    Openrouter,
    None,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PostProcMode {
    #[default]
    Clean,
    Elevate,
    Raw,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    pub transcription: TranscriptionConfig,
    pub post_processing: PostProcessingConfig,
    pub vocabulary: VocabularyConfig,
    pub recording: RecordingConfig,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct TranscriptionConfig {
    pub provider: TranscriptionProvider,
    pub model: String,
    pub openrouter_model: String,
    pub language: String,
    pub timeout_ms: u64,
    pub fallback_local: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct PostProcessingConfig {
    pub enabled: bool,
    pub provider: PostProcProvider,
    pub model: String,
    pub mode: PostProcMode,
    pub reasoning_effort: String,
    pub provider_order: Vec<String>,
    pub elevate_model: String,
    pub elevate_reasoning_effort: String,
    pub elevate_provider_order: Vec<String>,
    pub timeout_ms: u64,
    pub min_words: usize,
    pub prompt_override: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct VocabularyConfig {
    pub terms: Vec<String>,
    pub replacements: Vec<ReplacementRule>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ReplacementRule {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct RecordingConfig {
    pub keep_audio: bool,
    pub history_retention: String,
    pub failure_notices: bool,
}

impl Default for TranscriptionConfig {
    fn default() -> Self {
        Self {
            provider: TranscriptionProvider::Gemini,
            model: "gemini-transcribe-1".to_owned(),
            openrouter_model: "google/gemini-3.8-flash".to_owned(),
            language: "en-US".to_owned(),
            timeout_ms: 30_000,
            fallback_local: false,
        }
    }
}

impl Default for PostProcessingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: PostProcProvider::Openrouter,
            model: "openai/gpt-6.1-terra".to_owned(),
            mode: PostProcMode::Clean,
            reasoning_effort: "none".to_owned(),
            provider_order: Vec::new(),
            elevate_model: "thinkingmachines/inkling-2-small".to_owned(),
            elevate_reasoning_effort: "minimal".to_owned(),
            elevate_provider_order: vec![
                "Fireworks".to_owned(),
                "Cloudflare".to_owned(),
                "DeepInfra".to_owned(),
            ],
            timeout_ms: 6_000,
            min_words: 3,
            prompt_override: String::new(),
        }
    }
}

impl PostProcessingConfig {
    /// Returns `(model, reasoning_effort, provider_order)` for the active mode.
    pub fn effective_target(&self) -> (&str, &str, &[String]) {
        if self.mode == PostProcMode::Elevate && !self.elevate_model.trim().is_empty() {
            (
                self.elevate_model.trim(),
                self.elevate_reasoning_effort.trim(),
                &self.elevate_provider_order,
            )
        } else {
            (
                self.model.trim(),
                self.reasoning_effort.trim(),
                &self.provider_order,
            )
        }
    }
}

impl Default for VocabularyConfig {
    fn default() -> Self {
        Self {
            terms: default_glossary_terms(),
            replacements: default_replacements(),
        }
    }
}

impl Default for RecordingConfig {
    fn default() -> Self {
        Self {
            keep_audio: true,
            history_retention: "forever".to_owned(),
            failure_notices: true,
        }
    }
}

impl Config {
    /// Returns `~/.config/cantrip/config.toml` or `CANTRIP_CONFIG` if set.
    pub fn path() -> Option<PathBuf> {
        if let Some(override_path) = std::env::var_os(ENV_CONFIG_PATH) {
            let path = PathBuf::from(override_path);
            if !path.as_os_str().is_empty() {
                return Some(path);
            }
        }
        crate::app_paths::home_dir()
            .map(|home| home.join(".config").join("cantrip").join("config.toml"))
    }

    /// Loads config from `CANTRIP_CONFIG` or `~/.config/cantrip/config.toml`,
    /// falling back to defaults if no config file exists yet.
    pub fn load() -> Result<Self> {
        let Some(path) = Self::path() else {
            return Ok(Self::default());
        };
        if !path.exists() {
            return Ok(Self::default());
        }
        Self::load_from(&path)
    }

    /// Loads config only if explicitly present on disk (or via `CANTRIP_CONFIG`).
    /// During `cargo test`, ignores the developer's `~/.config/cantrip/config.toml`
    /// unless `CANTRIP_CONFIG` is explicitly set.
    pub fn load_for_runtime_hook() -> Option<Self> {
        if cfg!(test) && std::env::var_os(ENV_CONFIG_PATH).is_none() {
            return None;
        }
        let path = Self::path()?;
        if !path.exists() {
            return None;
        }
        match Self::load_from(&path) {
            Ok(cfg) => Some(cfg),
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "failed to parse cantrip config");
                None
            }
        }
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .wrap_err_with(|| format!("failed to read cantrip config at {}", path.display()))?;
        let parsed: Self = toml::from_str(&raw)
            .wrap_err_with(|| format!("invalid TOML in cantrip config at {}", path.display()))?;
        Ok(parsed)
    }

    /// Writes a documented default `config.toml` if the target file does not exist.
    pub fn ensure_default_at(path: &Path) -> Result<bool> {
        if path.exists() {
            return Ok(false);
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, render_default_toml(&Self::default())?)?;
        Ok(true)
    }

    /// Returns deduplicated vocabulary terms, capped at Gemini's 1,000-term limit.
    pub fn deduplicated_vocabulary(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for term in &self.vocabulary.terms {
            let trimmed = term.trim();
            if trimmed.is_empty() {
                continue;
            }
            if seen.insert(trimmed.to_lowercase()) {
                out.push(trimmed.to_owned());
                if out.len() >= MAX_GEMINI_VOCAB_TERMS {
                    break;
                }
            }
        }
        out
    }
}

pub fn render_default_toml(config: &Config) -> Result<String> {
    let body = toml::to_string_pretty(config)?;
    Ok(format!(
        "# Cantrip configuration (single source of truth)\n\
         # Override path with {ENV_CONFIG_PATH}=/path/to/config.toml\n\n\
         {body}"
    ))
}

fn default_glossary_terms() -> Vec<String> {
    [
        "Supercortex",
        "Mistystack",
        "Misty Step",
        "Chrondle",
        "Herdr",
        "Kaylee",
        "Mizar",
        "Arcturus",
        "Alnilam",
        "Antigravity",
        "OpenCode",
        "OpenRouter",
        "Tailscale",
        "Cloudflare",
        "Phaedrus",
        "Mirrodin",
        "WorkOS",
        "PostHog",
        "Supabase",
        "Daybook",
        "Claude Code",
        "Codex",
        "Mirari",
        "Evoke",
        "Verdict",
        "Starving Plumbers",
        "Upkeep",
        "Persephone",
        "Spellbook",
        "Quint",
        "Twincast",
        "Braun",
        "Deepgram",
        "ElevenLabs",
        "Readwise",
        "Cantrip",
        "QuickJS",
        "Worktree",
        "Playwright",
        "Overmind",
        "Scry",
        "Serenity",
        "Tach",
        "ibelick",
        "Elo",
        "FSRS",
        "D-192",
        "Hex",
        "PipeWire",
        "Ghostty",
        "QMD",
        "Gemini Transcribe 1",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn default_replacements() -> Vec<ReplacementRule> {
    [
        ("Merari", "Mirari"),
        ("Murari", "Mirari"),
        ("Mirarry", "Mirari"),
        ("Qtrip", "Cantrip"),
        ("Kantrap", "Cantrip"),
        ("Gantrip", "Cantrip"),
        ("Starving plumbers", "Starving Plumbers"),
        ("Over mind", "Overmind"),
        ("Super cortex", "Supercortex"),
        ("Twin cast", "Twincast"),
        ("Spell book", "Spellbook"),
        ("Gemini Ford and Need", "Gemini 4 Neon"),
        ("Grokbot", "Grok Bot"),
    ]
    .into_iter()
    .map(|(from, to)| ReplacementRule {
        from: from.to_owned(),
        to: to.to_owned(),
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrips_through_toml() {
        let cfg = Config::default();
        let toml_text = render_default_toml(&cfg).unwrap();
        let parsed: Config = toml::from_str(&toml_text).unwrap();
        assert_eq!(parsed, cfg);
        assert_eq!(parsed.transcription.provider, TranscriptionProvider::Gemini);
        assert_eq!(parsed.transcription.model, "gemini-transcribe-1");
        assert_eq!(parsed.post_processing.model, "openai/gpt-6.1-terra");
        assert_eq!(parsed.post_processing.reasoning_effort, "none");
        assert!(parsed.post_processing.provider_order.is_empty());
        assert_eq!(
            parsed.post_processing.elevate_model,
            "thinkingmachines/inkling-2-small"
        );
        assert_eq!(parsed.post_processing.elevate_reasoning_effort, "minimal");
        assert_eq!(
            parsed.post_processing.elevate_provider_order,
            vec!["Fireworks", "Cloudflare", "DeepInfra"]
        );
        assert!(parsed.recording.keep_audio);
        assert_eq!(parsed.recording.history_retention, "forever");
    }

    #[test]
    fn effective_target_switches_between_clean_and_elevate() {
        let mut cfg = Config::default();
        assert_eq!(
            cfg.post_processing.effective_target(),
            ("openai/gpt-6.1-terra", "none", &[][..])
        );
        cfg.post_processing.mode = PostProcMode::Elevate;
        let expected_providers = vec![
            "Fireworks".to_owned(),
            "Cloudflare".to_owned(),
            "DeepInfra".to_owned(),
        ];
        assert_eq!(
            cfg.post_processing.effective_target(),
            (
                "thinkingmachines/inkling-2-small",
                "minimal",
                expected_providers.as_slice()
            )
        );
    }

    #[test]
    fn vocabulary_deduplicates_case_insensitively_and_caps_at_1000() {
        let mut cfg = Config::default();
        cfg.vocabulary.terms = (0..1200).map(|i| format!("Term{i}")).collect();
        cfg.vocabulary.terms.push("term0".to_owned());
        let deduped = cfg.deduplicated_vocabulary();
        assert_eq!(deduped.len(), MAX_GEMINI_VOCAB_TERMS);
    }
}
