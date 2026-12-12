//! General's basics, then every other setting under its own section.
use super::*;
use crate::rune_ui::controls::section;
#[cfg(test)]
use crate::rune_ui::{platform_settings as os, scroll_body};

pub(in crate::rune_ui) fn pane(
    ui: &Ui,
    p: Paint,
    sheet: crate::rune_ui::paper::Sheet,
    layer: &mut Vec<El>,
) -> El {
    #[cfg(test)]
    if !ui.cantrip_shell() {
        let mut content = controls::page("content")
            .children(os::permissions_section(ui, p))
            .children(os::error_section(ui, p));
        if ui.platform.caps.listener_control {
            content = content.child(s::listener_card(ui, p).1);
        }
        if !ui.records_shortcuts() {
            content = content.child(s::desktop_commands(ui, p));
        }
        content = content
            .children(basics(ui, p, layer))
            .child(crate::rune_ui::agent_card::section(ui, p));
        for (key, title, rows) in [
            ("more-dictation", tr("Dictation"), dictation(ui, p, layer)),
            ("output", tr("Output"), output(ui, p, layer)),
        ] {
            if !rows.is_empty() {
                content = content.child(section(p, key, title, rows));
            }
        }
        content = content.child(history_section(ui, p, layer));
        let application = application(ui, p, layer);
        if !application.is_empty() {
            content = content.child(section(p, "application", tr("Application"), application));
        }
        return scroll_body(p.k, "scroll", content);
    }
    super::cantrip::pane(ui, p, sheet, layer)
}

pub(super) fn configuration_row(ui: &Ui, p: Paint) -> El {
    use crate::cantrip::config::Config as CantripConfig;
    let config_path = if ui.live() {
        CantripConfig::path()
    } else {
        None
    }
    .map_or_else(
        || "~/.config/cantrip/config.toml".to_owned(),
        |p| p.display().to_string(),
    );
    let open_config = row_button(
        p,
        "cantrip-open-config",
        "Open config.toml",
        ButtonKind::Secondary,
        |ui: &mut Ui, _| {
            if !ui.live() {
                return;
            }
            let Some(path) = CantripConfig::path() else {
                ui.error = Some("Cantrip config path is unavailable".into());
                return;
            };
            if let Err(error) = CantripConfig::ensure_default_at(&path) {
                ui.error = Some(format!("{error:#}"));
                return;
            }
            if let Err(error) =
                crate::desktop::opencode_catalog::open_url(&path.display().to_string())
            {
                ui.error = Some(format!("{error:#}"));
            }
        },
    );

    icon_row(
        p,
        "cantrip-config-row",
        &FOLDER,
        tr("Configuration"),
        Some(&config_path),
        open_config,
    )
}

pub(super) fn history_retention_row(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    use crate::history::HistoryRetention;
    use crate::rune_ui::history;
    let saved = ui.settings.history_retention;
    let selected = HistoryRetention::ALL
        .iter()
        .position(|retention| *retention == saved)
        .unwrap_or(0);
    icon_row(
        p,
        "history-retention-row",
        &CLOCK,
        if ui.cantrip_shell() {
            tr("History retention")
        } else {
            tr("Retention")
        },
        saved.is_off().then(|| tr("Keeps no new dictations")),
        pick_select(
            ui,
            p,
            "history-retention",
            tr("History retention"),
            HistoryRetention::ALL
                .iter()
                .map(|retention| tr(retention.label()))
                .collect(),
            selected,
            |ui: &mut Ui, index| history::set_retention(ui, HistoryRetention::ALL[index]),
            layer,
        ),
    )
}

pub(super) fn history_clear_row(ui: &Ui, p: Paint) -> El {
    use crate::rune_ui::history;
    let (title, confirm) = history::clear_labels(ui);
    let control = if ui.history.clear_armed {
        row()
            .key("history-clear-asking")
            .gap(8.0)
            .center_y()
            .child(row_button(
                p,
                "history-cancel-clear",
                tr("Cancel"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| ui.history.clear_armed = false,
            ))
            .child(row_button(
                p,
                "history-confirm-clear",
                confirm,
                ButtonKind::Danger,
                |ui: &mut Ui, _| history::clear(ui),
            ))
    } else {
        row_button(
            p,
            "history-clear",
            tr("Clear…"),
            ButtonKind::Danger,
            |ui: &mut Ui, _| history::clear(ui),
        )
    };
    icon_row(
        p,
        "history-clear-row",
        &rune_theme_opencode::icons::TRASH,
        title,
        None,
        control,
    )
}

/// History's settings: how long dictations are kept, Labs › Keep recordings
/// where that lab shows, and Clear all, which asks before it clears.
#[cfg_attr(not(test), allow(dead_code))]
fn history_section(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let mut rows = vec![history_retention_row(ui, p, layer)];
    let keep_audio = crate::labs::Feature::KeepRecordings;
    if keep_audio
        .audience()
        .reaches(crate::dev_build::is_dev_build())
        && keep_audio.managed().is_none()
    {
        let on = ui.settings.labs.keep_recordings;
        rows.push(
            controls::pressable_row(
                controls::icon_row_tagged(
                    p,
                    "history-keep-audio",
                    &crate::rune_ui::icons::SPEAKER,
                    tr("Keep audio too"),
                    Some(crate::rune_ui::lists::tone_tag(
                        p,
                        "lab",
                        tr("Lab"),
                        crate::rune_ui::lists::Tone::Accent,
                    )),
                    Some(tr("Lets you transcribe a dictation again")),
                    controls::row_switch(p, on),
                ),
                on,
            )
            .on_press(move |ui: &mut Ui| {
                ui.update(|settings| keep_audio.set(settings, !on));
            }),
        );
    }
    rows.push(history_clear_row(ui, p));
    section(p, "history", tr("History"), rows)
}

/// A cancel shortcut. In Toggle it discards the recording; Labs › Cancel in
/// any mode makes it do the same in Hold and double-tap. A shortcuts portal
/// would hold its key from every app for as long as Hex runs, so on Wayland
/// it says to bind `hex dictation cancel` in the desktop instead. Its
/// description comes back for search too.
pub(super) fn cancel_rows(ui: &Ui, p: Paint) -> (&'static str, Vec<CardRow>) {
    if matches!(
        ui.shortcuts(),
        Some(crate::desktop::host::DesktopShortcuts::Portal(_))
    ) {
        let description =
            tr("Bind hex dictation cancel to a key in your desktop's keyboard shortcuts");
        return (
            description,
            vec![
                icon_row(
                    p,
                    "cancel-shortcut",
                    &CIRCLE_X,
                    tr("Cancel"),
                    Some(description),
                    row().key("cancel-shortcut-control"),
                )
                .into(),
            ],
        );
    }
    let description = tr("Discards the recording");
    (
        description,
        shortcut_rows(
            ui,
            p,
            "cancel-shortcut",
            &CIRCLE_X,
            tr("Cancel"),
            ShortcutTarget::Cancel,
            Some(description),
        ),
    )
}
