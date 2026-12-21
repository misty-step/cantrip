//! Settings reads a snapshot. Only explicit model and effort presses save it.
use super::*;
use crate::cantrip::{
    catalog::{self, Model, Provider, Task},
    config::{self, Config, PostProcessingConfig},
};
use crate::rune_ui::{Menu, picker};
use rune_kit::{MenuItem, Placement};

pub(super) struct Route {
    pub name: String,
    pub detail: String,
    pub missing: bool,
    alternative: Option<Model>,
}

impl Route {
    pub fn new(ui: &Ui, provider: Provider, task: Task, saved: &str) -> Self {
        let (missing, alternative) = if ui.live() {
            let wake = ui.modes.waker.clone();
            catalog::warm(provider, move || {
                if let Some(wake) = wake {
                    wake();
                }
            });
            (
                catalog::unavailable(provider, task, saved),
                catalog::replacement(provider, task, saved),
            )
        } else {
            let fixture = picker::catalog_fixture(provider);
            (
                fixture.unavailable(task, saved),
                fixture.replacement(task, saved),
            )
        };
        let source = match provider {
            Provider::Gemini => "Google",
            Provider::OpenRouter => "OpenRouter",
        };
        let automatic = saved.is_empty();
        let name = if automatic {
            alternative
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| tr("Automatic").into())
        } else {
            let name = if ui.live() {
                catalog::name(provider, saved)
            } else {
                picker::catalog_fixture(provider)
                    .eligible(task)
                    .into_iter()
                    .find(|m| m.id == saved)
                    .map(|m| m.name)
            };
            name.unwrap_or_else(|| catalog::display_name(saved).into())
        };
        let role = match task {
            Task::Speech => tr("Speech"),
            Task::Cleanup => tr("Cleanup"),
        };
        let detail = if automatic && alternative.is_some() {
            format!("{} · {source}", tr("Automatic"))
        } else {
            format!("{role} · {source}")
        };
        Self {
            name,
            detail,
            missing,
            alternative,
        }
    }

    pub fn notice(&self, p: Paint, mode: Option<PostProcMode>) -> Option<El> {
        if !self.missing {
            return None;
        }
        let key = if mode.is_some() {
            "replace-cleanup"
        } else {
            "replace-speech"
        };
        let mut notice = col().key(format!("{key}-notice")).mt(8.).gap(4.).child(
            text(tr("Saved model unavailable"))
                .role("status")
                .key("warning")
                .font(p.k.ty.body_medium)
                .color(p.warning())
                .wrap(),
        );
        if let Some(model) = self.alternative.clone() {
            let label = tr_fill("Use {} instead", &model.name);
            notice = notice.child(
                paper::action()
                    .key(key)
                    .role("button")
                    .label(&label)
                    .focusable(true)
                    .focus_ring(2., 0., p.k.c.border_focus)
                    .min_h(44.)
                    .px(12.)
                    .py(8.)
                    .center_y()
                    .radius(p.k.radius.md)
                    .border(1., p.k.c.border_base)
                    .hover(p.k.c.surface_hover)
                    .press(p.k.c.pressed)
                    .on_press(move |ui: &mut Ui| {
                        if !picker::save_model(ui, &model, mode) {
                            ui.error = Some(tr("Could not save model").into());
                        }
                    })
                    .child(
                        text(label)
                            .key("action")
                            .font(p.k.ty.body_medium)
                            .color(p.text())
                            .wrap_anywhere()
                            .shrink()
                            .a11y_hidden(),
                    ),
            );
        }
        Some(notice)
    }
}

fn save_effort(ui: &mut Ui, mode: PostProcMode, model: &str, level: &str) {
    ui.open = None;
    let pp = ui.cantrip_config().post_processing;
    if mode != pp.mode || !levels(ui, model).contains(&level) {
        return;
    }
    let mut clean = pp.clean.clone();
    let mut elevate = pp.elevate.clone();
    let editor = match mode {
        PostProcMode::Raw => return,
        PostProcMode::Clean => &mut clean,
        PostProcMode::Elevate => &mut elevate,
    };
    editor.reasoning.insert(model.into(), level.into());
    if !ui.live() {
        ui.preview_config.post_processing.clean = clean;
        ui.preview_config.post_processing.elevate = elevate;
    } else if Config::path()
        .is_none_or(|path| config::save_editors(&path, &pp, &clean, &elevate).is_err())
    {
        ui.error = Some(tr("Could not save model").into());
    }
}

fn levels(ui: &Ui, model: &str) -> Vec<&'static str> {
    if ui.live() {
        catalog::levels(model)
    } else {
        picker::catalog_fixture(catalog::cleanup_provider(model)).levels(catalog::display_id(model))
    }
}

fn level_label(effort: &str) -> &'static str {
    match effort {
        "none" => tr("Off"),
        "minimal" => tr("Minimal"),
        "low" => tr("Low"),
        "medium" => tr("Medium"),
        "high" => tr("High"),
        "xhigh" => tr("Extra high"),
        "max" => tr("Maximum"),
        _ => tr("Default"),
    }
}

const EFFORT_WIDTH: f32 = 144.;

pub(super) fn effort(
    ui: &Ui,
    p: Paint,
    pp: &PostProcessingConfig,
    route: &Route,
    layer: &mut Vec<El>,
) -> El {
    let (active, configured, _) = pp.effective_target();
    let model = if active.is_empty() {
        route
            .alternative
            .as_ref()
            .map(Model::selection)
            .unwrap_or_default()
    } else {
        active.to_owned()
    };
    let effort = pp
        .editor()
        .and_then(|e| e.reasoning.get(&model))
        .map_or(configured, String::as_str);
    let primary = selector(ui, p, pp.mode, &model, effort, false, layer);
    primary.unwrap_or_else(|| {
        col()
            .key("reasoning-unavailable")
            .w(EFFORT_WIDTH)
            .min_h(72.)
            .radius(p.k.radius.lg)
            .border(p.hair, p.k.c.border_muted)
            .px(12.)
            .justify_center()
            .gap(2.)
            .child(
                text(tr("Unavailable"))
                    .key("value")
                    .font(cantrip_theme::MODEL)
                    .color(p.muted())
                    .truncate(),
            )
            .child(
                text(tr("Reasoning effort"))
                    .key("label")
                    .font(p.description())
                    .color(p.muted())
                    .truncate(),
            )
    })
}

pub(super) fn backup(
    ui: &Ui,
    p: Paint,
    pp: &PostProcessingConfig,
    layer: &mut Vec<El>,
) -> Option<El> {
    let (model, effort, _) = pp.effective_fallback_target()?;
    let selector = selector(ui, p, pp.mode, model, effort, true, layer)?;
    Some(
        row()
            .key("backup-route")
            .gap(8.)
            .center_y()
            .mt(8.)
            .child(
                col()
                    .key("label")
                    .w(0.)
                    .grow(1.)
                    .child(
                        text(catalog::display_name(model))
                            .key("title")
                            .font(p.label())
                            .color(p.text())
                            .truncate(),
                    )
                    .child(
                        text(tr("Backup"))
                            .key("detail")
                            .font(p.description())
                            .color(p.muted()),
                    ),
            )
            .child(selector),
    )
}

fn selector(
    ui: &Ui,
    p: Paint,
    mode: PostProcMode,
    model: &str,
    effort: &str,
    backup: bool,
    layer: &mut Vec<El>,
) -> Option<El> {
    let levels = levels(ui, model);
    if levels.is_empty() {
        return None;
    }
    let key = if backup {
        "backup-effort"
    } else {
        "primary-effort"
    };
    let selected = if levels.contains(&effort) {
        effort
    } else {
        "default"
    };
    let name = format!("{} · {model}", tr("Reasoning effort"));
    let trigger = super::deck::field(
        p,
        &format!("{key}-field-trigger"),
        &name,
        level_label(selected),
        tr("Reasoning effort"),
    )
    .w(EFFORT_WIDTH)
    .a11y_value(level_label(selected))
    .on_press(move |ui: &mut Ui| s::toggle_menu(ui, Menu::Pick(key)));
    let mut menu = rune_kit::Menu::new(key)
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .gutter(4.)
        .min_width(EFFORT_WIDTH)
        .open(ui.open == Some(Menu::Pick(key)))
        .on_close(|ui: &mut Ui| ui.open = None);
    if ui.open != Some(Menu::Pick(key)) {
        return Some(menu.build(p.k, layer));
    }
    for level in levels {
        let id = model.to_owned();
        menu = menu.item(
            MenuItem::new(level_label(level))
                .checked(level == selected)
                .on_select(move |ui: &mut Ui| save_effort(ui, mode, &id, level)),
        );
    }
    let mut kit = p.k.clone();
    kit.metrics.popup_row = Some(rune_kit::PopupRowMetrics {
        height: 44.,
        ..rune_kit::PopupRowMetrics::kit(p.k)
    });
    Some(menu.build(&kit, layer))
}
