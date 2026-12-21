//! Dictation controls. Each large model field is the actual
//! trigger for its sheet, including keyboard activation.
use super::*;
use crate::cantrip::catalog::{self, Provider, Task};
use crate::cantrip::config::{CloudAccess, Config, PostProcessingConfig};
use crate::rune_ui::{cantrip_theme as theme, picker, vocabulary};
use rune::icon;

pub(super) fn channels(
    ui: &Ui,
    p: Paint,
    layer: &mut Vec<El>,
    missing_key: bool,
    sheet: Sheet,
) -> El {
    let cfg = ui.cantrip_config();
    let pp = &cfg.post_processing;
    let mode = if pp.enabled && pp.provider != PostProcProvider::None {
        pp.mode
    } else {
        PostProcMode::Raw
    };
    let expanded = super::super::advanced_open(ui, Pane::General);
    let narrow = sheet.width < 720;
    let online = !ui.live() || !crate::cantrip::offline::forced();
    let speech_allowed = online && cfg.allows_cloud_audio();
    let edit_allowed = online && cfg.allows_cloud_text();
    let model = ui.settings.transcription.model;
    let speech_route = match model {
        TranscriptionModelId::GeminiTranscribe1 if speech_allowed => Some(routes::Route::new(
            ui,
            Provider::Gemini,
            Task::Speech,
            &cfg.transcription.model,
        )),
        TranscriptionModelId::OpenRouterAudio if speech_allowed => Some(routes::Route::new(
            ui,
            Provider::OpenRouter,
            Task::Speech,
            &cfg.transcription.openrouter_model,
        )),
        _ => None,
    };
    let active = pp.effective_target().0;
    let cleanup = (mode != PostProcMode::Raw && edit_allowed).then(|| {
        routes::Route::new(
            ui,
            catalog::cleanup_provider(active),
            Task::Cleanup,
            catalog::display_id(active),
        )
    });
    let show_models = expanded
        || missing_key
        || speech_route.as_ref().is_some_and(|r| r.missing)
        || cleanup.as_ref().is_some_and(|r| r.missing);
    let definition = transcription_models::definition(model);
    let (name, provider) = match &speech_route {
        Some(route) => (route.name.as_str(), route.detail.as_str()),
        None if matches!(
            model,
            TranscriptionModelId::GeminiTranscribe1 | TranscriptionModelId::OpenRouterAudio
        ) =>
        {
            (tr("On this device"), tr("Local backup"))
        }
        None => (definition.name.as_ref(), tr("On this device")),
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

    let left = if narrow {
        col()
    } else {
        col().w(0.).grow(1.).pr(24.)
    };
    let left = left
        .key("speech")
        .children(show_models.then(|| {
            col()
                .key("transcription")
                .mb(12.)
                .child(speech)
                .children(speech_route.as_ref().and_then(|r| r.notice(p, None)))
        }))
        .child(
            col()
                .key("inputs")
                .mx(-16.)
                .children(controls::stack(p, rows)),
        );
    let right = if narrow {
        col()
    } else {
        col().w(0.).grow(1.).pl(24.)
    };
    let right = right
        .key("cleanup")
        .children(
            show_models.then(|| cleanup_model(ui, p, pp, mode, cleanup.as_ref(), layer).mb(12.)),
        )
        .child(styles(p, mode))
        .children(if expanded && cleanup.is_some() {
            routes::backup(ui, p, pp, layer)
        } else {
            None
        })
        .children(expanded.then(|| {
            let name = tr("Edit prompts");
            paper::action()
                .key("edit-prompts")
                .role("button")
                .label(name)
                .focusable(true)
                .focus_ring(2., 0., p.k.c.border_focus)
                .mt(4.)
                .mx(-8.)
                .px(8.)
                .min_h(44.)
                .center_y()
                .gap(8.)
                .radius(p.k.radius.sm)
                .hover(p.k.c.hover)
                .press(p.k.c.pressed)
                .on_press(crate::rune_ui::editor::open)
                .child(
                    text(name)
                        .key("label")
                        .font(p.label())
                        .color(p.text())
                        .grow(1.)
                        .wrap()
                        .a11y_hidden(),
                )
                .child(
                    icon(&rune_theme_opencode::icons::CHEVRON_RIGHT, 16.)
                        .key("arrow")
                        .color(p.muted())
                        .a11y_hidden(),
                )
        }));
    let layout = if narrow {
        col().gap(16.)
    } else {
        row().items_start()
    };
    section(p, "cantrip-dictation", tr("Dictation"), sheet.compact, None)
        .child(layout.key("channels").child(left).child(right))
}

fn section(p: Paint, key: &str, label: &str, compact: bool, action: Option<El>) -> El {
    let (top, bottom, gap) = if compact {
        (8., 8., 4.)
    } else {
        (20., 16., 8.)
    };
    col().key(key).pt(top).pb(bottom).gap(gap).child(
        row()
            .key("header")
            .center_y()
            .gap(8.)
            .child(
                text(label)
                    .key("heading")
                    .font(theme::CHANNEL)
                    .color(p.text())
                    .role("heading")
                    .level(2)
                    .grow(1.)
                    .wrap(),
            )
            .children(action),
    )
}

pub(super) fn choices(ui: &Ui, p: Paint, sheet: Sheet) -> El {
    let compact = sheet.compact;
    let online = !ui.live() || !crate::cantrip::offline::forced();
    let permission = ui
        .cantrip_config()
        .cloud_access
        .unwrap_or(CloudAccess::Both);
    // Each permission is one target. A press on the description should
    // feel the same as a press directly on the switch.
    let (down, up) = theme::press_motion();
    let permission_target = |row: El| {
        row.radius(p.k.radius.sm)
            .hover(p.k.c.hover)
            .press(p.k.c.pressed)
            .press_motion(down, up)
    };
    let audio = controls::toggle_row(
        p,
        "cloud-audio",
        tr("Transcription"),
        if permission.audio() && online {
            tr("Share audio and vocabulary hints.")
        } else {
            tr("Speech stays on this device.")
        },
        permission.audio(),
        |ui| flip(ui, true),
    );
    let edit = controls::toggle_row(
        p,
        "cloud-text",
        tr("Editing"),
        if permission.text() && online {
            tr("Share transcripts, vocabulary and optional context.")
        } else {
            tr("Clean and Elevate run on this device.")
        },
        permission.text(),
        |ui| flip(ui, false),
    );
    let keys = crate::rune_ui::api_keys::entry(p, "api-keys");
    let keys = if ui.platform.caps.account_sync {
        let account = crate::rune_ui::lists::row_button(
            p,
            "account-sync",
            tr("Account"),
            controls::ButtonKind::Secondary,
            |ui, _| {
                #[cfg(target_os = "linux")]
                crate::rune_ui::account::open(ui);
                #[cfg(not(target_os = "linux"))]
                if ui.live() {
                    #[cfg(target_os = "macos")]
                    crate::cantrip::account::start(true);
                }
            },
        );
        row().key("connections").gap(8.).child(account).child(keys)
    } else {
        keys
    };
    if sheet.width < 720 {
        return section(
            p,
            "cloud-permissions",
            tr("Cloud access"),
            compact,
            Some(keys),
        )
        .child(
            col()
                .key("access")
                .mx(-16.)
                .child(permission_target(audio))
                .child(permission_target(edit)),
        );
    }
    section(
        p,
        "cloud-permissions",
        tr("Cloud access"),
        compact,
        Some(keys),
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
                    .child(permission_target(audio)),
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
                    .child(permission_target(edit)),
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
        ui.preview_config.cloud_access = Some(choice);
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

pub(super) fn field(p: Paint, key: &str, label: &str, value: &str, provider: &str) -> El {
    let c = &p.k.c;
    paper::action()
        .key(key)
        .role("button")
        .label(label)
        .a11y_value(format!("{value}, {provider}"))
        .min_h(72.)
        .px(12.)
        .center_y()
        .gap(8.)
        .hover(c.surface_hover)
        .press(c.pressed)
        .focusable(true)
        .focus_ring(2., 0., c.border_focus)
        .radius(p.k.radius.lg)
        .border(1., c.border_base)
        .fill(c.layer_01)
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
                        .truncate()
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
        )
}

fn cleanup_model(
    ui: &Ui,
    p: Paint,
    pp: &PostProcessingConfig,
    mode: PostProcMode,
    route: Option<&routes::Route>,
    layer: &mut Vec<El>,
) -> El {
    let slot = col().key("cantrip-cleanup-model");
    let Some(route) = route else {
        return slot
            .min_h(72.)
            .px(16.)
            .py(12.)
            .justify_center()
            .radius(p.k.radius.md)
            .border(p.hair, p.k.c.border_muted)
            .child(
                text(if mode == PostProcMode::Raw {
                    tr("Keep the transcript without AI edits.")
                } else {
                    tr("Local cleanup")
                })
                .key("local")
                .wrap()
                .font(theme::MODEL)
                .color(p.muted()),
            );
    };
    let field = field(
        p,
        "cantrip-cleanup-model-control",
        tr("Cleanup model"),
        &route.name,
        &route.detail,
    )
    .w(0.)
    .grow(1.)
    .on_press_tx(|ui: &mut Ui, tx| {
        picker::open_cleanup(ui);
        tx.focus("input", true);
    });
    slot.child(
        row()
            .key("model-effort")
            .gap(8.)
            .child(field)
            .child(routes::effort(ui, p, pp, route, layer)),
    )
    .children(route.notice(p, Some(mode)))
}

fn styles(p: Paint, mode: PostProcMode) -> El {
    style_switch(
        p,
        "cantrip-postproc-mode-row",
        tr("Editing style"),
        mode,
        [
            (PostProcMode::Raw, "style-raw", tr("Raw")),
            (PostProcMode::Clean, "style-clean", tr("Clean")),
            (PostProcMode::Elevate, "style-elevate", tr("Elevate")),
        ],
        choose_style,
    )
}

pub(super) fn style_switch<T: Copy + Eq + 'static>(
    p: Paint,
    key: &str,
    name: &str,
    mode: T,
    choices: impl IntoIterator<Item = (T, &'static str, &'static str)>,
    choose: fn(&mut Ui, T),
) -> El {
    let c = &p.k.c;
    let mut switches = row()
        .key(key)
        .role("radiogroup")
        .label(name)
        .focus_group()
        .focus_follows()
        .radius(999.)
        .padding(4.)
        .gap(4.)
        .fill(c.layer_01)
        .border(1., c.border_base);
    for (next, key, label) in choices {
        let on = mode == next;
        let choice = paper::action()
            .key(key)
            .role("radio")
            .label(label)
            .checked(on)
            .focusable(true)
            .focus_selected(on)
            .focus_ring(2., 0., c.border_focus)
            .center()
            .min_h(44.)
            .w(0.)
            .grow(1.)
            .gap(4.)
            .radius(999.)
            .hover(c.hover)
            .press(c.pressed)
            .on_press(move |ui: &mut Ui| {
                if !on {
                    choose(ui, next)
                }
            });
        // A constant footprint keeps labels stationary during a change.
        let choice = choice
            .fill(if on {
                c.bg_contrast
            } else {
                rune::Color::TRANSPARENT
            })
            .child(
                text(label)
                    .key("label")
                    .font(p.k.ty.body_medium)
                    .color(if on { c.text_contrast } else { p.muted() })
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
        ui.preview_config.post_processing.mode = next;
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
