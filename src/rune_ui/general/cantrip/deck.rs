//! Paper Radio channel controls. Each large model field is the actual
//! trigger for its sheet, including keyboard activation.
use super::*;
use crate::cantrip::catalog::{self, Provider};
use crate::cantrip::config::{Config, PostProcessingConfig};
use crate::rune_ui::{cantrip_theme as theme, picker, vocabulary};
use rune::{Icon, icon};

pub(super) fn channels(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let cfg = ui.cantrip_config();
    let pp = &cfg.post_processing;
    let mode = if pp.enabled && pp.provider != PostProcProvider::None {
        pp.mode
    } else {
        PostProcMode::Raw
    };
    let hint = match mode {
        PostProcMode::Raw => tr("Keep the transcript without AI edits."),
        PostProcMode::Clean => tr("Fix punctuation and remove filler words."),
        PostProcMode::Elevate => tr("Rewrite for clarity while preserving meaning."),
    };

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
    let mut rows = super::super::microphone_rows(ui, p, layer);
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

    let left = channel(p, "speech", &WAVE, tr("Speech"))
        .pr(32.0)
        .child(col().key("transcription").child(speech))
        .child(
            col()
                .key("inputs")
                .mx(-16.0)
                .mt(12.0)
                .children(controls::stack(p, rows)),
        );
    let right = channel(p, "cleanup", &CANTRIP_EDIT, tr("Cleanup"))
        .pl(32.0)
        .child(cleanup_model(p, pp, mode))
        .child(styles(p, mode).mt(16.0))
        .child(
            text(hint)
                .key("style-help")
                .mt(12.0)
                .font(p.k.ty.body)
                .color(p.muted())
                .wrap(),
        );
    row()
        .key("cantrip-dictation")
        .child(left)
        .child(
            el().key("divider")
                .w(1.)
                .fill(p.k.c.border_base)
                .a11y_hidden(),
        )
        .child(right)
}

fn channel(p: Paint, key: &str, glyph: &'static Icon, title: &str) -> El {
    col().key(key).w(0.).grow(1.).py(24.).child(
        row()
            .key("heading")
            .center_y()
            .gap(8.)
            .mb(16.)
            .child(
                icon(glyph, 24.)
                    .key("icon")
                    .color(p.k.c.icon_accent)
                    .a11y_hidden(),
            )
            .child(
                text(title)
                    .key("title")
                    .role("heading")
                    .level(2)
                    .font(theme::CHANNEL)
                    .color(p.text())
                    .grow(1.),
            )
            .child(grille(p)),
    )
}

fn grille(p: Paint) -> El {
    col()
        .key("grille")
        .a11y_hidden()
        .gap(2.)
        .children((0..3).map(|j| {
            row()
                .key(format!("grille-{j}"))
                .gap(2.)
                .children((0..10).map(|i| {
                    el().key(format!("hole-{i}"))
                        .size(3., 3.)
                        .radius(1.5)
                        .fill(p.k.c.border_base)
                }))
        }))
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

fn cleanup_model(p: Paint, pp: &PostProcessingConfig, mode: PostProcMode) -> El {
    let slot = col().key("cantrip-cleanup-model");
    if mode == PostProcMode::Raw {
        return slot.min_h(72.).justify_center().child(
            text(tr("On this device"))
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
