//! Pipeline-first General pane for Cantrip:
//! Dithered Misty Step hero + Capture -> Transcribe -> Post-processing -> App.

use rune::{El, col, el, row, text};
use rune_kit::{IconButton, IconButtonVariant};

use super::super::controls::{
    self, ButtonKind, CardRow, DESCRIPTION, Paint, icon_row, section, status_dot, value_button,
};
use super::super::icons::*;
use super::super::lists::{Tone, error_panel, row_button};
use super::super::{
    Request, ShortcutTarget, Ui, platform_settings as os, scroll_body, settings as s,
};
use crate::cantrip::config::{Config as CantripConfig, PostProcMode, PostProcProvider};
use crate::cantrip::health::{self, short_model_name};
use crate::desktop::host::DesktopAction;
use crate::desktop::i18n::tr;
use crate::dictation::ShortcutMode;
use crate::transcription::models::{self as transcription_models, TranscriptionModelId};

#[cfg_attr(test, allow(dead_code))]
pub(super) fn pane(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let mut content = controls::page("content")
        .children(os::permissions_section(ui, p))
        .children(os::error_section(ui, p))
        .child(pipeline_hero_card(ui, p))
        .children(failure_or_fallback_banner(ui, p));
    if !ui.records_shortcuts() {
        content = content.child(s::desktop_commands(ui, p));
    }
    content = content
        .children(capture_section(ui, p, layer))
        .child(transcribe_section(ui, p, layer))
        .child(super::page::cantrip_postproc_section(ui, p, layer))
        .child(app_section(ui, p, layer));
    scroll_body(p.k, "scroll", content)
}

fn pipeline_hero_card(ui: &Ui, p: Paint) -> El {
    let running = ui.running();
    let cfg = CantripConfig::load_cached_for_ui();
    let keys = health::key_readiness();

    let status_text = if running {
        "Cantrip · Listening".to_owned()
    } else {
        match &ui.view {
            Some(view) => format!("Cantrip · {}", tr(view.listener.status.name())),
            None if matches!(ui.service, super::super::Service::Fixture(_))
                || ui.connection_error.is_some() =>
            {
                "Cantrip · Offline".to_owned()
            }
            None => "Cantrip · Connecting…".to_owned(),
        }
    };

    let shortcut = match s::portal_grant(ui, ShortcutTarget::Dictation) {
        Some(grant) if grant.trigger.is_some() => grant.trigger.clone().unwrap_or_default(),
        _ => ui.settings.dictation_hotkey.keycaps().join("+"),
    };
    let mode_tag = match ui.settings.shortcut_mode {
        ShortcutMode::Hold => "Hold",
        ShortcutMode::Toggle => "Toggle",
    };
    let stt_name = match ui.settings.transcription.model {
        TranscriptionModelId::GeminiTranscribe1 => {
            if cfg.transcription.fallback_openrouter && cfg.transcription.fallback_local {
                "gemini-transcribe-1 [+or+local]".to_owned()
            } else if cfg.transcription.fallback_openrouter {
                "gemini-transcribe-1 [+openrouter]".to_owned()
            } else {
                "gemini-transcribe-1".to_owned()
            }
        }
        TranscriptionModelId::OpenRouterAudio => {
            short_model_name(&cfg.transcription.openrouter_model).to_owned()
        }
        other => transcription_models::definition(other).name.to_string(),
    };
    let postproc_name = if !cfg.post_processing.enabled
        || cfg.post_processing.provider == PostProcProvider::None
        || cfg.post_processing.mode == PostProcMode::Raw
    {
        "Stage-1 Raw".to_owned()
    } else {
        let (target, _, _) = cfg.post_processing.effective_target();
        let mode_label = match cfg.post_processing.mode {
            PostProcMode::Clean => "Clean",
            PostProcMode::Elevate => "Elevate",
            PostProcMode::Raw => "Raw",
        };
        format!("{mode_label} · {}", short_model_name(target))
    };

    let pipeline_trace = format!("{shortcut} ({mode_tag}) -> {stt_name} -> {postproc_name}");

    let (readiness_line, readiness_color) = match (keys.gemini_ok, keys.openrouter_ok) {
        (true, true) => ("Gemini key ready · OpenRouter key ready", p.muted()),
        (false, true) => ("Missing Gemini API key — OpenRouter key ready", p.warning()),
        (true, false) => ("Gemini key ready — Missing OpenRouter API key", p.warning()),
        (false, false) => (
            "Missing Gemini & OpenRouter keys (Keychain / ~/.config/cantrip)",
            p.danger(),
        ),
    };

    let inline_err = ui
        .error
        .as_deref()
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

    let dither = super::super::cantrip_theme::dither_banner(p.k.dark);
    let mut info = col()
        .key("hero-copy")
        .grow(1.0)
        .shrink()
        .gap(5.0)
        .child(
            row()
                .key("hero-status-row")
                .gap(8.0)
                .center_y()
                .child(status_dot(if running && keys.gemini_ok {
                    p.k.c.bg_accent
                } else if running {
                    p.warning()
                } else {
                    p.muted()
                }))
                .child(
                    text(status_text)
                        .key("status")
                        .font(p.k.ty.body_medium)
                        .color(p.text()),
                ),
        )
        .child(
            text(pipeline_trace)
                .key("pipeline-trace")
                .font(p.k.ty.mono)
                .color(p.text())
                .wrap(),
        )
        .child(
            text(readiness_line)
                .key("key-readiness")
                .font(DESCRIPTION)
                .color(readiness_color)
                .wrap(),
        );
    if let Some(err) = inline_err {
        info = info.child(
            text(err.to_owned())
                .key("hero-error")
                .font(DESCRIPTION)
                .color(p.danger())
                .wrap(),
        );
    }

    let content = row()
        .key("hero-foreground")
        .px(16.0)
        .py(16.0)
        .gap(16.0)
        .center_y()
        .child(info)
        .children(action);

    el().key("cantrip-pipeline-hero")
        .radius(p.k.radius.lg)
        .border(p.hair, p.k.c.border_base)
        .clip_soft(0.0)
        .child(
            el().key("hero-backdrop")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .pixels_fit(dither, rune::SurfaceFit::Fill),
        )
        .child(content)
}

fn failure_or_fallback_banner(ui: &Ui, p: Paint) -> Option<El> {
    if let Some(failure) = ui.view.as_ref().and_then(|view| {
        view.listener
            .warning
            .as_deref()
            .or(view.listener.last_failure.as_deref())
    }) {
        let explained = crate::desktop::activity::failure_explanation(failure);
        return Some(error_panel(
            p,
            "cantrip-last-failure",
            "Last dictation failed",
            &explained,
            Tone::Danger,
        ));
    }
    if let Some(fallback) = health::last_fallback() {
        let w = &p.k.c.warning;
        return Some(
            row()
                .key("cantrip-last-fallback")
                .pl(12.0)
                .pr(6.0)
                .py(6.0)
                .gap(8.0)
                .radius(p.k.radius.md)
                .fill(w.bg)
                .border(0.5, w.border)
                .child(
                    col()
                        .key("message")
                        .grow(1.0)
                        .shrink()
                        .py(4.0)
                        .gap(2.0)
                        .child(
                            text(format!("{} · {}", fallback.stage, fallback.summary))
                                .key("title")
                                .font(p.k.ty.ui_medium)
                                .color(w.fg),
                        )
                        .child(
                            text(fallback.detail)
                                .key("detail")
                                .font(DESCRIPTION)
                                .color(p.muted())
                                .wrap(),
                        ),
                )
                .child(
                    IconButton::new(p.k.glyph.close)
                        .variant(IconButtonVariant::Ghost)
                        .label("Dismiss")
                        .on_press(|_: &mut Ui| health::clear_fallback())
                        .build(p.k)
                        .key("dismiss-fallback"),
                ),
        );
    }
    None
}

fn capture_section(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> Option<El> {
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
        rows.push(super::super::shortcut_mode::row(ui, p).into());
        if ui.settings.shortcut_mode == ShortcutMode::Toggle {
            let (_, cancel) = super::page::cancel_rows(ui, p);
            rows.extend(cancel);
        }
        if let Some(row) = super::configure_shortcuts_row(ui, p) {
            rows.push(row.into());
        }
    }
    rows.extend(super::microphone_rows(ui, p, layer));
    (!rows.is_empty()).then(|| section(p, "cantrip-capture", "Capture", rows))
}

fn transcribe_section(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let cfg = CantripConfig::load_cached_for_ui();
    let model = transcription_models::definition(ui.settings.transcription.model);
    let fallback_note = match ui.settings.transcription.model {
        TranscriptionModelId::GeminiTranscribe1 => {
            match (
                cfg.transcription.fallback_openrouter,
                cfg.transcription.fallback_local,
            ) {
                (true, true) => "Failover: OpenRouter Audio -> Local GGUF",
                (true, false) => "Failover: OpenRouter Audio",
                (false, true) => "Failover: Local GGUF",
                (false, false) => "Cloud primary · failover off",
            }
        }
        TranscriptionModelId::OpenRouterAudio => {
            if cfg.transcription.fallback_local {
                "OpenRouter ZDR · Local GGUF fallback"
            } else {
                "OpenRouter ZDR audio transcription"
            }
        }
        _ => "Local offline speech model",
    };

    let vocab_terms = cfg.deduplicated_vocabulary().len() + ui.settings.vocabulary.len();
    let vocab_value = format!("{vocab_terms} terms");

    let rows: Vec<CardRow> = vec![
        icon_row(
            p,
            "transcription",
            &WAVE,
            tr("Speech model"),
            Some(fallback_note),
            value_button(
                p,
                "transcription-control",
                tr("Speech model"),
                model.name.as_ref(),
                &rune_theme_opencode::icons::CHEVRON_RIGHT,
                super::super::picker::open,
            ),
        )
        .into(),
        super::language_row(ui, p, layer).into(),
        icon_row(
            p,
            "vocabulary",
            &BOOK,
            tr("Vocabulary"),
            Some("Merged from config.toml + Vocabulary sheet"),
            value_button(
                p,
                "vocabulary-control",
                tr("Vocabulary"),
                &vocab_value,
                &rune_theme_opencode::icons::CHEVRON_RIGHT,
                super::super::vocabulary::open,
            ),
        )
        .into(),
    ];
    section(p, "cantrip-transcribe", "Transcribe", rows)
}

fn app_section(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let mut rows = Vec::<CardRow>::new();
    if ui.records_shortcuts() {
        rows.extend(super::shortcut_rows(
            ui,
            p,
            "paste-last",
            &PASTE,
            tr("Paste last dictation"),
            ShortcutTarget::PasteLast,
            None,
        ));
        rows.extend(super::shortcut_rows(
            ui,
            p,
            "raw-dictation",
            &MIC,
            tr("Dictate without processing"),
            ShortcutTarget::RawDictation,
            None,
        ));
    }
    rows.push(super::sounds_row(ui, p));
    rows.push(super::page::history_retention_row(ui, p, layer).into());
    rows.push(super::page::history_clear_row(ui, p).into());
    rows.extend(super::launch_at_login_rows(ui, p));
    if let Some(dock) = super::dock_icon_row(ui, p) {
        rows.push(dock);
    }
    section(p, "cantrip-app", "App", rows)
}
