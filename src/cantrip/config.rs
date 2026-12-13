//! Single declarative configuration for Cantrip (`~/.config/cantrip/config.toml`).
//!
//! Consolidates speech provider, model, post-processing, personal vocabulary,
//! deterministic replacements, and recording defaults into one
//! human-editable TOML file without touching stock Hex's `settings.json`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use color_eyre::eyre::{Result, WrapErr};
use serde::{Deserialize, Serialize};

use super::catalog::{self, Provider};

mod access;
mod model;
pub(super) use access::command as access_command;
pub use access::{CloudAccess, set_cloud_permission};
pub(super) use model::command as model_command;
pub(crate) use model::set_speech_model;
pub use model::{ModelSlot, set_postproc_model};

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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cloud_access: Option<CloudAccess>,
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

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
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
            return Ok(Self::fresh());
        };
        Self::load_or_fresh(&path)
    }

    fn load_or_fresh(path: &Path) -> Result<Self> {
        if !path.try_exists()? {
            return Ok(Self::fresh());
        }
        Self::load_from(path)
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
        Self::parse(&raw)
            .wrap_err_with(|| format!("invalid TOML in cantrip config at {}", path.display()))
    }

    // Appending a permission below a section header would silently leave
    // the old permission active. Reject this on every read and write path.
    fn parse(raw: &str) -> Result<Self, toml::de::Error> {
        let document = toml::from_str::<toml::Table>(raw)?;
        for section in [
            "transcription",
            "post_processing",
            "recording",
            "vocabulary",
        ] {
            if document
                .get(section)
                .and_then(toml::Value::as_table)
                .is_some_and(|table| table.contains_key("cloud_access"))
            {
                return Err(serde::de::Error::custom(
                    "Place cloud_access before the first section of config.toml.",
                ));
            }
        }
        toml::Value::Table(document).try_into()
    }

    /// Writes a documented default `config.toml` if the target file does not exist.
    pub fn ensure_default_at(path: &Path) -> Result<bool> {
        if path.try_exists()? {
            return Ok(false);
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        crate::durable::write_private(path, render_default_toml(&Self::fresh())?.as_bytes())?;
        Ok(true)
    }

    /// Returns deduplicated vocabulary terms, capped at Gemini's 1,000-term limit.
    pub fn deduplicated_vocabulary(&self) -> Vec<String> {
        deduplicate_terms(self.vocabulary.terms.iter().map(String::as_str))
    }

    /// Returns `config.toml` vocabulary merged with any user-added entries in
    /// Cantrip's UI Vocabulary sheet (`app_settings::read()`), capped at 1,000 terms.
    pub fn effective_vocabulary(&self) -> Vec<String> {
        #[cfg(not(test))]
        if let Ok(settings) = crate::app_settings::AppSettings::read() {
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
        cached(|config, _| config.clone())
    }

    pub fn cached_error() -> bool {
        cached(|_, error| error)
    }
}

struct UiConfigCache {
    last_checked: Instant,
    path: PathBuf,
    error: bool,
    config: Config,
}

static UI_CONFIG_CACHE: OnceLock<Mutex<Option<UiConfigCache>>> = OnceLock::new();

fn inactive_config() -> Config {
    let mut cfg = Config::fresh();
    cfg.post_processing.enabled = false;
    cfg
}

fn read_for_ui(path: &Path) -> (Config, bool) {
    if matches!(path.try_exists(), Ok(false)) {
        return (inactive_config(), false);
    }
    if let Ok(config) = Config::load_from(path) {
        return (config, false);
    }
    // Unknown retention is not permission to record permanently.
    let mut cfg = inactive_config();
    cfg.recording.keep_audio = false;
    (cfg, true)
}

fn cached<T>(read: impl FnOnce(&Config, bool) -> T) -> T {
    let Some(path) = Config::path() else {
        let mut config = inactive_config();
        config.recording.keep_audio = false;
        return read(&config, true);
    };
    let mutex = UI_CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    if let Some(cached) = guard.as_ref()
        && cached.path == path
        && now.duration_since(cached.last_checked) < Duration::from_millis(500)
    {
        return read(&cached.config, cached.error);
    }
    // A chmod changes readability without changing mtime. Retry a failed read
    // at the same bounded cadence so fixing permissions also clears the error.
    let (config, error) = read_for_ui(&path);
    let value = read(&config, error);
    *guard = Some(UiConfigCache {
        last_checked: now,
        path,
        error,
        config,
    });
    value
}

fn update_ui_cache(path: &Path, config: Config) {
    let mutex = UI_CONFIG_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(UiConfigCache {
        last_checked: Instant::now(),
        path: path.to_path_buf(),
        error: false,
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
    apply: impl FnOnce(&mut Config),
    section_name: &str,
    updates: &[(&str, &str)],
) -> Result<Config> {
    if !path.try_exists()? {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut cfg = Config::fresh();
        apply(&mut cfg);
        let rendered = render_default_toml(&cfg)?;
        if path.try_exists()? {
            color_eyre::eyre::bail!("Settings changed. Try again.");
        }
        crate::durable::write_private(path, rendered.as_bytes())?;
        update_ui_cache(path, cfg.clone());
        return Ok(cfg);
    }

    let raw = fs::read_to_string(path)
        .wrap_err_with(|| format!("failed to read cantrip config at {}", path.display()))?;
    let mut expected = Config::parse(&raw)?;
    apply(&mut expected);
    let mut updated = raw.clone();
    for (key, value_literal) in updates {
        updated = upsert_toml_key(&updated, section_name, key, value_literal);
    }
    let parsed = Config::parse(&updated).wrap_err_with(|| {
        format!(
            "failed to validate updated cantrip config at {}",
            path.display()
        )
    })?;
    if parsed != expected || fs::read_to_string(path)? != raw {
        color_eyre::eyre::bail!("Cannot safely update Cantrip config.toml.");
    }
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
    unique_terms(terms).take(MAX_GEMINI_VOCAB_TERMS).collect()
}

pub(super) fn unique_terms<'a>(
    terms: impl IntoIterator<Item = &'a str>,
) -> impl Iterator<Item = String> {
    let mut seen = HashSet::new();
    terms
        .into_iter()
        .map(str::trim)
        .filter(move |term| !term.is_empty() && seen.insert(term.to_lowercase()))
        .map(str::to_owned)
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
    fn new_and_missing_vocabulary_fields_start_empty() {
        let empty = VocabularyConfig::default();
        assert!(empty.terms.is_empty());
        assert!(empty.replacements.is_empty());
        let fresh = render_default_toml(&Config::fresh()).unwrap();
        for source in [
            fresh.as_str(),
            "",
            "[recording]\nkeep_audio = false",
            "[vocabulary]",
        ] {
            assert_eq!(Config::parse(source).unwrap().vocabulary, empty);
        }
    }

    #[test]
    fn explicit_terms_and_replacements_are_kept_independently() {
        let terms = "terms = ['Red Kite', 'SunVale']";
        let replacements = "replacements = [{ from = 'sun vale', to = 'SunVale' }]";
        for (source, has_terms, has_replacements) in [
            (terms.to_owned(), true, false),
            (replacements.to_owned(), false, true),
            (format!("{terms}\n{replacements}"), true, true),
        ] {
            let config = Config::parse(&format!("[vocabulary]\n{source}")).unwrap();
            let vocabulary = &config.vocabulary;
            if has_terms {
                assert_eq!(vocabulary.terms, ["Red Kite", "SunVale"]);
            } else {
                assert!(vocabulary.terms.is_empty());
            }
            if has_replacements {
                assert_eq!(
                    vocabulary.replacements,
                    [ReplacementRule {
                        from: "sun vale".to_owned(),
                        to: "SunVale".to_owned(),
                    }]
                );
            } else {
                assert!(vocabulary.replacements.is_empty());
            }
            let rendered = render_default_toml(&config).unwrap();
            assert_eq!(Config::parse(&rendered).unwrap(), config);
        }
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
        assert_eq!(cfg.cloud_access, Some(CloudAccess::Local));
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
        assert_eq!(cfg.cloud_access, Some(CloudAccess::Local));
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
