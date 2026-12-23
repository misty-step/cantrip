//! Everyday dictation controls, with configuration and storage one disclosure away.

use rune::{El, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant};

use super::super::controls::{
    self, ButtonKind, CardRow, DESCRIPTION, Paint, icon_row, section, status_dot, value_button,
};
use super::super::icons::*;
use super::super::lists::{Tone, error_panel, row_button};
use super::super::{Pane, Request, ShortcutTarget, Ui, platform_settings as os, settings as s};
use crate::cantrip::config::{PostProcMode, PostProcProvider};
use crate::cantrip::health;
use crate::desktop::host::{DesktopAction, ListenerStatus};
use crate::desktop::i18n::{tr, tr_fill};
use crate::dictation::ShortcutMode;
use crate::rune_ui::scenes::CantripPreview;
use crate::transcription::models::{self as transcription_models, TranscriptionModelId};

use crate::rune_ui::{
    cantrip_theme,
    paper::{self, Sheet, rule},
    shortcut_mode::Trigger,
    sidebar,
};
mod activity;
mod deck;
mod routes;

pub(super) fn pane(ui: &Ui, p: Paint, sheet: Sheet, layer: &mut Vec<El>) -> El {
    let problems = setup_problems(ui);
    let mut content = col()
        .key("content")
        .px(sheet.inset)
        .pb(if sheet.compact { 8. } else { 32. })
        .child(hero(ui, p, sheet, &problems))
        .child(rule(p, "horizon-rule"))
        .children(super::advanced_open(ui, Pane::General).then(|| indicator(ui, p, sheet)))
        .children(os::permissions_section(ui, p))
        .children(os::error_section(ui, p))
        .children(setup_notice(ui, p, &problems))
        .children(failure_or_fallback_banner(ui, p).map(|banner| banner.mt(12.)));
    if !ui.records_shortcuts() {
        content = content.child(s::desktop_commands(ui, p));
    }
    content = content
        .child(deck::channels(
            ui,
            p,
            layer,
            problems.gemini || problems.router,
            sheet,
        ))
        .child(rule(p, "privacy-rule"))
        .child(deck::choices(ui, p, sheet))
        .child(rule(p, "deck-rule"))
        .child(footer(ui, p, sheet))
        .children(activity::activity(ui, p));
    if super::advanced_open(ui, Pane::General) {
        if ui.records_shortcuts() {
            content = content.child(output_section(ui, p).mt(16.).mb(16.));
        }
        content = content
            .child(super::super::agent_card::setup_prompt(ui, p).mb(16.))
            .child(app_section(ui, p, layer, &problems))
            .child(sidebar::footer(ui, p).mt(16.));
    }
    super::super::faded_body(p.k, "scroll", content, (0., 24.))
}

impl Ui {
    pub(in crate::rune_ui) fn offline_status(&self) -> &'static str {
        if self.live() {
            tr(crate::cantrip::offline::status())
        } else {
            tr("Offline backup ready")
        }
    }

    pub(in crate::rune_ui) fn cantrip_keys(&self) -> health::KeyReadiness {
        if self.live() {
            health::key_readiness()
        } else {
            let ready = self.cantrip_preview != CantripPreview::SetupRequired;
            health::KeyReadiness {
                gemini_ok: ready,
                openrouter_ok: ready,
            }
        }
    }
}

#[derive(Default)]
struct SetupProblems {
    unreadable: bool,
    shortcut: bool,
    gemini: bool,
    router: bool,
}

fn setup_problems(ui: &Ui) -> SetupProblems {
    use crate::desktop::host::DesktopShortcuts;
    let shortcut = match ui.shortcuts() {
        Some(DesktopShortcuts::Commands) => false,
        Some(DesktopShortcuts::Portal(_)) => s::portal_grant(ui, ShortcutTarget::Dictation)
            .is_none_or(|g| {
                !g.unconfirmed && g.trigger.as_deref().is_none_or(|t| t.trim().is_empty())
            }),
        _ => ui.settings.dictation_hotkey.keycaps().is_empty(),
    };
    let profile = ui.cantrip_config();
    let online = !ui.live() || !crate::cantrip::offline::forced();
    let speech = online && profile.allows_cloud_audio();
    let edit = online && profile.allows_cloud_text();
    let cfg = profile.post_processing;
    let cleanup = edit
        && cfg.enabled
        && cfg.provider != PostProcProvider::None
        && cfg.mode != PostProcMode::Raw;
    use crate::cantrip::catalog::{Provider, cleanup_provider};
    let required = cleanup.then(|| cleanup_provider(cfg.effective_target().0));
    // Optional backups are shown in the picker without blocking setup.
    let gemini = speech
        && ui.settings.transcription.model == TranscriptionModelId::GeminiTranscribe1
        || required == Some(Provider::Gemini);
    let router = speech && ui.settings.transcription.model == TranscriptionModelId::OpenRouterAudio
        || required == Some(Provider::OpenRouter);
    let keys = if gemini || router {
        ui.cantrip_keys()
    } else {
        Default::default()
    };
    SetupProblems {
        unreadable: ui.live() && crate::cantrip::config::Config::cached_error(),
        shortcut,
        gemini: gemini && !keys.gemini_ok,
        router: router && !keys.openrouter_ok,
    }
}

fn hero(ui: &Ui, p: Paint, sheet: Sheet, problems: &SetupProblems) -> El {
    let running = ui.running();
    let missing = problems.unreadable || problems.gemini || problems.router || problems.shortcut;
    // Running includes warming up, recording and transcribing. Only a listener
    // that has actually reached Enabled can advertise readiness.
    let listener = ui.view.as_ref().map(|v| &v.listener);
    let state = listener.map(|listener| listener.status);
    let warming = listener.is_some_and(|l| l.warming);
    let ready = state == Some(ListenerStatus::Enabled) && running && !missing && !warming;
    let status = match state {
        Some(ListenerStatus::Recording) => tr("Recording"),
        // This shared host state also covers cleanup and WAV delivery.
        Some(ListenerStatus::Transcribing) => tr("Processing"),
        Some(ListenerStatus::Enabled) if warming => tr("Starting…"),
        Some(ListenerStatus::Enabled) if ready => tr("Ready"),
        Some(ListenerStatus::Enabled) if running => tr("Setup required"),
        Some(other) => tr(other.name()),
        None if ui.connection_error.is_some() => tr("Service disconnected"),
        None => tr("Connecting…"),
    };
    let inline_err = ui
        .error
        .as_deref()
        .filter(|_| ui.platform.caps.listener_control)
        .or(ui.connection_error.as_deref())
        .or_else(|| {
            ui.view
                .as_ref()
                .and_then(|view| view.operation_error.as_deref())
        });

    let action = if ui.platform.caps.listener_control {
        if running {
            Some(row_button(
                p,
                "toggle-listening",
                tr("Disable"),
                ButtonKind::Secondary,
                |ui: &mut Ui, _| ui.send(Request::Desktop(DesktopAction::StopListening)),
            ))
        } else {
            Some(row_button(
                p,
                "toggle-listening",
                tr("Enable"),
                ButtonKind::Primary,
                |ui: &mut Ui, _| ui.send(Request::Desktop(DesktopAction::StartListening)),
            ))
        }
    } else {
        None
    };

    let lamp = if missing || state == Some(ListenerStatus::Recording) {
        p.k.c.bg_accent
    } else if running {
        p.k.c.success.icon
    } else {
        p.muted()
    };
    let mut info = col().key("hero-copy").gap(8.).self_start().child(
        row()
            .key("hero-status-row")
            .center_y()
            .gap(12.)
            .child(status_dot(lamp).size(12., 12.).radius(6.))
            .child(
                text(status)
                    .key("status")
                    .role("heading")
                    .level(1)
                    .font(
                        if sheet.width < 520 || sheet.compact || status.chars().count() > 10 {
                            crate::rune_ui::manaburn_fonts::display(46., 50.)
                        } else {
                            cantrip_theme::READOUT
                        },
                    )
                    .color(p.text())
                    .wrap()
                    .shrink(),
            ),
    );
    if !problems.shortcut && !problems.unreadable && ui.records_shortcuts() {
        info = info.child(shortcut_hint(ui, p));
    }
    if let Some(err) = inline_err {
        info = info.child(
            text(err)
                .key("hero-error")
                .font(p.description())
                .color(p.danger())
                .wrap(),
        );
    }
    let sky = match state {
        Some(ListenerStatus::Recording) => cantrip_theme::Sky::Recording,
        Some(ListenerStatus::Transcribing) => cantrip_theme::Sky::Transcribing,
        _ => cantrip_theme::Sky::Still,
    };
    let height = if missing && sheet.height < 154 {
        96
    } else {
        sheet.height
    };
    let ripple = (ready || !matches!(sky, cantrip_theme::Sky::Still))
        && sheet.motion
        && (ui.live() || ui.cantrip_preview == CantripPreview::Motion)
        && ui.is_on_screen()
        && ui.modal.is_none();
    if sheet.width < 520 {
        return col()
            .key("cantrip-pipeline-hero")
            .py(12.)
            .child(
                cantrip_theme::filaments(p.k, sheet.width * 2 / 5, 72, sky, ripple).pin(
                    None,
                    Some(0.),
                    Some(0.),
                    None,
                ),
            )
            .child(info.max_w(sheet.width as f32).children(action));
    }
    col()
        .key("cantrip-pipeline-hero")
        .min_h(height as f32)
        .justify_center()
        .clip_soft(0.)
        .child(cantrip_theme::filaments(
            p.k,
            (sheet.width as f32 * 0.635).round() as u32,
            height,
            sky,
            ripple,
        ))
        .child(
            info.max_w(sheet.width as f32 * 0.48)
                .py(if sheet.compact { 4. } else { 12. })
                .children(action),
        )
}

/// The preview uses the same GPU field as the overlay but only synthetic audio.
fn indicator(ui: &Ui, p: Paint, sheet: Sheet) -> El {
    use crate::app_settings::IndicatorStyle;
    use crate::rune_hud::WINDOW;
    use crate::rune_ui::onboarding_kit::gpu_stage::INDICATOR_PREVIEW;

    let label = tr("Dictation overlay");
    let switch = deck::style_switch(
        p,
        "indicator-style",
        label,
        ui.settings.indicator_style,
        [
            (IndicatorStyle::Stipple, "overlay-stipple", "Stipple"),
            (IndicatorStyle::Matrix, "overlay-matrix", "Matrix"),
        ],
        |ui, style| {
            ui.update(|settings| settings.indicator_style = style);
        },
    )
    .w(200.);
    let picker = row()
        .key("indicator-choice")
        .gap(16.)
        .center_y()
        .child(
            text(label)
                .key("title")
                .font(p.k.ty.body_medium)
                .color(p.text())
                .grow(1.)
                .wrap(),
        )
        .child(switch);
    let preview = rune::effect(INDICATOR_PREVIEW)
        .key("indicator-preview")
        .effect_data([
            ui.settings.indicator_style as u8 as f32,
            f32::from(p.k.dark),
            0.,
            0.,
        ])
        .size(WINDOW.0, if sheet.compact { 104. } else { 80. })
        .a11y_hidden();
    let body = if sheet.width < 700 {
        col().pt(12.).child(picker).child(preview.self_center())
    } else {
        row()
            .center_y()
            .gap(32.)
            .child(picker.grow(1.))
            .child(preview)
    };
    col()
        .key("dictation-overlay")
        .child(body)
        .child(rule(p, "overlay-rule"))
}

fn shortcut_hint(ui: &Ui, p: Paint) -> El {
    let c = &p.k.c;
    let saved = s::shortcut_caps(&ui.settings.dictation_hotkey, false).join(" ");
    let caps = s::portal_grant(ui, ShortcutTarget::Dictation)
        .and_then(|grant| grant.trigger.as_deref())
        .map(str::trim)
        .filter(|trigger| !trigger.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if saved.is_empty() {
                tr("Shortcut").into()
            } else {
                saved
            }
        });
    let template = match Trigger::of(&ui.settings) {
        Trigger::HoldOrDoubleTap | Trigger::Hold => tr("Hold {} to dictate"),
        Trigger::Tap => tr("Tap {} to dictate"),
        Trigger::DoubleTap => tr("Double-tap {} to dictate"),
    };
    let (before, after) = template.split_once("{}").unwrap_or((template, ""));
    let copy = |key: &str, value: &str| {
        text(value.trim())
            .key(key)
            .font(p.k.ty.body)
            .color(p.muted())
            .a11y_hidden()
    };
    // The label shares the status text's left edge (12 pt lamp + 12 pt gap).
    paper::action()
        .key("shortcut-hint")
        .px(12.)
        .ml(12.)
        .role("button")
        .label(tr("Change shortcut"))
        .a11y_value(template.replace("{}", &caps))
        .focusable(true)
        .focus_ring(2., 0., c.border_focus)
        .radius(p.k.radius.sm)
        .hover(c.hover)
        .press(c.pressed)
        .center_y()
        .gap(8.)
        .min_h(36.)
        .self_start()
        .on_press_tx(|ui: &mut Ui, tx| {
            if !super::advanced_open(ui, Pane::General) {
                ui.advanced.push(Pane::General);
            }
            tx.scroll_center("dictation-shortcut");
            tx.focus("dictation-hotkey", true);
        })
        .child(copy("prefix", before))
        .child(
            row()
                .key("shortcut")
                .px(8.)
                .min_h(24.)
                .center()
                .fill(c.layer_01)
                .radius(p.k.radius.sm)
                .border(1., c.border_base)
                .child(
                    text(caps)
                        .key("keys")
                        .font(p.k.ty.mono)
                        .color(p.text())
                        .a11y_hidden(),
                ),
        )
        .child(copy("suffix", after))
}

fn setup_notice(ui: &Ui, p: Paint, problems: &SetupProblems) -> Option<El> {
    if problems.unreadable {
        return Some(error_panel(
            p,
            "config-invalid",
            tr("Cannot read configuration. Archiving is off."),
            tr("Check config.toml before recording."),
            Tone::Danger,
        ));
    }
    if !problems.shortcut && !problems.gemini && !problems.router {
        return None;
    }
    let mut notice = col().key("setup-warning").pt(12.).gap(4.);
    if problems.gemini || problems.router {
        let mut missing = Vec::new();
        if problems.gemini {
            missing.push(tr_fill("Missing {} key", "Gemini"));
        }
        if problems.router {
            missing.push(tr_fill("Missing {} key", "OpenRouter"));
        }
        notice = notice.child(
            row()
                .key("missing-keys")
                .gap(8.)
                .center_y()
                .mb(8.)
                .child(
                    text(missing.join("  ·  "))
                        .key("setup-title")
                        .role("status")
                        .font(p.k.ty.body_medium)
                        .color(p.warning())
                        .grow(1.)
                        .wrap(),
                )
                .child(crate::rune_ui::api_keys::entry(p, "setup-api-keys")),
        );
    }
    if problems.shortcut && ui.records_shortcuts() {
        notice = notice.children(controls::stack(p, shortcut_rows(ui, p)));
    }
    Some(notice.child(rule(p, "setup-rule")))
}

fn footer(ui: &Ui, p: Paint, sheet: Sheet) -> El {
    let open = super::advanced_open(ui, Pane::General);
    let archive = ui.cantrip_config().recording.keep_audio;
    let color = if open { p.k.c.text_accent } else { p.text() };
    let narrow = sheet.width < 600;
    let mut line = if narrow {
        col().py(12.)
    } else {
        row().center_y()
    };
    line = line
        .key("cantrip-storage")
        .min_h(if sheet.compact { 48. } else { 72. })
        .gap(8.);
    if archive {
        line = line
            .children((!narrow).then(|| {
                rune::icon(&CANTRIP_ARCHIVE, 18.)
                    .key("archive-icon")
                    .color(p.muted())
                    .a11y_hidden()
            }))
            .child(
                text(tr("Audio and text saved on this device"))
                    .key("archive-summary")
                    .font(p.row_title())
                    .color(p.muted())
                    .wrap()
                    .shrink(),
            )
            .children((!narrow).then(|| {
                text("·")
                    .key("separator")
                    .font(p.row_title())
                    .color(p.muted())
                    .a11y_hidden()
            }));
    }
    let status = ui.offline_status();
    line.child(
        text(status)
            .key("backup-status")
            .font(p.row_title())
            .color(if status == tr("Offline backup incomplete") {
                p.warning()
            } else {
                p.muted()
            })
            .wrap()
            .grow(1.)
            .shrink(),
    )
    .child(
        paper::action()
            .key("advanced-toggle")
            .px(16.)
            .border(1., p.k.c.border_base)
            .fill(if open { p.k.c.layer_02 } else { p.k.c.layer_01 })
            .role("button")
            .expanded(open)
            .label(tr("More settings"))
            .center_y()
            .min_h(44.)
            .gap(8.)
            .focusable(true)
            .focus_ring(2., 0., p.k.c.border_focus)
            .radius(999.)
            .hover(p.k.c.hover)
            .press(p.k.c.pressed)
            .on_press(|ui: &mut Ui| {
                if super::advanced_open(ui, Pane::General) {
                    ui.advanced.retain(|&pane| pane != Pane::General);
                } else {
                    ui.advanced.push(Pane::General);
                }
            })
            .child(
                rune::icon(&CANTRIP_TUNE, 18.)
                    .key("tune")
                    .color(color)
                    .a11y_hidden(),
            )
            .child(
                text(tr("More settings"))
                    .key("label")
                    .font(p.k.ty.body_medium)
                    .color(color)
                    .a11y_hidden(),
            ),
    )
}

fn failure_or_fallback_banner(ui: &Ui, p: Paint) -> Option<El> {
    let listener = ui.view.as_ref().map(|view| &view.listener);
    if let Some(problem) = listener.and_then(|listener| listener.warning.as_deref()) {
        return Some(error_panel(
            p,
            "cantrip-listener-warning",
            tr("Unavailable"),
            problem,
            Tone::Warning,
        ));
    }
    if let Some(failure) = listener.and_then(|listener| listener.last_failure.as_deref()) {
        let explained = crate::desktop::activity::failure_explanation(failure);
        return Some(error_panel(
            p,
            "cantrip-last-failure",
            "Last dictation failed",
            &explained,
            Tone::Danger,
        ));
    }
    let fallback = if ui.live() {
        health::last_fallback()
    } else {
        (ui.cantrip_preview == CantripPreview::Recovery).then(|| {
            let (summary, detail) = health::cleanup_message("OpenRouter HTTP 429", 1);
            health::FallbackEvent {
                stage: "Post-processing",
                summary: summary.into(),
                detail: detail.into(),
                timestamp_ms: 0,
            }
        })
    };
    if let Some(fallback) = fallback {
        let w = &p.k.c.warning;
        return Some(
            row()
                .key("cantrip-last-fallback")
                .role("status")
                .label(format!("{} · {}", fallback.stage, fallback.summary))
                .center_y()
                .pl(12.0)
                .pr(8.0)
                .py(8.0)
                .gap(8.0)
                .radius(p.k.radius.md)
                .fill(p.k.c.layer_01)
                .border(p.hair, p.k.c.border_base)
                .child(
                    col()
                        .key("message")
                        .grow(1.0)
                        .shrink()
                        .py(4.0)
                        .gap(2.0)
                        .child(
                            text(fallback.summary)
                                .key("title")
                                .font(p.k.ty.ui_medium)
                                .color(w.fg)
                                .wrap(),
                        )
                        .child(
                            text(fallback.detail)
                                .key("detail")
                                .font(DESCRIPTION)
                                .color(p.muted())
                                .wrap(),
                        ),
                )
                .children(
                    (ui.live() && health::openrouter_limit_reached())
                        .then(|| crate::rune_ui::api_keys::entry(p, "fallback-api-keys")),
                )
                .child(row_button(
                    p,
                    "fallback-history",
                    tr("History"),
                    ButtonKind::Secondary,
                    |ui, tx| ui.select_pane(super::super::Pane::History, tx),
                ))
                .child(
                    IconButton::new(p.k.glyph.close)
                        .variant(IconButtonVariant::Ghost)
                        .label(tr("Dismiss"))
                        .on_press(|ui: &mut Ui| {
                            if ui.live() {
                                health::clear_fallback();
                            } else {
                                ui.cantrip_preview = CantripPreview::Normal;
                            }
                        })
                        .build(p.k)
                        .key("dismiss-fallback"),
                ),
        );
    }
    None
}

fn shortcut_rows(ui: &Ui, p: Paint) -> Vec<CardRow> {
    let mut rows = Vec::<CardRow>::new();
    if ui.records_shortcuts() {
        rows.extend(super::shortcut_rows(
            ui,
            p,
            "dictation-shortcut",
            &KEYBOARD,
            tr("Shortcut"),
            ShortcutTarget::Dictation,
            None,
        ));
        if let Some(row) = super::configure_shortcuts_row(ui, p) {
            rows.push(row.into());
        }
    }
    rows
}

fn output_section(ui: &Ui, p: Paint) -> El {
    let mut rows = Vec::new();
    for output in super::output_shortcuts() {
        rows.extend(super::shortcut_rows(
            ui,
            p,
            output.key,
            output.glyph,
            output.title,
            output.target,
            Some(output.purpose),
        ));
    }
    let group = section(
        p,
        "cantrip-output-shortcuts",
        tr("Recording shortcuts"),
        rows,
    );
    if ui.platform.caps.os != super::super::platform::Os::Macos {
        return group;
    }
    let trigger = &ui.settings.dictation_hotkey;
    let mut hint = tr("Press once to record hands-free. Press again to finish or use another shortcut to switch outputs.").to_owned();
    if trigger.key.is_none() && trigger.modifiers == crate::app_settings::HotkeyModifiers::option()
    {
        hint.push(' ');
        hint.push_str(tr(
            "Tap both Option keys together to choose a mode. While recording, tap both to cycle or click the mode.",
        ));
    }
    group.child(
        text(hint)
            .key("hands-free-hint")
            .font(p.description())
            .color(p.muted())
            .wrap(),
    )
}

fn app_section(ui: &Ui, p: Paint, layer: &mut Vec<El>, problems: &SetupProblems) -> El {
    let mut rows = if problems.shortcut {
        Vec::new()
    } else {
        shortcut_rows(ui, p)
    };
    if ui.records_shortcuts() {
        rows.push(super::super::shortcut_mode::row(ui, p).into());
        if ui.settings.shortcut_mode == ShortcutMode::Toggle {
            let (_, cancel) = super::page::cancel_rows(ui, p);
            rows.extend(cancel);
        }
        rows.extend(super::shortcut_rows(
            ui,
            p,
            "paste-last",
            &PASTE,
            tr("Paste last dictation"),
            ShortcutTarget::PasteLast,
            None,
        ));
    }
    rows.push(super::language_row(ui, p, layer).into());
    rows.push(super::page::configuration_row(ui, p).into());
    rows.push(super::sounds_row(ui, p));
    if ui.cantrip_config().recording.keep_audio {
        let location = if ui.live() {
            crate::cantrip::archive::root().map_or_else(
                |_| tr("Unavailable").to_owned(),
                |path| path.display().to_string(),
            )
        } else {
            "~/Library/Application Support/cantrip/archive".to_owned()
        };
        let disclosure = format!(
            "{}\n{location}",
            tr("Local archive keeps audio and text until you delete it separately")
        );
        rows.push(
            icon_row(
                p,
                "cantrip-archive",
                &FOLDER,
                tr("Local archive"),
                Some(&disclosure),
                row_button(
                    p,
                    "open-archive",
                    tr("Open folder"),
                    ButtonKind::Secondary,
                    |ui, _| {
                        if !ui.live() {
                            return;
                        }
                        match crate::cantrip::archive::root() {
                            Ok(path) => {
                                if let Err(error) = crate::desktop::opencode_catalog::open_url(
                                    &path.display().to_string(),
                                ) {
                                    ui.error = Some(error.to_string());
                                }
                            }
                            Err(error) => ui.error = Some(error.to_string()),
                        }
                    },
                ),
            )
            .into(),
        );
    }
    rows.push(super::page::history_retention_row(ui, p, layer).into());
    rows.push(super::page::history_clear_row(ui, p).into());
    rows.extend(super::launch_at_login_rows(ui, p));
    if let Some(dock) = super::dock_icon_row(ui, p) {
        rows.push(dock);
    }
    section(p, "cantrip-app", tr("Advanced"), rows)
}
