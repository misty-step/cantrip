//! Cantrip-specific History row & detail rendering helpers:
//! failed-entry persistence, fallback warning badges, and cloud-first retry order.

use super::super::controls::Paint;
use super::super::lists::{Tone, error_panel, section_label};
use super::*;

pub(in crate::rune_ui::history) fn entry_list_fields(
    entry: &HistoryEntry,
    p: Paint,
) -> (String, String, Option<rune::Color>) {
    if entry.error.is_some() {
        let title = if entry.has_recording() {
            "Failed dictation · audio saved".to_owned()
        } else {
            "Failed dictation".to_owned()
        };
        let meta = entry
            .application
            .as_ref()
            .map_or_else(|| "Failed".to_owned(), |app| format!("Failed · {app}"));
        return (title, meta, Some(p.danger()));
    }
    let has_fallback = entry
        .processing
        .as_ref()
        .and_then(|processing| processing.fallback.as_ref())
        .is_some();
    let mut meta = tr(entry.kind.label()).to_string();
    if entry.cancelled {
        meta.push_str(" · ");
        meta.push_str(tr("Cancelled"));
    } else if let Some(application) = &entry.application {
        meta.push_str(" · ");
        meta.push_str(application);
    }
    if has_fallback {
        meta.push_str(" · Fallback");
    }
    let ink = if entry.cancelled {
        Some(p.faint())
    } else if has_fallback {
        Some(p.warning())
    } else {
        None
    };
    (entry.final_text.replace('\n', " "), meta, ink)
}

pub(in crate::rune_ui::history) fn installed_models_cloud_first(
    ui: &Ui,
) -> Vec<(TranscriptionModelId, std::borrow::Cow<'static, str>)> {
    let mut models: Vec<_> = crate::transcription::models::all_models()
        .into_iter()
        .filter(|model| model.available())
        .filter(|model| {
            let selection = ui.settings.transcription_for_model(model.id);
            crate::transcription::models::is_installed(model, &selection.language)
        })
        .map(|model| {
            let cloud_rank = match model.id {
                TranscriptionModelId::GeminiTranscribe1 => 0,
                TranscriptionModelId::OpenRouterAudio => 1,
                _ => 2,
            };
            (cloud_rank, model.id, model.name.clone())
        })
        .collect();
    models.sort_by_key(|(rank, _, _)| *rank);
    models.into_iter().map(|(_, id, name)| (id, name)).collect()
}

pub(in crate::rune_ui::history) fn append_detail_body(
    entry: &HistoryEntry,
    p: Paint,
    comparing: bool,
) -> El {
    let changed = entry.raw_text.trim() != entry.final_text.trim();
    let mut body = col().key("detail-body").gap(20.0);
    if let Some(err) = &entry.error {
        body = body.child(error_panel(
            p,
            "history-entry-error",
            "Dictation failed",
            err,
            Tone::Danger,
        ));
    } else if comparing {
        body = body.child(actions::compare(p, entry));
    } else {
        body = body.child(
            text(entry.final_text.clone())
                .key("final")
                .font(p.k.ty.body)
                .color(p.text())
                .wrap(),
        );
    }
    if let Some(fallback) = entry
        .processing
        .as_ref()
        .and_then(|processing| processing.fallback.as_deref())
    {
        body = body.child(error_panel(
            p,
            "history-entry-fallback",
            "Fallback used",
            fallback,
            Tone::Warning,
        ));
    }
    if changed && !comparing && entry.error.is_none() {
        body = body.child(
            col()
                .key("raw")
                .gap(6.0)
                .child(section_label(p, "label", tr("Raw transcript")))
                .child(
                    text(entry.raw_text.clone())
                        .key("value")
                        .font(p.k.ty.body)
                        .color(p.muted())
                        .wrap(),
                ),
        );
    }
    body
}
