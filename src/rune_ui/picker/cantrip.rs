//! Speech and cleanup use the same provider picker. Only an explicit choice
//! writes settings. Discovery is read-only and lives for the duration of a sheet.
mod discovery;
pub(super) use discovery::start;
pub(in crate::rune_ui) use discovery::{State, fixture, poll, save_model};
use discovery::{choose, refresh};

use crate::cantrip::{
    catalog::{self, Failure, Model, Provider, Task},
    config::{self, Config},
};
use crate::desktop::i18n::tr;
use crate::rune_ui::{
    Request, Ui,
    controls::{self, ButtonKind, Paint, modal_sheet, pressable_row, row_switch, status_dot},
    icons::*,
    list_detail::fit_scroll_body,
    lists::row_button,
    paper::rule,
};
use crate::transcription::models::TranscriptionModelId;
use rune::{El, TextEdit, Tx, col, icon, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, TextInput};
const PAGE: usize = 40;

fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Gemini => "Gemini",
        Provider::OpenRouter => "OpenRouter",
    }
}

fn search(state: &State, p: Paint) -> El {
    TextInput::new(&state.query)
        .placeholder(tr("Search models"))
        .leading_icon(p.k.glyph.search)
        .width(None)
        .on_edit(|ui: &mut Ui| &mut ui.picker.catalog.query)
        .on_change(|ui: &mut Ui, tx: &mut Tx| {
            ui.picker.catalog.limit = PAGE;
            ui.picker.catalog.highlight = Default::default();
            tx.scroll_into_view("model-0")
        })
        .on_key(|ui: &mut Ui, event: &rune::KeyEvent, tx: &mut Tx| {
            let state = &mut ui.picker.catalog;
            let n = state.matches().len();
            let query = &state.query.text;
            if !state.highlight.key(&event.key, query, n) {
                return false;
            }
            if let Some(i) = state.highlight.index(query, n) {
                state.limit = state.limit.max(i + 1);
                tx.scroll_into_view(format!("model-{i}"));
            }
            true
        })
        .on_submit(|ui: &mut Ui, _: &mut Tx| {
            let state = &ui.picker.catalog;
            let hits = state.matches();
            if let Some(i) = state.highlight.index(&state.query.text, hits.len()) {
                let model = hits[i].clone();
                choose(ui, &model);
            }
        })
        .build(p.k)
        .key("model-search")
        .min_h(44.)
}

fn filters(state: &State, p: Paint, narrow: bool) -> El {
    let c = &p.k.c;
    let mut bar = row()
        .key("sources")
        .role("radiogroup")
        .label(tr("Provider"))
        .focus_group()
        .focus_follows()
        .gap(4.)
        .center_y();
    for filter in [None, Some(Provider::Gemini), Some(Provider::OpenRouter)] {
        let selected = state.filter == filter;
        let source = state.sources.iter().find(|s| Some(s.provider) == filter);
        let (suffix, problem) = match source.map(|s| &s.result) {
            None => (String::new(), false),
            Some(None) => ("…".into(), false),
            Some(Some(Ok(models))) => (models.len().to_string(), false),
            Some(Some(Err(failure))) => (
                match failure {
                    Failure::MissingKey => tr("No key"),
                    Failure::Rejected => tr("Key rejected"),
                    Failure::Offline => tr("Offline"),
                    Failure::RateLimited => tr("Rate limited"),
                    Failure::Unavailable => tr("Unavailable"),
                }
                .to_owned(),
                true,
            ),
        };
        let label = filter.map(provider_name).unwrap_or_else(|| tr("All"));
        let mut tab = if narrow {
            col().center()
        } else {
            row().center_y()
        };
        tab = tab
            .key(match filter {
                None => "models-all",
                Some(Provider::Gemini) => "models-gemini",
                Some(Provider::OpenRouter) => "models-openrouter",
            })
            .role("radio")
            .label(label)
            .a11y_value(suffix.clone())
            .checked(selected)
            .focus_selected(selected)
            .focusable(true)
            .focus_ring(2., 0., c.border_focus)
            .radius(999.)
            .px(if narrow { 8. } else { 12. })
            .min_w(44.)
            .min_h(44.)
            .gap(if narrow { 2. } else { 8. })
            .shrink()
            .hover(c.hover)
            .press(c.pressed)
            .on_press_tx(move |ui: &mut Ui, tx| {
                ui.picker.catalog.filter = filter;
                ui.picker.catalog.highlight = Default::default();
                ui.picker.catalog.limit = PAGE;
                tx.scroll_into_view("model-0");
            })
            .child(
                text(label)
                    .key("name")
                    .font(p.k.ty.body_medium)
                    .color(if selected { c.text_contrast } else { p.muted() })
                    .a11y_hidden(),
            );
        if !suffix.is_empty() {
            tab = tab.child(
                text(suffix)
                    .key("status")
                    .font(p.description())
                    .color(if selected {
                        c.text_contrast
                    } else if problem {
                        p.warning()
                    } else {
                        p.muted()
                    })
                    .truncate()
                    .a11y_hidden(),
            );
        }
        if selected {
            tab = tab.fill(c.bg_contrast);
        }
        bar = bar.child(tab);
    }
    bar
}

fn result_row(
    p: Paint,
    i: usize,
    model: &Model,
    active: bool,
    highlighted: bool,
    narrow: bool,
) -> El {
    let c = &p.k.c;
    let name = &model.name;
    let provider = provider_name(model.provider);
    let selection = model.clone();
    let mut entry = row()
        .key(format!("model-{i}"))
        .role("button")
        .label(format!("{name}, {provider}"))
        .a11y_value(if active {
            format!("{}, {}", model.id, tr("Active"))
        } else {
            model.id.clone()
        })
        .focusable(true)
        .focus_ring(2., 0., c.border_focus)
        .px(12.)
        .min_h(58.)
        .py(8.)
        .gap(16.)
        .center_y()
        .radius(p.k.radius.md)
        .hover(c.hover)
        .press(c.pressed)
        .on_press(move |ui: &mut Ui| choose(ui, &selection))
        .child(
            col()
                .key("identity")
                .grow(1.)
                .shrink()
                .gap(2.)
                .child(
                    text(name.clone())
                        .key("name")
                        .font(p.k.ty.body_medium)
                        .color(p.text())
                        .wrap_anywhere()
                        .a11y_hidden(),
                )
                .child(
                    text(model.id.clone())
                        .key("id")
                        .font(p.description().mono())
                        .color(p.muted())
                        .wrap_anywhere()
                        .a11y_hidden(),
                ),
        );
    if highlighted {
        entry = entry.fill(c.layer_02);
    }
    let mut source = if narrow {
        col().gap(4.)
    } else {
        row().center_y().gap(16.)
    };
    if active {
        source = source.child(
            row()
                .key("active")
                .gap(8.)
                .center_y()
                .a11y_hidden()
                .child(status_dot(c.bg_accent))
                .child(
                    text(tr("Active"))
                        .key("text")
                        .font(p.description())
                        .color(p.text()),
                ),
        );
    }
    entry.child(
        source.child(
            text(provider)
                .key("provider")
                .font(p.description())
                .color(p.muted())
                .a11y_hidden(),
        ),
    )
}

fn results(p: Paint, state: &State, narrow: bool) -> El {
    let matches = state.matches();
    let mut body = col().key("model-results").px(12.).py(8.);
    let selected = state.highlight.index(&state.query.text, matches.len());
    for (i, model) in matches.iter().take(state.limit).enumerate() {
        let active = state.active.as_ref() == Some(&model.selection());
        let highlighted = selected == Some(i) && (i > 0 || !state.query.text.is_empty());
        body = body.child(result_row(p, i, model, active, highlighted, narrow));
    }
    if matches.is_empty() {
        let loading = state.sources.iter().any(|s| {
            state.filter.is_none_or(|provider| provider == s.provider) && s.result.is_none()
        });
        let mut visible = state
            .sources
            .iter()
            .filter(|s| state.filter.is_none_or(|provider| provider == s.provider));
        let needs_key = visible
            .clone()
            .all(|s| matches!(s.result, Some(Err(Failure::MissingKey | Failure::Rejected))));
        let failed = visible.all(|s| matches!(s.result, Some(Err(_))));
        let msg = if loading {
            tr("Finding models…")
        } else if needs_key {
            tr("Check your API key and refresh")
        } else if failed {
            tr("Model list unavailable. Try refreshing.")
        } else if !state.query.text.trim().is_empty() {
            tr("No matching items")
        } else {
            tr("No compatible models")
        };
        body = body.child(
            text(msg)
                .key("empty")
                .font(p.k.ty.body)
                .color(p.muted())
                .mt(24.)
                .self_center(),
        );
        if needs_key && !loading {
            body = body.child(
                crate::rune_ui::api_keys::entry(p, "picker-api-keys")
                    .self_center()
                    .mt(8.),
            );
        }
    } else if matches.len() > state.limit {
        body = body.child(
            row_button(
                p,
                "more-models",
                tr("Show more"),
                ButtonKind::Secondary,
                |ui, _| ui.picker.catalog.limit += PAGE,
            )
            .self_center(),
        );
    }
    fit_scroll_body(p.k, "models-scroll", body).grow(1.)
}

fn footer(ui: &Ui, p: Paint, speech: bool) -> El {
    let mut foot = col().key("footer").px(24.).py(12.).gap(8.);
    if let Some(message) = ui.picker.catalog.message {
        foot = foot.child(
            text(message)
                .key("save-error")
                .role("alert")
                .font(p.k.ty.body)
                .color(p.danger())
                .wrap(),
        );
    }
    if speech {
        let enabled = ui.cantrip_config().transcription.fallback_openrouter;
        let label = tr("OpenRouter fallback");
        foot = foot.child(
            pressable_row(
                row()
                    .key("fallback-openrouter-row")
                    .label(label)
                    .focus_ring(2., 0., p.k.c.border_focus)
                    .radius(p.k.radius.sm)
                    .hover(p.k.c.hover)
                    .press(p.k.c.pressed)
                    .h(44.)
                    .mx(-8.)
                    .px(8.)
                    .center_y()
                    .gap(12.)
                    .child(
                        text(label)
                            .key("title")
                            .font(p.k.ty.body_medium)
                            .color(p.text())
                            .grow(1.)
                            .a11y_hidden(),
                    )
                    .child(row_switch(p, enabled)),
                enabled,
            )
            .on_press(move |ui: &mut Ui| {
                if !ui.live() {
                    return;
                }
                let saved = Config::path().is_some_and(|path| {
                    config::set_transcription_fallback(&path, !enabled).is_ok()
                });
                ui.picker.catalog.message = (!saved).then(|| tr("Could not save model"));
            }),
        );
    }
    let mut lower = row().key("backup").center_y().gap(12.).child(
        text(ui.offline_status())
            .key("failover-summary")
            .font(p.description())
            .color(p.muted())
            .grow(1.)
            .shrink()
            .wrap(),
    );
    if speech {
        lower = lower.child(row_button(
            p,
            "browse-local-models",
            tr("Local models"),
            ButtonKind::Secondary,
            |ui, _| {
                ui.picker.show_local_catalog = true;
                ui.picker.view = super::View::All;
            },
        ));
    }
    foot.child(lower)
}

pub(super) fn modal(ui: &Ui, p: Paint, width: f32) -> Vec<El> {
    let c = &p.k.c;
    let state = &ui.picker.catalog;
    let speech = state.cleanup.is_none();
    let (title, glyph, hint) = if speech {
        (
            tr("Speech model"),
            &WAVE,
            tr("Cloud transcription sends audio to the selected provider."),
        )
    } else {
        (
            tr("Cleanup model"),
            &CANTRIP_EDIT,
            tr("Cloud cleanup sends text to the selected provider."),
        )
    };
    let head = row()
        .key("picker-header")
        .center_y()
        .gap(8.)
        .child(
            icon(glyph, 20.)
                .key("icon")
                .color(c.icon_accent)
                .a11y_hidden(),
        )
        .child(
            text(title)
                .key("title")
                .role("heading")
                .level(2)
                .font(p.title())
                .color(p.text())
                .grow(1.)
                .shrink()
                .wrap(),
        )
        .child(
            IconButton::new(&REFRESH)
                .variant(IconButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .label(tr("Refresh"))
                .on_press(refresh)
                .build(p.k)
                .key("refresh-catalog")
                .size(44., 44.),
        )
        .child(
            IconButton::new(p.k.glyph.close)
                .variant(IconButtonVariant::Ghost)
                .control_size(ControlSize::Regular)
                .label(tr("Close"))
                .on_press(super::close)
                .build(p.k)
                .key("close-picker")
                .size(44., 44.),
        );
    let panel = col()
        .key("transcription-picker")
        .role("dialog")
        .label(title)
        .w(600_f32.min(width))
        .h(584.)
        .radius(p.k.radius.xl)
        .fill(c.bg_base)
        .border(p.hair, c.border_base)
        .padding(p.hair)
        .clip_soft(0.)
        .on_press(|_: &mut Ui| {})
        .child(
            col()
                .key("tools")
                .px(24.)
                .pt(16.)
                .pb(12.)
                .gap(12.)
                .child(head)
                .child(
                    text(hint)
                        .key("hint")
                        .font(p.description())
                        .color(p.muted())
                        .wrap(),
                )
                .child(search(state, p))
                .child(filters(state, p, width < 500.)),
        )
        .child(rule(p, "models-top"))
        .child(results(p, state, width < 500.))
        .child(rule(p, "models-bottom"))
        .child(footer(ui, p, speech));
    Vec::from(modal_sheet(p, "picker", panel, super::close))
}
