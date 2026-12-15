//! Speech and dictation editing permissions are upper bounds. A provider preference never grants
//! permission, and blocking a stage must not erase its model choices.
use std::fs;
use std::path::Path;

use color_eyre::eyre::{Result, bail, ensure, eyre};
use serde::{Deserialize, Serialize};

use super::{Config, render_default_toml, update_ui_cache};

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum CloudAccess {
    /// Both stages run on this device.
    Local,
    /// Only the editing stage may use the cloud.
    Text,
    /// Only speech recognition, including meetings, may use the cloud.
    Audio,
    /// Both stages may use configured cloud models.
    Both,
}

impl CloudAccess {
    pub fn from_permissions(audio: bool, text: bool) -> Self {
        match (audio, text) {
            (false, false) => Self::Local,
            (false, true) => Self::Text,
            (true, false) => Self::Audio,
            (true, true) => Self::Both,
        }
    }

    pub fn audio(self) -> bool {
        matches!(self, Self::Both | Self::Audio)
    }

    pub fn text(self) -> bool {
        matches!(self, Self::Both | Self::Text)
    }

    fn key(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Text => "text",
            Self::Audio => "audio",
            Self::Both => "both",
        }
    }
}

impl Config {
    // Old files have no such field. Keep their provider and mode semantics.
    // Every new file explicitly records a permission, even for local use.
    pub(super) fn fresh() -> Self {
        Self {
            cloud_access: Some(CloudAccess::Local),
            ..Self::default()
        }
    }

    /// A permissions or speech preference is independent of the decision
    /// to edit. Preserve the Raw behavior of a desktop with no config file.
    pub(super) fn without_editor() -> Self {
        let mut config = Self::fresh();
        config.post_processing.mode = super::PostProcMode::Raw;
        config
    }

    pub fn allows_cloud_audio(&self) -> bool {
        self.cloud_access.is_none_or(CloudAccess::audio)
    }

    pub fn allows_cloud_text(&self) -> bool {
        self.cloud_access.is_none_or(CloudAccess::text)
    }

    /// A long take can outlive a permission change. Check again before
    /// starting each cloud request, including a provider retry. This can
    /// narrow an existing job's route, never grant it a new one.
    pub(crate) fn current_cloud_access() -> CloudAccess {
        if crate::cantrip::offline::forced() {
            return CloudAccess::Local;
        }
        Self::load_for_runtime_hook().map_or(CloudAccess::Local, |cfg| {
            cfg.cloud_access.unwrap_or(CloudAccess::Both)
        })
    }
}

#[cfg(test)]
fn set_cloud_access(path: &Path, access: CloudAccess) -> Result<Config> {
    Ok(update(path, Some(access), false)?.0)
}

/// The desktop may still be displaying an earlier snapshot after an agent
/// revoked the other permission. Only change the switch the person touched.
pub fn set_cloud_permission(path: &Path, audio: bool, allowed: bool) -> Result<Config> {
    let (config, _) = edit(path, false, |current| {
        Some(if audio {
            CloudAccess::from_permissions(allowed, current.allows_cloud_text())
        } else {
            CloudAccess::from_permissions(current.allows_cloud_audio(), allowed)
        })
    })?;
    Ok(config)
}

pub(super) fn read(path: &Path) -> Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(raw) => Ok(Some(raw)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => bail!("Cannot read Cantrip config.toml."),
    }
}

/// Validate the same bytes for preview and save. Replace only the parsed
/// value span, even with quoted keys, inline comments or multiline prompts.
fn update(path: &Path, choice: Option<CloudAccess>, preview: bool) -> Result<(Config, bool)> {
    edit(path, preview, |_| choice)
}

fn edit(
    path: &Path,
    preview: bool,
    choose: impl FnOnce(&Config) -> Option<CloudAccess>,
) -> Result<(Config, bool)> {
    #[derive(Deserialize)]
    struct AccessSpan {
        cloud_access: Option<toml::Spanned<CloudAccess>>,
    }
    let invalid = |_| {
        eyre!(
            "Check the Cantrip configuration and top-level cloud_access field. No settings changed."
        )
    };
    let raw = read(path)?;
    let mut config = match &raw {
        Some(source) => Config::parse(source).map_err(invalid)?,
        None => Config::without_editor(),
    };
    let Some(choice) = choose(&config) else {
        return Ok((config, false));
    };
    if raw.is_some() && config.cloud_access == Some(choice) {
        if !preview {
            update_ui_cache(path, config.clone());
        }
        return Ok((config, false));
    }
    config.cloud_access = Some(choice);
    let updated = if let Some(source) = &raw {
        let fields = toml::from_str::<AccessSpan>(source).map_err(invalid)?;
        let literal = format!("\"{}\"", choice.key());
        if let Some(field) = fields.cloud_access {
            let mut updated = source.clone();
            updated.replace_range(field.span(), &literal);
            updated
        } else {
            format!("cloud_access = {literal}\n{source}")
        }
    } else {
        render_default_toml(&config)?
    };
    ensure!(
        Config::parse(&updated).map_err(invalid)? == config,
        "Cannot safely update Cantrip config.toml."
    );
    if !preview {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        ensure!(read(path)? == raw, "Settings changed. Try again.");
        crate::durable::write_private(path, updated.as_bytes())?;
        update_ui_cache(path, config.clone());
    }
    Ok((config, true))
}

pub(in crate::cantrip) fn command(
    choice: Option<CloudAccess>,
    dry_run: bool,
    json: bool,
) -> Result<()> {
    let path = Config::path().ok_or_else(|| eyre!("Cantrip config path unavailable."))?;
    let (config, changed) = update(&path, choice, dry_run)?;
    let access = config.cloud_access.unwrap_or(CloudAccess::Both);
    let offline = crate::cantrip::offline::forced();
    if json {
        println!(
            "{}",
            serde_json::json!({
                "version": 1,
                "access": access,
                "legacy": config.cloud_access.is_none(),
                "audio_allowed": access.audio() && !offline,
                "text_allowed": access.text() && !offline,
                "offline": offline,
                "changed": changed && !dry_run,
                "would_change": changed,
                "dry_run": dry_run,
            })
        );
    } else {
        let label = match (choice, dry_run, changed) {
            (None, _, _) => "Cloud permission",
            (_, true, true) => "Would set cloud permission to",
            (_, false, true) => "Set cloud permission to",
            (_, _, false) => "Unchanged cloud permission",
        };
        println!("{label}: {}", access.key());
        if config.cloud_access.is_none() {
            println!("Legacy profile. Existing model settings determine use.");
        }
        if offline {
            println!("CANTRIP_OFFLINE=1 disables both cloud steps for this process.");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cantrip::config::{PostProcMode, read_for_ui, set_postproc_mode};
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("cantrip-access-{name}-{}", std::process::id()))
    }

    #[test]
    fn access_preview_and_reapply_do_not_create_or_rewrite_files() {
        let root = dir("preview");
        let path = root.join("config.toml");
        let (fresh, changed) = update(&path, None, false).unwrap();
        assert_eq!(fresh.cloud_access, Some(CloudAccess::Local));
        assert!(!changed);
        for (choice, audio, text) in [
            (CloudAccess::Audio, true, false),
            (CloudAccess::Text, false, true),
            (CloudAccess::Both, true, true),
            (CloudAccess::Local, false, false),
        ] {
            let (preview, changed) = update(&path, Some(choice), true).unwrap();
            assert!(changed);
            assert!(!root.exists());
            assert_eq!(CloudAccess::from_permissions(audio, text), choice);
            assert_eq!(preview.allows_cloud_audio(), audio);
            assert_eq!(preview.allows_cloud_text(), text);
        }
        let expected = set_cloud_access(&path, CloudAccess::Text).unwrap();
        assert_eq!(
            expected.post_processing.mode,
            super::super::PostProcMode::Raw
        );
        assert_eq!(Config::load_from(&path).unwrap(), expected);
        assert_eq!(
            update(&path, Some(CloudAccess::Text), false).unwrap(),
            (expected, false)
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn access_changes_preserve_legacy_preferences_comments_and_prompt_literals() {
        let root = dir("preserve");
        let path = root.join("config.toml");
        fs::create_dir_all(&root).unwrap();
        let original = r#"# Hand-written
[post_processing]
mode = "elevate"
prompt_override = '''
cloud_access = "local"
'''
[recording]
keep_audio = false
[unrelated]
other = true
"#;
        fs::write(&path, original).unwrap();
        let original_cfg = Config::load_from(&path).unwrap();
        assert!(original_cfg.allows_cloud_audio() && original_cfg.allows_cloud_text());
        let mut result = set_cloud_access(&path, CloudAccess::Audio).unwrap();
        assert_eq!(result.cloud_access.take(), Some(CloudAccess::Audio));
        assert_eq!(result, original_cfg);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("cloud_access = \"audio\"\n{original}")
        );
        fs::write(
            &path,
            format!("'cloud_access' = 'audio' # keep\n{original}"),
        )
        .unwrap();
        set_cloud_access(&path, CloudAccess::Local).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            format!("'cloud_access' = \"local\" # keep\n{original}")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn desktop_switch_preserves_concurrent_revocations_and_restores_only_chosen_routes() {
        use CloudAccess::*;
        let root = dir("switch");
        let path = root.join("config.toml");
        let initial = set_cloud_permission(&path, true, true).unwrap();
        assert_eq!(initial.cloud_access, Some(Audio));
        // An agent revokes audio between the desktop rendering and a click.
        let mut revoked = initial.clone();
        revoked.cloud_access = Some(Local);
        fs::write(&path, render_default_toml(&revoked).unwrap()).unwrap();
        for (audio, allowed, expected) in [
            (false, true, Text),
            (true, true, Both),
            (false, false, Audio),
            (true, false, Local),
            (true, true, Audio),
        ] {
            let saved = set_cloud_permission(&path, audio, allowed).unwrap();
            assert_eq!(saved.cloud_access, Some(expected));
            assert_eq!(Config::load_from(&path).unwrap(), saved);
            assert_eq!(saved.transcription, initial.transcription);
            assert_eq!(saved.post_processing, initial.post_processing);
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unreadable_configuration_is_never_overwritten_or_reported_ready() {
        let root = dir("error");
        let path = root.join("config.toml");
        fs::create_dir_all(&root).unwrap();
        let (missing, error) = read_for_ui(&path);
        assert!(!error && missing.recording.keep_audio);
        assert!(!missing.allows_cloud_audio() && !missing.allows_cloud_text());
        let malformed = "cloud_access = 'unknown'\n";
        fs::write(&path, malformed).unwrap();
        let (invalid, error) = read_for_ui(&path);
        assert!(error && !invalid.recording.keep_audio);
        assert!(!invalid.allows_cloud_audio() && !invalid.allows_cloud_text());
        assert!(set_cloud_access(&path, CloudAccess::Both).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), malformed);
        for section in [
            "transcription",
            "post_processing",
            "recording",
            "vocabulary",
        ] {
            let misplaced = format!("cloud_access = 'both'\n[{section}]\ncloud_access = 'local'\n");
            fs::write(&path, &misplaced).unwrap();
            assert!(Config::load_from(&path).is_err());
            assert!(set_cloud_permission(&path, true, true).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), misplaced);
        }
        let invalid_mode = "cloud_access = 'local'\n[post_processing]\nmode = 'typo'\n";
        fs::write(&path, invalid_mode).unwrap();
        assert!(set_postproc_mode(&path, PostProcMode::Clean).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), invalid_mode);
        fs::remove_file(&path).unwrap();
        let cfg = set_postproc_mode(&path, PostProcMode::Elevate).unwrap();
        assert_eq!(cfg.cloud_access, Some(CloudAccess::Local));
        fs::remove_dir_all(root).unwrap();
    }
}
