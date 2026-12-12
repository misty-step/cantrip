//! The shortcuts a Linux backend reports, their stable portal ids, and the
//! dictation flavour each starts captures with.

use super::{HotkeyOptions, LinuxHotkey};
use crate::dictation::DictationFlavour;

/// A shortcut a backend reports pressed or released.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Shortcut {
    Dictation,
    PasteLast,
    TypedText,
    Capture,
    RawDictation,
    AudioDictation,
    CleanDictation,
    ElevateDictation,
    TerminalPaste,
    /// Labs › Second dictation shortcut.
    SecondDictation,
    /// Labs › Model switch shortcut.
    ModelSwitch,
    /// Labs › Meeting shortcut.
    Meeting,
}

// `HeldKeys` keeps one bit per shortcut.
const _: () = assert!(Shortcut::ALL.len() <= u16::BITS as usize);

impl Shortcut {
    /// Every shortcut, in declaration order: `index` is its place here.
    pub(super) const ALL: [Self; 12] = [
        Self::Dictation,
        Self::PasteLast,
        Self::TypedText,
        Self::Capture,
        Self::RawDictation,
        Self::AudioDictation,
        Self::CleanDictation,
        Self::ElevateDictation,
        Self::TerminalPaste,
        Self::SecondDictation,
        Self::ModelSwitch,
        Self::Meeting,
    ];

    pub(super) fn index(self) -> usize {
        self as usize
    }

    /// The dictation flavour a shortcut starts captures with; `None` for
    /// the shortcuts that start no dictation.
    pub(super) fn flavour(self) -> Option<DictationFlavour> {
        match self {
            Self::Dictation => Some(DictationFlavour::Normal),
            Self::RawDictation => Some(DictationFlavour::Raw),
            Self::AudioDictation => Some(DictationFlavour::Audio),
            Self::CleanDictation => Some(DictationFlavour::Clean),
            Self::ElevateDictation => Some(DictationFlavour::Elevate),
            Self::TerminalPaste => Some(DictationFlavour::TerminalPaste),
            Self::SecondDictation => Some(DictationFlavour::Second),
            Self::PasteLast
            | Self::TypedText
            | Self::Capture
            | Self::ModelSwitch
            | Self::Meeting => None,
        }
    }

    /// Every shortcut a listener registers for `binding` and `options`, in
    /// request order, beside the one it lives under.
    pub(super) fn requested<'a>(
        binding: &'a LinuxHotkey,
        options: &'a HotkeyOptions,
    ) -> [Option<(Self, &'a LinuxHotkey)>; Self::ALL.len()] {
        let key = |shortcut, key: &'a Option<LinuxHotkey>| key.as_ref().map(|key| (shortcut, key));
        [
            Some((Self::Dictation, binding)),
            key(Self::PasteLast, &options.paste_last),
            key(Self::Capture, &options.capture),
            key(Self::RawDictation, &options.raw_dictation),
            key(Self::AudioDictation, &options.audio_dictation),
            key(Self::CleanDictation, &options.clean_dictation),
            key(Self::ElevateDictation, &options.elevate_dictation),
            key(Self::TypedText, &options.typed_text),
            key(Self::TerminalPaste, &options.terminal_paste),
            key(Self::SecondDictation, &options.second_dictation),
            key(Self::ModelSwitch, &options.model_switch),
            key(Self::Meeting, &options.meeting),
        ]
    }

    /// The dictation shortcut that starts captures with `flavour`.
    pub(super) fn for_flavour(flavour: DictationFlavour) -> Self {
        match flavour {
            DictationFlavour::Normal => Self::Dictation,
            DictationFlavour::Raw => Self::RawDictation,
            DictationFlavour::Audio => Self::AudioDictation,
            DictationFlavour::Clean => Self::CleanDictation,
            DictationFlavour::Elevate => Self::ElevateDictation,
            DictationFlavour::TerminalPaste => Self::TerminalPaste,
            DictationFlavour::Second => Self::SecondDictation,
        }
    }

    /// The portal's stable id and the description desktops show.
    pub(super) fn portal_id(self) -> (&'static str, &'static str) {
        match self {
            Self::Dictation => ("dictation", "Dictation"),
            Self::PasteLast => ("paste-last", "Paste last dictation"),
            Self::TypedText => ("typed-text", "Transform typed text"),
            Self::Capture => ("capture", "Annotate"),
            Self::RawDictation => ("raw-dictation", "Dictate without processing"),
            Self::AudioDictation => ("audio-dictation", "Audio file"),
            Self::CleanDictation => ("clean-dictation", "Clean"),
            Self::ElevateDictation => ("elevate-dictation", "Elevate"),
            Self::TerminalPaste => ("terminal-paste", "Terminal paste shortcut"),
            Self::SecondDictation => ("second-dictation", "Second dictation shortcut"),
            Self::ModelSwitch => ("model-switch", "Model switch shortcut"),
            Self::Meeting => ("meeting", "Meeting shortcut"),
        }
    }
}
