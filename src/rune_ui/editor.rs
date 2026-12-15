//! Plain text editing for Clean and Elevate. The tab is local to this
//! sheet. Neither opening a tab nor changing its draft changes dictation.

use super::controls::{self, ButtonKind, METRICS, ModalWidth, Paint};
use super::{Menu, Modal, Ui, settings};
use crate::cantrip::catalog;
use crate::cantrip::config::{self, Config, EditorSettings, PostProcMode, PostProcessingConfig};
use crate::cantrip::postproc::reasoning;
use crate::desktop::i18n::tr;
use rune::{El, TextEdit, col, row, text};
use rune_kit::TextArea;

pub(super) struct Editor {
    before: PostProcessingConfig,
    drafts: [Draft; 2],
    active: usize,
    save_failed: bool,
    cloud: bool,
}

struct Draft {
    mode: PostProcMode,
    original: String,
    prompt: TextEdit,
    models: Vec<Model>,
}

struct Model {
    id: String,
    original: usize,
    selected: usize,
    backup: bool,
}

impl Draft {
    fn new(before: &PostProcessingConfig, mode: PostProcMode) -> Self {
        let pp = PostProcessingConfig {
            mode,
            ..before.clone()
        };
        let original = pp.prompt().to_owned();
        let primary = pp.effective_target();
        let models = std::iter::once(primary)
            .chain(pp.effective_fallback_target())
            .enumerate()
            .filter_map(|(idx, (id, effort, _))| {
                let levels = reasoning::levels(id);
                let selected = levels
                    .iter()
                    .position(|level| *level == effort)
                    .unwrap_or(0);
                (!levels.is_empty()).then(|| Model {
                    id: id.to_owned(),
                    original: selected,
                    selected,
                    backup: idx == 1,
                })
            })
            .collect();
        Self {
            mode,
            prompt: TextEdit::new(&original),
            original,
            models,
        }
    }

    fn changed(&self) -> bool {
        self.prompt.text.trim() != self.original
            || self.models.iter().any(|m| m.selected != m.original)
    }

    fn apply(&self, before: &EditorSettings, shared: &str) -> EditorSettings {
        let mut settings = before.clone();
        let prompt = self.prompt.text.trim();
        if prompt != self.original {
            settings.prompt = if prompt == self.mode.default_prompt() {
                (!shared.trim().is_empty()).then(String::new)
            } else {
                Some(prompt.to_owned())
            };
        }
        for model in &self.models {
            if model.selected != model.original {
                let effort = reasoning::levels(&model.id)[model.selected];
                settings
                    .reasoning
                    .insert(model.id.clone(), effort.to_owned());
            }
        }
        settings
    }
}

impl Editor {
    fn new(cfg: Config) -> Self {
        let cloud = cfg.allows_cloud_text();
        let before = cfg.post_processing;
        Self {
            active: usize::from(before.mode == PostProcMode::Elevate),
            drafts: [
                Draft::new(&before, PostProcMode::Clean),
                Draft::new(&before, PostProcMode::Elevate),
            ],
            before,
            save_failed: false,
            cloud,
        }
    }

    fn valid(&self) -> bool {
        self.drafts.iter().all(|d| !d.prompt.text.trim().is_empty())
    }
}

pub(super) fn open(ui: &mut Ui) {
    let cfg = if ui.live() {
        let Some(config) = Config::path().and_then(|path| config::load_editors(&path).ok()) else {
            ui.error = Some(tr("Check config.toml before recording.").into());
            return;
        };
        config
    } else {
        ui.cantrip_config()
    };
    ui.open_modal(Modal::Editor);
    ui.editor = Some(Box::new(Editor::new(cfg)));
}

fn close(ui: &mut Ui) {
    ui.close_modal_if(Modal::Editor);
}

fn save(ui: &mut Ui) {
    let live = ui.live();
    let Some(editor) = &mut ui.editor else { return };
    if !editor.valid() || !editor.drafts.iter().any(Draft::changed) {
        return;
    }
    let pp = &editor.before;
    let clean = editor.drafts[0].apply(&pp.clean, &pp.prompt_override);
    let elevate = editor.drafts[1].apply(&pp.elevate, &pp.prompt_override);
    if !live {
        ui.preview_editors = [clean, elevate];
    } else if Config::path()
        .is_none_or(|path| config::save_editors(&path, pp, &clean, &elevate).is_err())
    {
        editor.save_failed = true;
        return;
    }
    close(ui);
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
        _ => tr("Model default"),
    }
}

fn model_rows(ui: &Ui, p: Paint, editor: &Editor, menus: &mut Vec<El>) -> El {
    let tab = editor.active;
    let draft = &editor.drafts[tab];
    let rows = draft
        .models
        .iter()
        .enumerate()
        .map(|(idx, model)| {
            let key = if model.backup {
                "backup-effort"
            } else {
                "primary-effort"
            };
            let title = catalog::display_name(&model.id);
            let levels = reasoning::levels(&model.id);
            let choices = levels
                .iter()
                .enumerate()
                .map(|(selected, level)| controls::Choice {
                    label: level_label(level).to_owned(),
                    detail: None,
                    selected: model.selected == selected,
                    choose: Box::new(move |ui| {
                        ui.open = None;
                        if let Some(editor) = &mut ui.editor {
                            editor.drafts[tab].models[idx].selected = selected;
                        }
                    }),
                })
                .collect();
            let name = format!("{} · {}", tr("Reasoning"), model.id);
            let select = controls::select(
                p,
                key,
                &name,
                level_label(levels[model.selected]),
                ui.open == Some(Menu::Pick(key)),
                choices,
                move |ui| settings::toggle_menu(ui, Menu::Pick(key)),
                menus,
            );
            controls::setting_row(
                p,
                &format!("{key}-row"),
                title,
                model.backup.then(|| tr("Backup")),
                select,
            )
        })
        .collect::<Vec<_>>();
    let hint = if !editor.cloud {
        tr("Cloud editing is off. Local models use their own reasoning settings.")
    } else if rows.is_empty() {
        tr("This model uses its own reasoning settings.")
    } else {
        tr("Higher levels can take longer. Some models ignore this setting.")
    };
    col()
        .key("reasoning")
        .gap(8.)
        .child(
            text(tr("Reasoning"))
                .key("heading")
                .font(p.strong())
                .color(p.text())
                .mx(METRICS.row_px),
        )
        .children((editor.cloud && !rows.is_empty()).then(|| controls::card(p, "models", rows)))
        .child(
            text(hint)
                .key("help")
                .font(p.description())
                .color(p.muted())
                .mx(METRICS.row_px)
                .wrap(),
        )
}

pub(super) fn modal(ui: &Ui, p: Paint) -> Vec<El> {
    let Some(editor) = ui.editor.as_deref() else {
        return Vec::new();
    };
    let mut menus = Vec::new();
    let tab = editor.active;
    let draft = &editor.drafts[tab];
    let title = tr("Prompts and reasoning");
    let switch = controls::segmented(
        p,
        "editor-style",
        &[tr("Clean"), tr("Elevate")],
        tab,
        |ui, index| {
            ui.open = None;
            if let Some(editor) = &mut ui.editor {
                editor.active = index;
            }
        },
    );
    let header = row()
        .key("header")
        .mx(METRICS.row_px)
        .center_y()
        .gap(16.)
        .child(
            text(title)
                .key("title")
                .font(p.title())
                .color(p.text())
                .grow(1.)
                .shrink()
                .wrap(),
        )
        .child(switch);
    let stock = draft.mode.default_prompt();
    let reset = if draft.prompt.text.trim() == stock {
        text(tr("Default"))
            .key("stock")
            .font(p.description())
            .color(p.muted())
    } else {
        controls::quiet_button(
            p,
            "reset-prompt",
            tr("Use default"),
            tr("Use default"),
            move |ui| {
                if let Some(editor) = &mut ui.editor {
                    editor.drafts[tab].prompt.replace_text(stock);
                }
            },
        )
        .mr(-8.)
    };
    let help = tr("Cantrip adds your vocabulary automatically.");
    let label = tr("Prompt");
    let field = TextArea::new(&draft.prompt)
        .label(label)
        .description(help)
        .auto_grow(7, 7)
        .scroll_bar(true)
        .reveal_caret_on_focus(true)
        .on_key(|ui: &mut Ui, event, _| {
            if event.key == rune::Key::Enter && (event.mods.cmd || event.mods.ctrl) {
                save(ui);
                return true;
            }
            false
        })
        // Rune treats plain Return as submission. Here the document is
        // multiline and only an explicit save should close the sheet.
        .on_submit(move |ui: &mut Ui, _| {
            if let Some(editor) = &mut ui.editor {
                editor.drafts[tab].prompt.insert(
                    "
",
                );
            }
        })
        .width(None)
        .wrap_anywhere()
        .invalid(draft.prompt.text.trim().is_empty())
        .on_edit(move |ui: &mut Ui| {
            &mut ui.editor.as_mut().expect("open editor").drafts[tab].prompt
        })
        .build(p.k)
        .key(if tab == 0 {
            "clean-prompt"
        } else {
            "elevate-prompt"
        });
    let prompt = col()
        .key("instructions")
        .mx(METRICS.row_px)
        .gap(8.)
        .child(
            row()
                .key("label")
                .min_h(28.)
                .center_y()
                .child(
                    text(label)
                        .key("heading")
                        .font(p.strong())
                        .color(p.text())
                        .grow(1.),
                )
                .child(reset),
        )
        .child(field)
        .child(
            text(help)
                .key("help")
                .font(p.description())
                .color(p.muted())
                .wrap(),
        );

    let mut body = vec![prompt, model_rows(ui, p, editor, &mut menus)];
    let error = if !editor.valid() {
        Some(tr(
            "Both prompts need text. Enter instructions or use the default.",
        ))
    } else if editor.save_failed {
        Some(tr(
            "Couldn’t save. Check config.toml for changes. Your drafts are still here.",
        ))
    } else {
        None
    };
    if let Some(error) = error {
        body.push(controls::note("prompt-error", error, p.danger()));
    }
    let panel = controls::modal_panel_under(
        p,
        "prompts-sheet",
        title,
        header,
        ModalWidth::Wide,
        vec![controls::modal_scroll_body(p, "prompts-body", body)],
        vec![
            controls::button(
                p,
                "cancel-prompts",
                tr("Cancel"),
                ButtonKind::Secondary,
                |ui, _| close(ui),
            ),
            controls::button_enabled(
                p,
                "save-prompts",
                tr("Save"),
                ButtonKind::Primary,
                editor.valid() && editor.drafts.iter().any(Draft::changed),
                |ui, _| save(ui),
            ),
        ],
    );
    let mut layers = Vec::from(controls::modal_sheet(p, "prompts", panel, close));
    layers.extend(menus);
    layers
}

pub(super) fn fixture(ui: &mut Ui) {
    super::scenes::cantrip_fixture(ui);
    ui.advanced.push(super::Pane::General);
    open(ui);
}
