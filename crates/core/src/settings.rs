//! Persisted engine, placement and dictation preferences. Keys stay in the OS secret store.

use crate::shortcut::Chord;
use crate::speech::Mode;
use crate::vocabulary;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

pub const LOCAL_MODEL: &str = "parakeet-tdt-0.6b-v3-int8";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudPosition {
    #[default]
    TopCenter,
    BottomCenter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranscriptionProvider {
    #[default]
    Auto,
    Local,
    Deepgram,
    OpenRouter,
    ElevenLabs,
}

impl TranscriptionProvider {
    pub fn cloud(self) -> Option<crate::speech::Provider> {
        use crate::speech::Provider;
        match self {
            Self::Deepgram => Some(Provider::Deepgram),
            Self::OpenRouter => Some(Provider::OpenRouter),
            Self::ElevenLabs => Some(Provider::ElevenLabs),
            _ => None,
        }
    }
    pub fn model(self) -> &'static str {
        self.cloud().map_or(LOCAL_MODEL, |p| p.model())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub transcription_provider: TranscriptionProvider,
    pub transcription_model: String,
    pub post_processing_model: String,
    pub hud_position: HudPosition,

    /// Settings (1): the one global shortcut.
    pub shortcut: Chord,
    /// Settings (2): `None` = system default input.
    pub microphone: Option<String>,
    /// Settings (4): one flat list of canonical spellings.
    pub vocabulary: Vec<String>,
    /// Settings (5): `None` = default (a Supercortex `captures/voice`).
    pub meeting_folder: Option<PathBuf>,
    /// Settings (6). Mirrors the OS login item; the OS is the authority.
    pub open_at_login: bool,
    /// Popover (3).
    pub mode: Mode,
    /// Popover (4).
    pub post_processing: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            transcription_provider: Default::default(),
            transcription_model: LOCAL_MODEL.into(),
            post_processing_model: crate::speech::REWRITE_MODEL.into(),
            hud_position: Default::default(),
            shortcut: Chord::platform_default(),
            microphone: None,
            vocabulary: vocabulary::seed(),
            meeting_folder: None,
            open_at_login: false,
            mode: Mode::Clean,
            post_processing: true,
        }
    }
}

impl Settings {
    /// Load from `path`; a missing file gives defaults. A corrupt file is an
    /// error (never silently reset the user's choices).
    pub fn load(path: &Path) -> io::Result<Settings> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e),
        }
    }

    /// Durably replace the settings file (write, fsync, rename, fsync dir).
    /// Durably replace the settings file, creating its folder (owner-only)
    /// on first save: a fresh install has none.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            if !dir.is_dir() {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(dir)?;
            }
        }
        let bytes = serde_json::to_vec_pretty(self).expect("settings serialize");
        crate::staging::durable_replace(path, &bytes)
    }

    /// The Meeting folder in effect: the chosen one, else the default
    /// Supercortex `captures/voice` under the home directory.
    pub fn effective_meeting_folder(&self, home: &Path) -> PathBuf {
        self.meeting_folder
            .clone()
            .unwrap_or_else(|| default_meeting_folder(home))
    }
}

/// Default Meeting folder: `~/supercortex/captures/voice` (a Supercortex
/// checkout's `captures/voice/`). Never created by Cantrip.
pub fn default_meeting_folder(home: &Path) -> PathBuf {
    home.join("supercortex").join("captures").join("voice")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// First save on a fresh install: the settings folder does not exist yet.
    #[test]
    fn first_save_creates_the_settings_folder_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("config/cantrip/v2/settings.json");
        let mut s = Settings::default();
        s.shortcut.key = "D".into();
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), s);
        let dir = std::fs::metadata(path.parent().unwrap()).unwrap();
        assert_eq!(dir.permissions().mode() & 0o777, 0o700);
    }

    #[test]
    fn defaults_seed_vocabulary_and_clean_with_post_processing() {
        let s = Settings::default();
        assert_eq!(s.vocabulary.len(), 14);
        assert_eq!(s.mode, Mode::Clean);
        assert!(s.post_processing);
        assert!(s.microphone.is_none());
    }

    #[test]
    fn round_trip_and_missing_file_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());
        let s = Settings {
            mode: Mode::Elevated,
            vocabulary: vec!["Scry".into()],
            ..Default::default()
        };
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).unwrap(), s);
    }

    #[test]
    fn legacy_settings_keep_existing_choices_and_gain_engine_defaults() {
        let old: Settings =
            serde_json::from_str(r#"{"mode":"Elevated","microphone":"usb-mic"}"#).unwrap();
        assert_eq!(old.mode, Mode::Elevated);
        assert_eq!(old.microphone.as_deref(), Some("usb-mic"));
        assert_eq!(old.transcription_provider, TranscriptionProvider::Auto);
        assert_eq!(old.transcription_model, LOCAL_MODEL);
        assert_eq!(old.hud_position, HudPosition::TopCenter);
        assert_eq!(old.post_processing_model, crate::speech::REWRITE_MODEL);
    }
    #[test]
    fn corrupt_file_is_an_error_not_a_reset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{not json").unwrap();
        assert!(Settings::load(&path).is_err());
    }
}
