//! Single declarative configuration for Cantrip (`~/.config/cantrip/config.toml`).
//!
//! Consolidates speech provider, model, post-processing, Misty Step glossary,
//! deterministic mishear replacements, and safety recording defaults into one
//! human-editable TOML file without touching stock Hex's `settings.json`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use color_eyre::eyre::{Result, WrapErr};
use serde::{Deserialize, Serialize};

use super::catalog::{self, Provider};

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
    /// Base allowance per attempt. The runtime adds a length-dependent budget.
    pub timeout_ms: u64,
    #[serde(default = "default_true")]
    pub fallback_openrouter: bool,
    /// Legacy value retained solely for v1 speech checkpoint hashes. Local
    /// recovery is unconditional, even for older files containing false.
    pub fallback_local: bool,
}

fn default_true() -> bool {
    true
}

fn default_clean_fallback_model() -> String {
    "thinkingmachines/inkling-2-small".to_owned()
}

fn default_elevate_effort() -> String {
    "minimal".to_owned()
}

fn default_elevate_providers() -> Vec<String> {
    vec![
        "Fireworks".to_owned(),
        "Cloudflare".to_owned(),
        "DeepInfra".to_owned(),
    ]
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct PostProcessingConfig {
    pub enabled: bool,
    /// Include foreground application and window title in cloud cleanup.
    pub include_window_context: bool,
    pub provider: PostProcProvider,
    pub model: String,
    pub mode: PostProcMode,
    /// Either a configured route or a model explicitly selected from discovery.
    /// Empty follows the mode's own model, including subsequent TOML edits.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub clean_selection: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub elevate_selection: String,
    pub reasoning_effort: String,
    pub provider_order: Vec<String>,
    pub elevate_model: String,
    pub elevate_reasoning_effort: String,
    pub elevate_provider_order: Vec<String>,
    #[serde(default = "default_clean_fallback_model")]
    pub fallback_model: String,
    #[serde(default = "default_elevate_effort")]
    pub fallback_reasoning_effort: String,
    #[serde(default = "default_elevate_providers")]
    pub fallback_provider_order: Vec<String>,
    /// Base allowance per attempt. The runtime adds a length-dependent budget.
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
            timeout_ms: 12_000,
            fallback_openrouter: true,
            fallback_local: true,
        }
    }
}

impl Default for PostProcessingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            provider: PostProcProvider::Openrouter,
            include_window_context: false,
            model: "openai/gpt-6.1-terra".to_owned(),
            mode: PostProcMode::Clean,
            clean_selection: String::new(),
            elevate_selection: String::new(),
            reasoning_effort: "none".to_owned(),
            provider_order: Vec::new(),
            elevate_model: "thinkingmachines/inkling-2-small".to_owned(),
            elevate_reasoning_effort: "minimal".to_owned(),
            elevate_provider_order: default_elevate_providers(),
            fallback_model: default_clean_fallback_model(),
            fallback_reasoning_effort: default_elevate_effort(),
            fallback_provider_order: default_elevate_providers(),
            timeout_ms: 12_000,
            min_words: 3,
            prompt_override: String::new(),
        }
    }
}

impl PostProcessingConfig {
    /// Preserve each model's provider order and effort when the person switches
    /// models independently of the editing style.
    fn routes(&self) -> [(&str, &str, &[String]); 3] {
        let clean = (
            self.model.trim(),
            self.reasoning_effort.trim(),
            self.provider_order.as_slice(),
        );
        let elevate = (
            self.elevate_model.trim(),
            self.elevate_reasoning_effort.trim(),
            self.elevate_provider_order.as_slice(),
        );
        let backup = (
            self.fallback_model.trim(),
            self.fallback_reasoning_effort.trim(),
            self.fallback_provider_order.as_slice(),
        );
        if self.mode == PostProcMode::Elevate && !elevate.0.is_empty() {
            [elevate, clean, backup]
        } else {
            [clean, elevate, backup]
        }
    }

    pub fn model_choices(&self) -> Vec<&str> {
        let mut choices = Vec::new();
        for name in self
            .routes()
            .map(|r| r.0)
            .into_iter()
            .chain([self.clean_selection.trim(), self.elevate_selection.trim()])
        {
            if !name.is_empty() && !choices.contains(&name) {
                choices.push(name);
            }
        }
        choices
    }

    pub fn effective_target(&self) -> (&str, &str, &[String]) {
        let choice = match self.mode {
            PostProcMode::Clean => self.clean_selection.trim(),
            PostProcMode::Elevate => self.elevate_selection.trim(),
            PostProcMode::Raw => "",
        };
        let routes = self.routes();
        if choice.is_empty() {
            return routes[0];
        }
        // Discovered models must not inherit another model's routing hints,
        // provider restrictions or reasoning controls.
        routes
            .into_iter()
            .find(|r| r.0 == choice)
            .unwrap_or((choice, "", &[]))
    }

    pub fn effective_fallback_target(&self) -> Option<(&str, &str, &[String])> {
        let primary = self.effective_target().0;
        if catalog::cleanup_provider(primary) == Provider::Gemini {
            // The existing backup routes belong to OpenRouter. Switching to
            // direct Gemini grants no permission to share the input with it.
            return None;
        }
        let routes = self.routes();
        // If the backup became primary, the displaced model is available.
        // Without a selection retain the existing fallback → Clean ordering.
        let original = routes[0];
        let clean = (
            self.model.trim(),
            self.reasoning_effort.trim(),
            self.provider_order.as_slice(),
        );
        [routes[2], original, clean].into_iter().find(|candidate| {
            !candidate.0.is_empty()
                && candidate.0 != primary
                && catalog::cleanup_provider(candidate.0) == Provider::OpenRouter
        })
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
            Err(_) => {
                tracing::warn!("Invalid Cantrip config. Check config.toml.");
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
        crate::durable::write_private(path, render_default_toml(&Self::default())?.as_bytes())?;
        Ok(true)
    }

    /// Returns deduplicated vocabulary terms, capped at Gemini's 1,000-term limit.
    pub fn deduplicated_vocabulary(&self) -> Vec<String> {
        deduplicate_terms(self.vocabulary.terms.iter().map(String::as_str))
    }

    /// Returns `config.toml` vocabulary merged with any user-added entries in
    /// Cantrip's UI Vocabulary sheet (`app_settings::load()`), capped at 1,000 terms.
    pub fn effective_vocabulary(&self) -> Vec<String> {
        #[cfg(not(test))]
        if let Ok(settings) = crate::app_settings::AppSettings::load() {
            return deduplicate_terms(
                self.vocabulary
                    .terms
                    .iter()
                    .map(String::as_str)
                    .chain(settings.vocabulary.iter().map(|entry| entry.term.as_str())),
            );
        }
        self.deduplicated_vocabulary()
    }

    /// Cached reader for Rune's 60fps UI loop: checks disk at most once per 500 ms.
    pub fn load_cached_for_ui() -> Self {
        load_cached_ui_impl()
    }
}

struct UiConfigCache {
    last_checked: Instant,
    path: PathBuf,
    mtime: Option<SystemTime>,
    config: Config,
}

static UI_CONFIG_CACHE: OnceLock<Mutex<Option<UiConfigCache>>> = OnceLock::new();

fn inactive_config() -> Config {
    // No explicit valid configuration means no runtime hook. Do not
    // advertise enabled cloud cleanup in that state.
    let mut cfg = Config::default();
    cfg.post_processing.enabled = false;
    cfg
}

fn load_cached_ui_impl() -> Config {
    let Some(path) = Config::path() else {
        return inactive_config();
    };
    let mutex = UI_CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if let Some(cached) = guard.as_mut()
        && cached.path == path
        && now.duration_since(cached.last_checked) < Duration::from_millis(500)
    {
        return cached.config.clone();
    }
    let mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
    if let Some(cached) = guard.as_mut()
        && cached.path == path
        && mtime.is_some()
        && cached.mtime == mtime
    {
        cached.last_checked = now;
        return cached.config.clone();
    }
    let config = if path.exists() {
        Config::load_from(&path).unwrap_or_else(|_| {
            let mut cfg = inactive_config();
            cfg.recording.keep_audio = false;
            cfg
        })
    } else {
        inactive_config()
    };
    *guard = Some(UiConfigCache {
        last_checked: now,
        path,
        mtime,
        config: config.clone(),
    });
    config
}

fn update_ui_cache(path: &Path, config: Config) {
    let mutex = UI_CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
    *guard = Some(UiConfigCache {
        last_checked: Instant::now(),
        path: path.to_path_buf(),
        mtime,
        config,
    });
}

/// Updates `[post_processing].mode` inside `path` in-place while preserving
/// existing comments, sections, and custom keys, then atomically renames it.
pub fn set_postproc_mode(path: &Path, mode: PostProcMode) -> Result<Config> {
    let mode_str = match mode {
        PostProcMode::Clean => "clean",
        PostProcMode::Elevate => "elevate",
        PostProcMode::Raw => "raw",
    };
    let mode_literal = format!("\"{mode_str}\"");
    mutate_toml_file(
        path,
        |cfg| cfg.post_processing.mode = mode,
        "post_processing",
        &[("mode", &mode_literal)],
    )
}

/// Change only the active style's preference, keeping both configured
/// primary profiles, the fallback and their provider-specific settings.
pub fn set_postproc_model(path: &Path, mode: PostProcMode, model: &str) -> Result<Config> {
    let raw = fs::read_to_string(path)?;
    let mut config: Config = toml::from_str(&raw)?;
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
    save_model(path, &raw, config, "post_processing", key, selected)
}

/// Desktop provider choice stays in settings.json. Keep the other provider's
/// speech model, optional fallback, and CLI provider preference intact.
pub(crate) fn set_speech_model(path: &Path, model: &catalog::Model) -> Result<Config> {
    if !catalog::valid_id(model.provider, &model.id) {
        color_eyre::eyre::bail!("Invalid speech model");
    }
    let raw = match fs::read_to_string(path) {
        Ok(raw) => Some(raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let mut config = if let Some(raw) = &raw {
        toml::from_str::<Config>(raw)?
    } else {
        // A speech-only choice must not opt anyone into sending text to a
        // second service. The person can enable cleanup separately.
        let mut config = Config::default();
        config.post_processing.mode = PostProcMode::Raw;
        config
    };
    let key = match model.provider {
        Provider::Gemini => {
            config.transcription.model.clone_from(&model.id);
            "model"
        }
        Provider::OpenRouter => {
            config.transcription.openrouter_model.clone_from(&model.id);
            "openrouter_model"
        }
    };
    if let Some(raw) = raw {
        return save_model(path, &raw, config, "transcription", key, &model.id);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    if path.try_exists()? {
        color_eyre::eyre::bail!("Speech settings changed. Choose the model again.");
    }
    crate::durable::write_private(path, render_default_toml(&config)?.as_bytes())?;
    update_ui_cache(path, config.clone());
    Ok(config)
}

fn save_model(
    path: &Path,
    raw: &str,
    config: Config,
    section: &str,
    key: &str,
    value: &str,
) -> Result<Config> {
    let literal = toml::Value::String(value.to_owned()).to_string();
    let updated = upsert_toml_key(raw, section, key, &literal);
    // A multi-line prompt can contain text that resembles a TOML assignment.
    // Validate the complete result before replacing anything on disk.
    if toml::from_str::<Config>(&updated)? != config || fs::read_to_string(path)? != raw {
        color_eyre::eyre::bail!("Cannot safely update the model. Check config.toml.");
    }
    crate::durable::write_private(path, updated.as_bytes())?;
    update_ui_cache(path, config.clone());
    Ok(config)
}

/// The extra cloud route remains optional. Local recovery always runs last.
pub fn set_transcription_fallback(path: &Path, fallback_openrouter: bool) -> Result<Config> {
    let or_str = if fallback_openrouter { "true" } else { "false" };
    mutate_toml_file(
        path,
        |cfg| cfg.transcription.fallback_openrouter = fallback_openrouter,
        "transcription",
        &[("fallback_openrouter", or_str)],
    )
}

fn mutate_toml_file(
    path: &Path,
    init_default: impl FnOnce(&mut Config),
    section_name: &str,
    updates: &[(&str, &str)],
) -> Result<Config> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut cfg = Config::default();
        init_default(&mut cfg);
        let rendered = render_default_toml(&cfg)?;
        crate::durable::write_private(path, rendered.as_bytes())?;
        update_ui_cache(path, cfg.clone());
        return Ok(cfg);
    }

    let raw = fs::read_to_string(path)
        .wrap_err_with(|| format!("failed to read cantrip config at {}", path.display()))?;
    let mut updated = raw;
    for (key, value_literal) in updates {
        updated = upsert_toml_key(&updated, section_name, key, value_literal);
    }
    let parsed: Config = toml::from_str(&updated).wrap_err_with(|| {
        format!(
            "failed to validate updated cantrip config at {}",
            path.display()
        )
    })?;
    crate::durable::write_private(path, updated.as_bytes())?;
    update_ui_cache(path, parsed.clone());
    Ok(parsed)
}

fn upsert_toml_key(raw: &str, section_name: &str, key: &str, value_literal: &str) -> String {
    let trailing_nl = raw.ends_with('\n');
    let mut lines: Vec<String> = raw.lines().map(str::to_owned).collect();
    let mut section_header_idx: Option<usize> = None;
    let mut in_section = false;
    let mut replaced = false;

    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") && trimmed.ends_with(']') {
            let section = trimmed.trim_matches(['[', ']']).trim();
            in_section = section == section_name;
            if in_section && section_header_idx.is_none() {
                section_header_idx = Some(idx);
            }
            continue;
        }
        if in_section && is_key_assignment(trimmed, key) {
            *line = format!("{key} = {value_literal}");
            replaced = true;
            break;
        }
    }

    if !replaced {
        if let Some(header_idx) = section_header_idx {
            lines.insert(header_idx + 1, format!("{key} = {value_literal}"));
        } else {
            if !lines.is_empty() && !lines.last().is_some_and(|l| l.is_empty()) {
                lines.push(String::new());
            }
            lines.push(format!("[{section_name}]"));
            lines.push(format!("{key} = {value_literal}"));
        }
    }

    let mut out = lines.join("\n");
    if trailing_nl || !out.is_empty() {
        out.push('\n');
    }
    out
}

fn is_key_assignment(trimmed: &str, key: &str) -> bool {
    let Some(rest) = trimmed.strip_prefix(key) else {
        return false;
    };
    rest.trim_start().starts_with('=')
}

fn deduplicate_terms<'a>(terms: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for term in terms {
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

pub fn render_default_toml(config: &Config) -> Result<String> {
    // Omit the retired field from new configs and CLI output. Preserve the
    // value from old files in memory to verify checkpoints made before upgrade.
    let mut document = toml::Value::try_from(config)?;
    if let Some(table) = document
        .get_mut("transcription")
        .and_then(toml::Value::as_table_mut)
    {
        table.remove("fallback_local");
    }
    let body = toml::to_string_pretty(&document)?;
    Ok(format!(
        "# Cantrip configuration\n\
         # timeout_ms is the base for each attempt. Audio and text length add time.\n\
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
        assert!(parsed.transcription.fallback_openrouter);
        assert!(parsed.transcription.fallback_local);
        assert!(!toml_text.contains("fallback_local"));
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
        assert_eq!(
            cfg.post_processing.effective_fallback_target(),
            Some(("openai/gpt-6.1-terra", "none", &[][..]))
        );
        cfg.post_processing.mode = PostProcMode::Clean;
        assert_eq!(
            cfg.post_processing.effective_fallback_target(),
            Some((
                "thinkingmachines/inkling-2-small",
                "minimal",
                expected_providers.as_slice()
            ))
        );
    }

    #[test]
    fn set_transcription_fallback_updates_in_place() {
        let dir = std::env::temp_dir().join(format!("cantrip-cfg-fb-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let initial = "[transcription]\nprovider = \"gemini\"\nmodel = \"gemini-transcribe-1\"\n";
        fs::write(&path, initial).unwrap();

        let cfg = set_transcription_fallback(&path, false).unwrap();
        assert!(!cfg.transcription.fallback_openrouter);
        assert!(cfg.transcription.fallback_local);

        let cfg2 = set_transcription_fallback(&path, true).unwrap();
        assert!(cfg2.transcription.fallback_openrouter);
        assert!(cfg2.transcription.fallback_local);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vocabulary_deduplicates_case_insensitively_and_caps_at_1000() {
        let mut cfg = Config::default();
        cfg.vocabulary.terms = (0..1200).map(|i| format!("Term{i}")).collect();
        cfg.vocabulary.terms.push("term0".to_owned());
        let deduped = cfg.deduplicated_vocabulary();
        assert_eq!(deduped.len(), MAX_GEMINI_VOCAB_TERMS);
    }

    #[test]
    fn discovered_models_round_trip_without_sharing_or_changing_the_other_profile() {
        let path =
            std::env::temp_dir().join(format!("cantrip-catalog-{}.toml", std::process::id()));
        let speech = catalog::Model {
            provider: Provider::Gemini,
            id: "gemini-3-flash".into(),
            name: "Test".into(),
        };
        let cfg = set_speech_model(&path, &speech).unwrap();
        assert_eq!(cfg.post_processing.mode, PostProcMode::Raw);
        assert_eq!(cfg.transcription.model, speech.id);
        set_transcription_fallback(&path, false).unwrap();
        let second = catalog::Model {
            provider: Provider::OpenRouter,
            id: "test/audio".into(),
            name: "Audio".into(),
        };
        let cfg = set_speech_model(&path, &second).unwrap();
        assert!(!cfg.transcription.fallback_openrouter);
        assert_eq!(cfg.transcription.openrouter_model, second.id);
        assert_eq!(cfg.transcription.model, speech.id);

        set_postproc_mode(&path, PostProcMode::Clean).unwrap();
        let direct = speech.selection();
        set_postproc_model(&path, PostProcMode::Clean, &direct).unwrap();
        let cfg = Config::load_from(&path).unwrap();
        assert_eq!(
            cfg.post_processing.effective_target(),
            (direct.as_str(), "", &[][..])
        );
        assert!(cfg.post_processing.effective_fallback_target().is_none());
        set_postproc_mode(&path, PostProcMode::Elevate).unwrap();
        let cfg = set_postproc_model(&path, PostProcMode::Elevate, "test/editor:free").unwrap();
        assert_eq!(
            cfg.post_processing.effective_target(),
            ("test/editor:free", "", &[][..])
        );
        assert!(cfg.post_processing.effective_fallback_target().is_some());
        assert_eq!(cfg.post_processing.clean_selection, direct);
        assert!(set_postproc_model(&path, PostProcMode::Elevate, "gemini:invalid/path").is_err());
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn choosing_cleanup_model_preserves_profiles_and_rotates_the_backup() {
        let path = std::env::temp_dir().join(format!("cantrip-model-{}.toml", std::process::id()));
        let input = r#"[post_processing]
# Keep custom routes
model = "one/primary"
elevate_model = "two/alternate"
fallback_model = "three/backup"
fallback_provider_order = ["third"]
unknown_key = true
"#;
        fs::write(&path, input).unwrap();
        let pp = set_postproc_model(&path, PostProcMode::Clean, "three/backup")
            .unwrap()
            .post_processing;
        assert_eq!(pp.effective_target().0, "three/backup");
        assert_eq!(pp.effective_target().2, &["third"]);
        assert_eq!(pp.effective_fallback_target().unwrap().0, "one/primary");
        let cfg = set_postproc_mode(&path, PostProcMode::Elevate).unwrap();
        assert_eq!(cfg.post_processing.effective_target().0, "two/alternate");
        let before = fs::read_to_string(&path).unwrap();
        assert!(before.contains("# Keep custom routes"));
        assert!(before.contains("unknown_key = true"));
        assert!(set_postproc_model(&path, PostProcMode::Clean, "three/backup").is_err());
        assert!(set_postproc_model(&path, PostProcMode::Elevate, "invalid id").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), before);

        let custom = r#"[post_processing]
prompt_override = """
clean_selection = "part of the prompt"
"""
"#;
        fs::write(&path, custom).unwrap();
        assert!(
            set_postproc_model(
                &path,
                PostProcMode::Clean,
                "thinkingmachines/inkling-2-small"
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), custom);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn set_postproc_mode_updates_in_place_and_preserves_comments_and_sections() {
        let dir = std::env::temp_dir().join(format!("cantrip-cfg-mode-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let initial = "\
# Leading comment to preserve
[transcription]
provider = \"gemini\"
model = \"gemini-transcribe-1\"

[post_processing]
enabled = true
model = \"openai/gpt-6.1-terra\"
mode = \"clean\"

[vocabulary]
terms = [\"Cantrip\"]

[recording]
keep_audio = true
";
        fs::write(&path, initial).unwrap();

        let cfg = set_postproc_mode(&path, PostProcMode::Elevate).unwrap();
        assert_eq!(cfg.post_processing.mode, PostProcMode::Elevate);
        let after_elev = fs::read_to_string(&path).unwrap();
        assert!(after_elev.contains("# Leading comment to preserve"));
        assert!(after_elev.contains("mode = \"elevate\""));
        assert!(after_elev.contains("[recording]"));

        let cfg_raw = set_postproc_mode(&path, PostProcMode::Raw).unwrap();
        assert_eq!(cfg_raw.post_processing.mode, PostProcMode::Raw);

        let cfg_clean = set_postproc_mode(&path, PostProcMode::Clean).unwrap();
        assert_eq!(cfg_clean.post_processing.mode, PostProcMode::Clean);
        assert_eq!(cfg_clean.vocabulary.terms, vec!["Cantrip"]);

        let _ = fs::remove_dir_all(&dir);
    }
}
