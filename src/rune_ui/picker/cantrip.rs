//! Cloud-first Speech Model & Failover sheet for Cantrip.
//! Keeps Gemini Transcribe 1 and OpenRouter Audio front and center, with explicit
//! fallback switches and an optional "Browse local models..." escape hatch.

use rune::{El, col, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant};

use super::super::controls::{
    ButtonKind, CardRow, Paint, card, icon_row, modal_section_with, modal_sheet, pressable_row,
    row_switch, section,
};
use super::super::icons::*;
use super::super::lists::row_button;
use super::super::{Request, Ui};
use crate::cantrip::config::{Config as CantripConfig, set_transcription_fallback};
use crate::cantrip::health;
use crate::desktop::i18n::tr;
use crate::transcription::find_installed_local_fallback;
use crate::transcription::models::TranscriptionModelId;

const CANTRIP_PICKER_WIDTH: f32 = 520.0;

#[cfg_attr(test, allow(dead_code))]
pub(super) fn modal(ui: &Ui, p: Paint) -> Vec<El> {
    let c = &p.k.c;
    let cfg = CantripConfig::load_cached_for_ui();
    let keys = health::key_readiness();
    let active_model = ui.settings.transcription.model;
    let language = ui.settings.transcription.language.clone();

    let header = row()
        .key("picker-header")
        .h(56.0)
        .pl(24.0)
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .child(
            text("Speech model")
                .key("title")
                .role("heading")
                .level(2)
                .font(p.k.ty.body_medium)
                .color(p.text())
                .grow(1.0),
        )
        .child(
            IconButton::new(p.k.glyph.close)
                .variant(IconButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .label(tr("Close"))
                .on_press(super::close)
                .build(p.k)
                .key("close-picker"),
        );

    let cloud_action = |key: &'static str, id: TranscriptionModelId, lang: String| {
        if active_model == id {
            text("Active")
                .key(key)
                .font(p.k.ty.ui_medium)
                .color(p.k.c.bg_accent)
        } else {
            let kind = if id == TranscriptionModelId::GeminiTranscribe1 {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            row_button(p, key, "Use", kind, move |ui: &mut Ui, _| {
                ui.send(Request::ChooseModel {
                    model: id,
                    language: lang.clone(),
                });
                super::close(ui);
            })
        }
    };

    let cloud_card = section(
        p,
        "cantrip-cloud-models",
        "Cloud transcription",
        vec![
            CardRow::from(icon_row(
                p,
                "cloud-gemini",
                &WAVE,
                "Gemini Transcribe 1",
                Some("Google native STT · ~700 ms · custom vocabulary"),
                cloud_action(
                    "use-gemini",
                    TranscriptionModelId::GeminiTranscribe1,
                    language.clone(),
                ),
            )),
            CardRow::from(icon_row(
                p,
                "cloud-openrouter",
                &SPARKLES,
                "OpenRouter Audio",
                Some("google/gemini-3.8-flash · OpenRouter ZDR"),
                cloud_action(
                    "use-openrouter",
                    TranscriptionModelId::OpenRouterAudio,
                    language.clone(),
                ),
            )),
        ],
    );

    let fb_or = cfg.transcription.fallback_openrouter;
    let fb_local = cfg.transcription.fallback_local;
    let local_ready = find_installed_local_fallback(&language);
    let local_desc = match local_ready {
        Some((_, ref name)) => format!("Fall back to {name} when offline"),
        None => "No local model downloaded yet (use Browse local models below)".to_owned(),
    };

    let fallback_card = modal_section_with(
        p,
        "cantrip-stt-failover",
        "Failover chain",
        text(if fb_or && fb_local {
            "Gemini -> OpenRouter -> Local"
        } else if fb_or {
            "Gemini -> OpenRouter"
        } else if fb_local {
            "Cloud -> Local"
        } else {
            "Primary only"
        })
        .key("failover-summary")
        .font(p.k.ty.small)
        .color(p.muted()),
        vec![
            CardRow::from(
                pressable_row(
                    icon_row(
                        p,
                        "fallback-openrouter-row",
                        &REFRESH,
                        "OpenRouter fallback",
                        Some("Try OpenRouter Audio automatically if Gemini fails or times out"),
                        row_switch(p, fb_or),
                    ),
                    fb_or,
                )
                .on_press(move |ui: &mut Ui| {
                    let Some(path) = CantripConfig::path() else {
                        ui.error = Some("Cantrip config path is unavailable".into());
                        return;
                    };
                    if let Err(err) = set_transcription_fallback(&path, !fb_or, fb_local) {
                        ui.error = Some(format!("{err:#}"));
                    }
                }),
            ),
            CardRow::from(
                pressable_row(
                    icon_row(
                        p,
                        "fallback-local-row",
                        &FOLDER,
                        "Local offline fallback",
                        Some(&local_desc),
                        row_switch(p, fb_local),
                    ),
                    fb_local,
                )
                .on_press(move |ui: &mut Ui| {
                    let Some(path) = CantripConfig::path() else {
                        ui.error = Some("Cantrip config path is unavailable".into());
                        return;
                    };
                    if let Err(err) = set_transcription_fallback(&path, fb_or, !fb_local) {
                        ui.error = Some(format!("{err:#}"));
                    }
                }),
            ),
        ],
    );

    let key_status = match (keys.gemini_ok, keys.openrouter_ok) {
        (true, true) => "Gemini & OpenRouter keys ready",
        (false, true) => "Gemini key missing · OpenRouter ready",
        (true, false) => "Gemini ready · OpenRouter key missing",
        (false, false) => "Both cloud keys missing",
    };

    let footer = card(
        p,
        "cantrip-local-escape",
        vec![CardRow::from(icon_row(
            p,
            "browse-local-row",
            &PANEL,
            "Offline local models",
            Some(key_status),
            row_button(
                p,
                "browse-local-models",
                "Browse local models…",
                ButtonKind::Secondary,
                |ui: &mut Ui, _| {
                    ui.picker.show_local_catalog = true;
                    ui.picker.view = super::View::All;
                },
            ),
        ))],
    );

    let body = col()
        .key("cantrip-picker-body")
        .px(24.0)
        .pb(24.0)
        .gap(20.0)
        .child(cloud_card)
        .child(fallback_card)
        .child(footer);

    let panel = col()
        .key("transcription-picker")
        .role("dialog")
        .label("Speech model")
        .w(CANTRIP_PICKER_WIDTH)
        .radius(p.k.radius.xl)
        .fill(c.bg_base)
        .border(p.hair, c.border_weak)
        .padding(p.hair)
        .clip_soft(0.0)
        .on_press(|_: &mut Ui| {})
        .child(header)
        .child(body);

    Vec::from(modal_sheet(p, "picker", panel, super::close))
}
