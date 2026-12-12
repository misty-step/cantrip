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
    ui: &Ui,
    entry: &HistoryEntry,
    p: Paint,
    comparing: bool,
) -> El {
    let changed = entry.raw_text.trim() != entry.final_text.trim();
    let mut body = col().key("detail-body").gap(16.0);
    if let Some(fallback) = entry
        .processing
        .as_ref()
        .and_then(|processing| processing.fallback.as_deref())
    {
        body = body.child(error_panel(
            p,
            "history-entry-fallback",
            tr("Fallback used"),
            fallback,
            Tone::Warning,
        ));
    }
    if ui.cantrip_shell() && !entry.raw_text.trim().is_empty() && entry.error.is_none() {
        body = body.children(cleanup_section(ui, p, entry.id));
    }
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

pub(super) const CLEANUP: &str = "Cantrip cleanup";

fn cleanup_enabled(ui: &Ui) -> bool {
    use crate::cantrip::config::{PostProcMode, PostProcProvider};
    let cfg = ui.cantrip_config().post_processing;
    cfg.enabled && cfg.provider != PostProcProvider::None && cfg.mode != PostProcMode::Raw
}

/// Retrying cleanup only sends text. The original survives until Replace is
/// explicitly pressed, and remains a version after that.
fn cleanup_section(ui: &Ui, p: Paint, id: u64) -> Option<El> {
    let again = ui
        .history
        .again
        .as_ref()
        .filter(|job| job.id == id && job.model == CLEANUP);
    let busy = ui
        .history
        .again
        .as_ref()
        .is_some_and(|job| job.worker.is_some());
    use crate::cantrip::catalog::{Provider, cleanup_provider};
    let cfg = ui.cantrip_config();
    let provider = match cleanup_provider(cfg.post_processing.effective_target().0) {
        Provider::Gemini => "Gemini",
        Provider::OpenRouter => "OpenRouter",
    };
    let mut section = col().key("cleanup").gap(8.0);
    if again.is_some_and(|job| job.worker.is_some()) {
        section = section.child(ld::meta_text(
            p,
            &format!("{provider} · {}…", tr("Processing")),
        ));
    } else if !busy && cleanup_enabled(ui) {
        section = section.child(
            row()
                .key("cleanup-head")
                .center_y()
                .gap(8.0)
                .child(small_button(
                    p,
                    "retry-cleanup",
                    tr("Retry cleanup"),
                    move |ui, _| retry_cleanup(ui, id),
                ))
                .child(ld::meta_text(
                    p,
                    &format!("{} → {provider}", tr("Raw transcript")),
                )),
        );
    } else if again.is_none() {
        return None;
    }
    Some(again_result(section, again, id, p))
}

fn retry_cleanup(ui: &mut Ui, id: u64) {
    if !ui.live()
        || !cleanup_enabled(ui)
        || ui
            .history
            .again
            .as_ref()
            .is_some_and(|job| job.worker.is_some())
    {
        return;
    }
    let Some(entry) = ui
        .history
        .entry(id)
        .filter(|e| !e.raw_text.trim().is_empty())
    else {
        return;
    };
    let raw = entry.raw_text.clone();
    let language = entry.language.clone();
    ui.history.pending = None;
    let (sender, receiver) = channel();
    let waker = ui.modes.waker.clone();
    let started = std::thread::Builder::new()
        .name("cantrip-cleanup-again".into())
        .spawn(move || {
            let _ = sender.send(
                crate::cantrip::retry_cleanup(id, &raw, language.as_deref())
                    .map(|(text, receipt)| (text, Some(receipt))),
            );
            if let Some(waker) = waker {
                waker();
            }
        });
    ui.history.again = Some(Again {
        id,
        model: CLEANUP.to_owned(),
        language: None,
        processing: None,
        worker: started.is_ok().then_some(receiver),
        result: started.err().map(|error| Err(error.to_string())),
        copied: false,
    });
}
