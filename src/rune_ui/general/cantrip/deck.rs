//! Paper Radio channel controls. Each large model field is the actual
//! trigger for its sheet, including keyboard activation.
use super::*;
use crate::cantrip::catalog::{self, Provider};
use crate::cantrip::config::{Config, PostProcessingConfig};
use crate::rune_ui::{cantrip_theme as theme, picker, vocabulary};
use rune::icon;

pub(super) fn channels(ui: &Ui, p: Paint, layer: &mut Vec<El>, missing_key: bool) -> El {
    let cfg = ui.cantrip_config();
    let pp = &cfg.post_processing;
    let mode = if pp.enabled && pp.provider != PostProcProvider::None {
        pp.mode
    } else {
        PostProcMode::Raw
    };
    let expanded = super::super::advanced_open(ui, Pane::General);
    let show_models = expanded || missing_key;
    let online = !ui.live() || !crate::cantrip::offline::forced();
    let speech_allowed = online && cfg.allows_cloud_audio();
    let edit_allowed = online && cfg.allows_cloud_text();
    let model = ui.settings.transcription.model;
    let provider = match model {
        TranscriptionModelId::GeminiTranscribe1 => "Google",
        TranscriptionModelId::OpenRouterAudio => "OpenRouter",
        _ => tr("On this device"),
    };
    let speech_model = transcription_models::definition(model);
    let name = match model {
        TranscriptionModelId::GeminiTranscribe1 => display_name(&cfg.transcription.model),
        TranscriptionModelId::OpenRouterAudio => display_name(&cfg.transcription.openrouter_model),
        _ => speech_model.name.as_ref(),
    };
    let cloud_selected = matches!(
        model,
        TranscriptionModelId::GeminiTranscribe1 | TranscriptionModelId::OpenRouterAudio
    );
    let (name, provider) = if !speech_allowed && cloud_selected {
        (tr("On this device"), tr("Local backup"))
    } else {
        (name, provider)
    };
    let speech = field(
        p,
        "transcription-control",
        tr("Speech model"),
        name,
        provider,
    )
    .on_press_tx(|ui: &mut Ui, tx| {
        picker::open(ui);
        tx.focus("input", true);
    });
    let mut terms = cfg
        .deduplicated_vocabulary()
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    terms.extend(
        ui.settings
            .vocabulary
            .iter()
            .map(|entry| entry.term.trim().to_owned()),
    );
    let mut rows = if expanded {
        super::super::microphone_rows(ui, p, layer)
    } else {
        Vec::new()
    };
    rows.push(
        controls::setting_row(
            p,
            "vocabulary",
            tr("Vocabulary"),
            None,
            value_button(
                p,
                "vocabulary-control",
                tr("Vocabulary"),
                &tr_fill("{} terms", &terms.len().to_string()),
                &rune_theme_opencode::icons::CHEVRON_RIGHT,
                vocabulary::open,
            ),
        )
        .into(),
    );

    let left = col()
        .key("speech")
        .w(0.)
        .grow(1.)
        .pr(24.)
        .children(show_models.then(|| col().key("transcription").mb(12.).child(speech)))
        .child(
            col()
                .key("inputs")
                .mx(-16.)
                .children(controls::stack(p, rows)),
        );
    let right = col()
        .key("cleanup")
        .w(0.)
        .grow(1.)
        .pl(24.)
        .children(show_models.then(|| cleanup_model(p, pp, mode, edit_allowed).mb(12.)))
        .child(styles(p, mode));
    row()
        .key("cantrip-dictation")
        .py(16.)
        .items_start()
        .child(left)
        .child(right)
}

use crate::cantrip::config::CloudAccess;

pub(super) fn choices(ui: &Ui, p: Paint) -> El {
    let online = !ui.live() || !crate::cantrip::offline::forced();
    let permission = ui
        .cantrip_config()
        .cloud_access
        .unwrap_or(CloudAccess::Both);
    let audio = controls::toggle_row(
        p,
        "cloud-audio",
        tr("Audio for transcription"),
        if permission.audio() && online {
            tr("Allow speech and vocabulary hints to go to a cloud model.")
        } else {
            tr("Speech stays on this device.")
        },
        permission.audio(),
        |ui| flip(ui, true),
    );
    let edit = controls::toggle_row(
        p,
        "cloud-text",
        tr("Text for editing"),
        if permission.text() && online {
            tr("Allow transcript, vocabulary and enabled context to go to a cloud model.")
        } else {
            tr("Clean and Elevate run on this device.")
        },
        permission.text(),
        |ui| flip(ui, false),
    );
    col()
        .key("cloud-permissions")
        .pt(16.)
        .pb(12.)
        .gap(8.)
        .child(
            text(tr("What can leave this device?"))
                .key("question")
                .font(theme::CHANNEL)
                .color(p.text())
                .role("heading")
                .level(2)
                .wrap(),
        )
        .child(
            row()
                .key("access")
                .child(
                    col()
                        .key("speech-permission")
                        .w(0.)
                        .grow(1.)
                        .ml(-16.)
                        .pr(8.)
                        .child(audio),
                )
                .child(
                    el().key("rule")
                        .w(p.hair)
                        .fill(p.k.c.border_base)
                        .a11y_hidden(),
                )
                .child(
                    col()
                        .key("text-permission")
                        .w(0.)
                        .grow(1.)
                        .mr(-16.)
                        .pl(8.)
                        .child(edit),
                ),
        )
}

fn flip(ui: &mut Ui, audio: bool) {
    let current = ui
        .cantrip_config()
        .cloud_access
        .unwrap_or(CloudAccess::Both);
    let choice = CloudAccess::from_permissions(current.audio() ^ audio, current.text() ^ !audio);
    if !ui.live() {
        ui.preview_access = Some(choice);
        return;
    }
    let Some(path) = Config::path() else {
        ui.error = Some(tr("Check config.toml before recording.").into());
        return;
    };
    let allowed = if audio { choice.audio() } else { choice.text() };
    match crate::cantrip::config::set_cloud_permission(&path, audio, allowed) {
        Ok(_) => {
            if ui.error.as_deref() == Some(tr("Check config.toml before recording.")) {
                ui.error = None;
            }
            crate::cantrip::offline::refresh();
        }
        Err(_) => ui.error = Some(tr("Check config.toml before recording.").into()),
    }
}

fn field(p: Paint, key: &str, label: &str, value: &str, provider: &str) -> El {
    let c = &p.k.c;
    let mut surface = row()
        .key(key)
        .role("button")
        .label(label)
        .a11y_value(format!("{value}, {provider}"))
        .min_h(72.)
        .px(16.)
        .center_y()
        .gap(12.)
        .hover(c.surface_hover)
        .press(c.pressed)
        .focusable(true)
        .focus_ring(2., 0., c.border_focus)
        .radius(p.k.radius.md)
        .border(1., c.border_strong)
        .fill(c.layer_01)
        .child(
            el().key("bevel")
                .pin(Some(4.), Some(1.), Some(4.), None)
                .h(1.)
                .fill(c.layer_03)
                .a11y_hidden(),
        )
        .child(
            col()
                .key("copy")
                .grow(1.)
                .shrink()
                .gap(2.)
                .py(12.)
                .child(
                    text(value)
                        .key("value")
                        .font(theme::MODEL)
                        .color(p.text())
                        .truncate()
                        .a11y_hidden(),
                )
                .child(
                    text(provider)
                        .key("provider")
                        .font(p.description())
                        .color(p.muted())
                        .a11y_hidden(),
                ),
        )
        .child(
            icon(p.k.glyph.chevron_down, 20.)
                .key("down")
                .color(p.text())
                .a11y_hidden(),
        );
    for shadow in &p.k.elevation.raised {
        surface = surface.box_shadow(*shadow);
    }
    surface
}

fn display_name(model: &str) -> &str {
    match catalog::display_id(model) {
        "gemini-transcribe-1" => "Gemini Transcribe 1",
        "openai/gpt-6.1-terra" => "GPT-6.1 Terra",
        "thinkingmachines/inkling-2-small" => "Inkling 2 Small",
        id => health::short_model_name(id),
    }
}

fn cleanup_model(p: Paint, pp: &PostProcessingConfig, mode: PostProcMode, allowed: bool) -> El {
    let slot = col().key("cantrip-cleanup-model");
    if mode == PostProcMode::Raw || !allowed {
        return slot.min_h(72.).justify_center().child(
            text(if mode == PostProcMode::Raw {
                tr("Keep the transcript without AI edits.")
            } else {
                tr("Local cleanup")
            })
            .key("local")
            .font(theme::MODEL)
            .color(p.muted()),
        );
    }
    let active = pp.effective_target().0;
    let provider = match catalog::cleanup_provider(active) {
        Provider::Gemini => "Google",
        Provider::OpenRouter => "OpenRouter",
    };
    let current = if active.is_empty() {
        tr("Model required")
    } else {
        display_name(active)
    };
    slot.child(
        field(
            p,
            "cantrip-cleanup-model-control",
            tr("Cleanup model"),
            current,
            provider,
        )
        .on_press_tx(|ui: &mut Ui, tx| {
            picker::open_cleanup(ui);
            tx.focus("input", true);
        }),
    )
}

fn styles(p: Paint, mode: PostProcMode) -> El {
    let c = &p.k.c;
    let mut switches = row()
        .key("cantrip-postproc-mode-row")
        .role("radiogroup")
        .label(tr("Editing style"))
        .focus_group()
        .focus_follows()
        .radius(p.k.radius.md)
        .padding(4.)
        .gap(4.)
        .fill(c.layer_02);
    for (next, key, label) in [
        (PostProcMode::Raw, "style-raw", tr("Raw")),
        (PostProcMode::Clean, "style-clean", tr("Clean")),
        (PostProcMode::Elevate, "style-elevate", tr("Elevate")),
    ] {
        let on = mode == next;
        let mut choice = row()
            .key(key)
            .role("radio")
            .label(label)
            .checked(on)
            .focusable(true)
            .focus_selected(on)
            .focus_ring(2., 0., c.border_focus)
            .center()
            .min_h(38.)
            .w(0.)
            .grow(1.)
            .gap(4.)
            .radius(p.k.radius.sm)
            .hover(c.hover)
            .press(c.pressed)
            .on_press(move |ui: &mut Ui| {
                if !on {
                    choose_style(ui, next)
                }
            });
        if on {
            choice = choice
                .fill(c.layer_01)
                .border(p.hair, c.layer_03)
                .child(status_dot(c.bg_accent).size(6., 6.).radius(3.));
        }
        choice = choice.child(
            text(label)
                .key("label")
                .font(p.k.ty.body_medium)
                .color(if on { p.text() } else { p.muted() })
                .wrap()
                .shrink()
                .a11y_hidden(),
        );
        switches = switches.child(choice);
    }
    switches
}

fn choose_style(ui: &mut Ui, next: PostProcMode) {
    if !ui.live() {
        ui.preview_style = next;
        return;
    }
    let Some(path) = Config::path() else {
        ui.error = Some("Cantrip config path is unavailable".into());
        return;
    };
    if next != PostProcMode::Raw && path.exists() {
        let pp = ui.cantrip_config().post_processing;
        if !pp.enabled || pp.provider == PostProcProvider::None {
            ui.error = Some(tr("Enable cleanup in config.toml first").into());
            return;
        }
    }
    if let Err(error) = crate::cantrip::config::set_postproc_mode(&path, next) {
        ui.error = Some(format!("{error:#}"));
    } else {
        crate::cantrip::offline::refresh();
    }
}
