//! A shortcut's row in General and the other panes' shortcut cards: the
//! recorder, its Reset action, and what the desktop's shortcuts portal
//! granted.

use super::*;
use crate::app_settings::HotkeyBinding;

/// Keep Find and the shortcut rows in sync, including their scroll targets.
pub(in crate::rune_ui) struct OutputShortcut {
    pub key: &'static str,
    pub title: &'static str,
    pub purpose: &'static str,
    pub glyph: &'static rune::Icon,
    pub target: ShortcutTarget,
}

pub(super) fn is_output_shortcut(target: ShortcutTarget) -> bool {
    matches!(
        target,
        ShortcutTarget::AudioDictation
            | ShortcutTarget::RawDictation
            | ShortcutTarget::CleanDictation
            | ShortcutTarget::ElevateDictation
    )
}

pub(in crate::rune_ui) fn output_shortcuts() -> [OutputShortcut; 4] {
    [
        OutputShortcut {
            key: "audio-dictation",
            title: tr("Audio file"),
            purpose: tr("Skip transcription. The app must accept WAV files."),
            glyph: &WAVE,
            target: ShortcutTarget::AudioDictation,
        },
        OutputShortcut {
            key: "raw-dictation",
            title: tr("Raw transcript"),
            purpose: tr("Keep the transcript without AI edits."),
            glyph: &MIC,
            target: ShortcutTarget::RawDictation,
        },
        OutputShortcut {
            key: "clean-dictation",
            title: tr("Clean"),
            purpose: tr("Fix punctuation and remove filler words."),
            glyph: &PEN,
            target: ShortcutTarget::CleanDictation,
        },
        OutputShortcut {
            key: "elevate-dictation",
            title: tr("Elevate"),
            purpose: tr("Rewrite for clarity while preserving meaning."),
            glyph: &SPARKLES_OUTLINE,
            target: ShortcutTarget::ElevateDictation,
        },
    ]
}

/// A shortcut's row with what a shortcuts portal granted, and the note when
/// the desktop kept it.
pub(in crate::rune_ui) fn shortcut_rows(
    ui: &Ui,
    p: Paint,
    key: &str,
    glyph: &'static rune::Icon,
    title: &str,
    target: ShortcutTarget,
    purpose: Option<&str>,
) -> Vec<CardRow> {
    // A required shortcut with no keys would otherwise draw an empty tray.
    let recorder = if target == ShortcutTarget::Dictation
        && ui.settings.dictation_hotkey.keycaps().is_empty()
        && matches!(s::face(ui, target), Face::Shortcut { .. })
    {
        row_button(
            p,
            s::hotkey_key(target),
            tr("Set shortcut"),
            ButtonKind::Secondary,
            move |ui, _| s::begin_capture(ui, target),
        )
    } else if ui.cantrip_shell()
        && is_output_shortcut(target)
        && matches!(s::face(ui, target), Face::Shortcut { saved: false })
    {
        let action = if s::binding(&ui.settings, target).is_some() {
            tr("Change shortcut")
        } else {
            tr("Set shortcut")
        };
        keys_button(ui, p, target).label(format!("{action} · {title}"))
    } else {
        keys_button(ui, p, target)
    };
    let mut control = row()
        .key(format!("{key}-control"))
        .gap(4.0)
        .center_y()
        .child(recorder);
    // Paste last dictation's default, offered while the shortcut is
    // something else or off. Cancel's default, Escape, can't be recorded
    // (Escape ends the recorder), so Reset is how it comes back.
    let mut default_note = None;
    let default = match target {
        ShortcutTarget::PasteLast => Some(HotkeyBinding::paste_last_default()),
        ShortcutTarget::Cancel => Some(HotkeyBinding::cancel_default()),
        _ => None,
    };
    if let Some(default) = default {
        let current = s::binding(&ui.settings, target);
        if current.is_none() {
            default_note = Some((
                tr_fill("Default shortcut: {}", &default.keycaps().join("+")),
                p.muted(),
            ));
        }
        if current != Some(&default) {
            let reset = quiet_button(
                p,
                &format!("restore-{key}"),
                tr("Reset"),
                tr("Restore default shortcut"),
                move |ui: &mut Ui| s::restore_default(ui, target, default.clone()),
            );
            control = row().gap(6.0).center_y().child(reset).child(control);
        }
    }
    // While an optional shortcut records, plain ⌫ turns it off.
    let listening =
        matches!(ui.capture, Capture::Listening { target: active, .. } if active == target);
    let erase_hint = (listening && s::can_turn_off(target)).then(|| {
        let erase = if cfg!(target_os = "macos") {
            "⌫"
        } else {
            "Backspace"
        };
        (tr_fill("Press {} to turn it off", erase), p.muted())
    });
    let mut rows: Vec<CardRow> = vec![
        icon_described_row(
            p,
            key,
            glyph,
            title,
            erase_hint
                .or(default_note)
                .or_else(|| s::granted(ui, p, target))
                .or_else(|| purpose.map(|purpose| (purpose.to_string(), p.muted()))),
            control,
        )
        .into(),
    ];
    rows.extend(s::refused_note(ui, p, target).map(CardRow::from));
    rows.extend(s::gnome_clash_note(ui, p, target).map(CardRow::from));
    rows
}
