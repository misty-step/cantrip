//! The single-pane engine, capture and take history settings.

use super::theme::{self, Palette};
use super::widgets;
use crate::platform::UiPlatform;
use cantrip_core::app::{Command, UiSnapshot};
use cantrip_core::shortcut::Chord;
use cantrip_core::surface::{SettingsControl, SETTINGS_CONTROLS};
use eframe::egui::{self, Align, Layout, RichText, Ui, Vec2};
use std::path::{Path, PathBuf};

pub const WIDTH: f32 = 620.0;
const LABEL_W: f32 = 118.0;

#[derive(Default)]
pub struct SettingsState {
    pub scroll_to_engine: bool,
    recording_shortcut: bool,
    shortcut_hint: Option<String>,
    key_editing: Option<cantrip_core::speech::Provider>,
    key_buf: String,
    new_term: String,
    selected_term: Option<String>,
    /// Inline path entry, shown when no native folder picker exists.
    folder_inline: Option<String>,
    picker_note: Option<String>,
}

pub fn show(
    ui: &mut Ui,
    p: &Palette,
    snap: &UiSnapshot,
    st: &mut SettingsState,
    platform: &dyn UiPlatform,
) -> Vec<Command> {
    let mut out = Vec::new();
    use cantrip_core::{
        settings::{HudPosition, TranscriptionProvider as Choice},
        speech::{Mode, Provider},
        surface::RecoveryAction,
    };
    let mut scroll = egui::ScrollArea::vertical();
    if std::mem::take(&mut st.scroll_to_engine) {
        scroll = scroll.vertical_scroll_offset(0.)
    }
    scroll.show(ui, |ui| {
        egui::Frame::new().inner_margin(24).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 9.;
            widgets::section(ui, p, "Engine & Models", |ui| {
                let ready: Vec<_> = snap.readiness.armed().collect();
                let status = match ready.first() {
                    _ if snap.readiness.checking => "Checking engines…".into(),
                    Some(first) => format!(
                        "Ready · {} {} (+{} fallbacks)",
                        first.provider,
                        first.model,
                        ready.len() - 1
                    ),
                    None if snap.readiness.backends.is_empty() => "Checking engines…".into(),
                    None if snap.readiness.backends.iter().any(|b| b.configured) => {
                        "Setup needed — check the configured speech engines".into()
                    }
                    None => "Setup needed — add a speech key".into(),
                };
                egui::Frame::new()
                    .fill(p.control)
                    .corner_radius(8)
                    .inner_margin(12)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width() - 2.);
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                if ready.is_empty() { p.amber } else { p.green },
                                status,
                            );
                            if widgets::button(ui, p, "Test Engine").clicked() {
                                out.push(Command::TestEngine)
                            }
                        });
                        if ready.len() > 1 {
                            ui.small(
                                ready
                                    .iter()
                                    .map(|b| b.provider.as_str())
                                    .collect::<Vec<_>>()
                                    .join(" → "),
                            );
                        }
                    });
                let choice = snap.settings.transcription_provider;
                let label = |p| match p {
                    Choice::Auto => "Auto",
                    Choice::Deepgram => "Deepgram",
                    Choice::ElevenLabs => "ElevenLabs",
                    Choice::OpenRouter => "OpenRouter",
                    Choice::Local => "On-Device",
                };
                egui::ComboBox::from_label("Transcription Provider")
                    .selected_text(label(choice))
                    .show_ui(ui, |ui| {
                        for c in [
                            Choice::Auto,
                            Choice::Deepgram,
                            Choice::ElevenLabs,
                            Choice::OpenRouter,
                            Choice::Local,
                        ] {
                            if ui.selectable_label(choice == c, label(c)).clicked() {
                                out.push(Command::SetProvider(c));
                                out.push(Command::TestEngine)
                            }
                        }
                    });
                let provider = choice.cloud().unwrap_or_else(|| {
                    ready
                        .first()
                        .and_then(|b| Provider::ALL.into_iter().find(|p| p.name() == b.provider))
                        .unwrap_or(Provider::Deepgram)
                });
                if choice != Choice::Local {
                    let model = provider.model(&snap.settings.transcription_model);
                    egui::ComboBox::from_label("Transcription Model")
                        .selected_text(model)
                        .show_ui(ui, |ui| {
                            for m in provider.models() {
                                if ui.selectable_label(model == *m, *m).clicked() {
                                    out.push(Command::SetModel((*m).into()));
                                    out.push(Command::TestEngine)
                                }
                            }
                        });
                }
                ui.horizontal(|ui| {
                    ui.label("Post-Processing");
                    let modes = [Mode::Clean, Mode::Elevated, Mode::Raw];
                    let selected = if snap.post_processing {
                        snap.mode
                    } else {
                        Mode::Raw
                    };
                    if let Some(i) = widgets::segmented(
                        ui,
                        p,
                        "cleanup",
                        &["Clean", "Elevated", "Raw (Off)"],
                        modes.iter().position(|m| *m == selected).unwrap_or(2),
                    ) {
                        out.push(Command::SetMode(modes[i]));
                        out.push(Command::SetPostProcessing(modes[i] != Mode::Raw));
                    }
                });
                egui::ComboBox::from_label("Post-Processing Model")
                    .selected_text(&snap.settings.post_processing_model)
                    .show_ui(ui, |ui| {
                        for m in [
                            "google/gemini-2.5-flash",
                            "openai/gpt-4.1-mini",
                            "anthropic/claude-haiku-4.5",
                        ] {
                            if ui
                                .selectable_label(snap.settings.post_processing_model == m, m)
                                .clicked()
                            {
                                out.push(Command::SetRewriteModel(m.into()))
                            }
                        }
                    });
                ui.strong("API Keys");
                for provider in [
                    Provider::Deepgram,
                    Provider::OpenRouter,
                    Provider::ElevenLabs,
                ] {
                    ui.push_id(provider.name(), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(match provider {
                                Provider::Deepgram => "Deepgram",
                                Provider::OpenRouter => "OpenRouter",
                                Provider::ElevenLabs => "ElevenLabs",
                            });
                            let backend = snap
                                .readiness
                                .backends
                                .iter()
                                .find(|b| b.provider == provider.name());
                            let configured = backend.is_some_and(|b| b.configured);
                            let connected = backend.is_some_and(|b| b.ready);
                            if st.key_editing == Some(provider) {
                                ui.add(
                                    egui::TextEdit::singleline(&mut st.key_buf)
                                        .password(true)
                                        .desired_width(170.),
                                );
                                if widgets::button(ui, p, "Save").clicked()
                                    && !st.key_buf.trim().is_empty()
                                {
                                    out.push(Command::SaveProviderKey(
                                        provider,
                                        std::mem::take(&mut st.key_buf),
                                    ));
                                    st.key_editing = None
                                }
                                if widgets::button(ui, p, "Cancel").clicked() {
                                    st.key_buf.clear();
                                    st.key_editing = None
                                }
                            } else {
                                ui.colored_label(
                                    if connected { p.green } else { p.text_muted },
                                    if connected {
                                        "Connected"
                                    } else if configured {
                                        "Configured"
                                    } else {
                                        "Not set"
                                    },
                                );
                                if widgets::button(
                                    ui,
                                    p,
                                    if configured { "Replace" } else { "Set" },
                                )
                                .clicked()
                                {
                                    st.key_buf.clear();
                                    st.key_editing = Some(provider)
                                }
                                if configured
                                    && provider == Provider::OpenRouter
                                    && widgets::button(ui, p, "Remove").clicked()
                                {
                                    out.push(Command::RemoveKey);
                                }
                            }
                        })
                    });
                }
                if let Some(e) = &snap.key_error {
                    inline_error(ui, p, e);
                }
            });
            ui.add_space(8.);
            widgets::hairline(ui, p);
            widgets::section(ui, p, "Audio & Placement", |ui| {
                ui.horizontal(|ui| {
                    ui.label("HUD Placement");
                    if let Some(i) = widgets::segmented(
                        ui,
                        p,
                        "placement",
                        &["Top Center", "Bottom Center"],
                        usize::from(snap.settings.hud_position == HudPosition::BottomCenter),
                    ) {
                        out.push(Command::SetPlacement(if i == 0 {
                            HudPosition::TopCenter
                        } else {
                            HudPosition::BottomCenter
                        }))
                    }
                });
                for control in SETTINGS_CONTROLS {
                    if control == SettingsControl::OpenRouterKey {
                        continue;
                    }
                    row(ui, p, control, |ui| match control {
                        SettingsControl::Shortcut => shortcut(ui, p, snap, st, &mut out),
                        SettingsControl::Microphone => microphone(ui, snap, &mut out),
                        SettingsControl::Vocabulary => {
                            ui.collapsing(format!("{} terms", snap.vocabulary.len()), |ui| {
                                vocabulary(ui, p, snap, st, &mut out)
                            });
                        }
                        SettingsControl::MeetingFolder => {
                            folder(ui, p, snap, st, platform, &mut out)
                        }
                        SettingsControl::OpenAtLogin => login(ui, p, snap, &mut out),
                        SettingsControl::OpenRouterKey => {}
                    });
                }
            });
            ui.add_space(8.);
            widgets::hairline(ui, p);
            widgets::section(ui, p, "Recent Takes", |ui| {
                let mut takes = snap.recent_takes.iter().peekable();
                if takes.peek().is_none() {
                    ui.weak("No recordings yet");
                }
                for take in takes {
                    ui.push_id(&take.id, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.strong(&take.time);
                                ui.small(format!(
                                    "{} · {:.1} MB",
                                    cantrip_core::surface::mm_ss(take.seconds),
                                    take.bytes as f64 / 1e6
                                ));
                            });
                            ui.label(egui::RichText::new(&take.status).color(p.text_muted));
                            if widgets::button(ui, p, "Re-Transcribe").clicked() {
                                out.push(Command::Recovery {
                                    item_id: take.id.clone(),
                                    action: RecoveryAction::Retranscribe,
                                })
                            }
                            if ui
                                .add_enabled(take.can_copy, egui::Button::new("Copy"))
                                .clicked()
                            {
                                out.push(Command::CopyTake(take.id.clone()))
                            }
                        })
                    });
                }
            });
        })
    });
    out
}

fn row(ui: &mut Ui, p: &Palette, control: SettingsControl, body: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        // Open at login is a labelled checkbox; its name lives on the control.
        let name = if control == SettingsControl::OpenAtLogin {
            ""
        } else {
            control.label()
        };
        ui.allocate_ui_with_layout(
            Vec2::new(LABEL_W, 26.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_size(Vec2::new(LABEL_W, 26.0));
                if !name.is_empty() {
                    ui.label(RichText::new(name).color(p.text_muted));
                }
            },
        );
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            body(ui)
        });
    });
}

fn inline_error(ui: &mut Ui, p: &Palette, msg: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(msg)
                .font(theme::sans(theme::SMALL))
                .color(p.amber),
        )
        .wrap(),
    );
}

fn note(ui: &mut Ui, p: &Palette, msg: &str) {
    ui.add(
        egui::Label::new(
            RichText::new(msg)
                .font(theme::sans(theme::SMALL))
                .color(p.text_muted),
        )
        .wrap(),
    );
}

fn shortcut(
    ui: &mut Ui,
    p: &Palette,
    snap: &UiSnapshot,
    st: &mut SettingsState,
    out: &mut Vec<Command>,
) {
    ui.horizontal(|ui| {
        let text = if st.recording_shortcut {
            "Press a shortcut…".to_string()
        } else {
            snap.shortcut.display()
        };
        let font = if st.recording_shortcut {
            theme::sans(theme::BODY)
        } else {
            theme::mono(theme::BODY)
        };
        let color = if st.recording_shortcut {
            p.text_muted
        } else {
            p.text
        };
        egui::Frame::new()
            .fill(p.control)
            .stroke(egui::Stroke::new(
                1.0,
                if st.recording_shortcut {
                    p.accent
                } else {
                    p.hairline
                },
            ))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.set_min_width(150.0);
                ui.label(RichText::new(text).font(font).color(color));
            });
        let label = if st.recording_shortcut {
            "Cancel"
        } else {
            "Record"
        };
        if widgets::button(ui, p, label).clicked() {
            st.recording_shortcut = !st.recording_shortcut;
            st.shortcut_hint = None;
        }
    });
    if st.recording_shortcut {
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            if let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = ev
            {
                if key == egui::Key::Escape {
                    st.recording_shortcut = false;
                    break;
                }
                let chord = Chord {
                    ctrl: modifiers.ctrl,
                    alt: modifiers.alt,
                    shift: modifiers.shift,
                    meta: modifiers.mac_cmd,
                    key: key.name().to_string(),
                };
                if chord.is_valid() {
                    out.push(Command::SetShortcut(chord));
                    st.recording_shortcut = false;
                    st.shortcut_hint = None;
                } else {
                    st.shortcut_hint = Some("Use at least one modifier with a key.".into());
                }
                break;
            }
        }
    }
    if let Some(h) = &st.shortcut_hint {
        note(ui, p, h);
    }
}

fn microphone(ui: &mut Ui, snap: &UiSnapshot, out: &mut Vec<Command>) {
    let current = match &snap.microphone {
        None => "System default".to_string(),
        Some(id) => snap
            .microphones
            .iter()
            .find(|(d, _)| d == id)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| format!("{id} (unavailable)")),
    };
    egui::ComboBox::from_id_salt("microphone")
        .width(280.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(snap.microphone.is_none(), "System default")
                .clicked()
            {
                out.push(Command::SetMicrophone(None));
            }
            for (id, name) in &snap.microphones {
                let sel = snap.microphone.as_deref() == Some(id.as_str());
                if ui.selectable_label(sel, name).clicked() {
                    out.push(Command::SetMicrophone(Some(id.clone())));
                }
            }
        });
}

fn vocabulary(
    ui: &mut Ui,
    p: &Palette,
    snap: &UiSnapshot,
    st: &mut SettingsState,
    out: &mut Vec<Command>,
) {
    // One flat list as calm wrapped text; click a term to select it, − removes it.
    if st
        .selected_term
        .as_ref()
        .is_some_and(|t| !snap.vocabulary.contains(t))
    {
        st.selected_term = None;
    }
    egui::Frame::new()
        .fill(p.control)
        .stroke(egui::Stroke::new(1.0, p.hairline))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(6, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .max_height(150.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if snap.vocabulary.is_empty() {
                        note(ui, p, "No terms yet.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                        let n = snap.vocabulary.len();
                        for (i, term) in snap.vocabulary.iter().enumerate() {
                            let selected = st.selected_term.as_deref() == Some(term.as_str());
                            let text = if i + 1 < n {
                                format!("{term},")
                            } else {
                                term.clone()
                            };
                            let galley_w = ui
                                .painter()
                                .layout_no_wrap(text.clone(), theme::sans(theme::BODY), p.text)
                                .size()
                                .x;
                            let (rect, r) = ui.allocate_exact_size(
                                Vec2::new(galley_w + 6.0, 22.0),
                                egui::Sense::click(),
                            );
                            r.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::ListItem,
                                    true,
                                    selected,
                                    term,
                                )
                            });
                            let (fill, color) = if selected {
                                (Some(p.accent), p.on_accent)
                            } else if r.hovered() {
                                (Some(p.control_hover), p.text)
                            } else {
                                (None, p.text)
                            };
                            if let Some(f) = fill {
                                ui.painter().rect_filled(rect, 4, f);
                            }
                            ui.painter().text(
                                egui::pos2(rect.left() + 3.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                &text,
                                theme::sans(theme::BODY),
                                color,
                            );
                            widgets::focus_ring(ui, &r, rect, p, 4);
                            if r.clicked() {
                                st.selected_term = if selected { None } else { Some(term.clone()) };
                            }
                        }
                    });
                });
        });
    ui.horizontal(|ui| {
        let edit = ui.add(
            egui::TextEdit::singleline(&mut st.new_term)
                .hint_text("Add a term")
                .desired_width(230.0),
        );
        edit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::TextInput, true, "New vocabulary term")
        });
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let add = widgets::button(ui, p, "+").on_hover_text("Add term");
        add.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Add term"));
        if (add.clicked() || enter) && !st.new_term.trim().is_empty() {
            out.push(Command::AddTerm(st.new_term.trim().to_string()));
            st.new_term.clear();
        }
        let label = match &st.selected_term {
            Some(t) => format!("Remove {t}"),
            None => "Remove selected term".to_string(),
        };
        let rm = ui
            .add_enabled_ui(st.selected_term.is_some(), |ui| widgets::button(ui, p, "−"))
            .inner;
        rm.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, st.selected_term.is_some(), &label)
        });
        let rm = rm.on_hover_text(&label);
        if rm.clicked() {
            if let Some(t) = st.selected_term.take() {
                out.push(Command::RemoveTerm(t));
            }
        }
    });
}

fn folder(
    ui: &mut Ui,
    p: &Palette,
    snap: &UiSnapshot,
    st: &mut SettingsState,
    platform: &dyn UiPlatform,
    out: &mut Vec<Command>,
) {
    ui.horizontal(|ui| {
        let shown = abbreviate(&snap.meeting_folder, 34);
        ui.label(RichText::new(shown).font(theme::mono(theme::SMALL + 0.5)))
            .on_hover_text(snap.meeting_folder.display().to_string());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if widgets::button(ui, p, "Choose…").clicked() {
                match platform.choose_folder(&snap.meeting_folder) {
                    Ok(Some(path)) => out.push(Command::ChooseMeetingFolder(path)),
                    Ok(None) => {}
                    Err(why) => {
                        st.picker_note = Some(why);
                        st.folder_inline = Some(snap.meeting_folder.display().to_string());
                    }
                }
            }
        });
    });
    if let Some(buf) = &mut st.folder_inline {
        let mut done = false;
        ui.horizontal(|ui| {
            let edit = ui.add(
                egui::TextEdit::singleline(buf)
                    .desired_width(250.0)
                    .font(theme::mono(theme::SMALL + 0.5)),
            );
            edit.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::TextInput, true, "Meeting folder path")
            });
            if widgets::button(ui, p, "Use").clicked() && !buf.trim().is_empty() {
                out.push(Command::ChooseMeetingFolder(expand_home(buf.trim())));
                done = true;
            }
            if widgets::button(ui, p, "Cancel").clicked() {
                done = true;
            }
        });
        if done {
            st.folder_inline = None;
            st.picker_note = None;
        }
    }
    if let Some(e) = &snap.folder_error {
        inline_error(ui, p, e);
    }
}

fn login(ui: &mut Ui, p: &Palette, snap: &UiSnapshot, out: &mut Vec<Command>) {
    let mut on = snap.open_at_login;
    let label = SettingsControl::OpenAtLogin.label();
    if ui.checkbox(&mut on, label).changed() {
        out.push(Command::SetOpenAtLogin(on));
    }
    if let Some(e) = &snap.login_error {
        inline_error(ui, p, e);
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn expand_home(s: &str) -> PathBuf {
    match (s.strip_prefix("~/"), home()) {
        (Some(rest), Some(h)) => h.join(rest),
        _ if s == "~" => home().unwrap_or_else(|| PathBuf::from(s)),
        _ => PathBuf::from(s),
    }
}

/// `$HOME` as `~`, then middle-ellipsis to at most `max` chars.
pub fn abbreviate(path: &Path, max: usize) -> String {
    let s = path.display().to_string();
    let s = match home().map(|h| h.display().to_string()) {
        Some(h) if !h.is_empty() && h != "/" && s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s,
    };
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        return s;
    }
    let keep = max - 1;
    let head = keep / 3;
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(&chars[chars.len() - tail..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abbreviate_keeps_short_paths_and_ellipsizes_long_ones() {
        assert_eq!(abbreviate(Path::new("/srv/notes"), 34), "/srv/notes");
        let long = Path::new("/very/long/path/to/some/deeply/nested/meeting/folder/voice");
        let a = abbreviate(long, 30);
        assert_eq!(a.chars().count(), 30);
        assert!(a.contains('…'));
        assert!(a.ends_with("folder/voice"));
    }

    #[test]
    fn legacy_settings_controls_remain_available() {
        assert_eq!(SETTINGS_CONTROLS.len(), 6);
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use crate::ui::gallery::{fixture, GalleryPlatform};
    use eframe::egui::accesskit::Role;

    fn nodes(snap: &UiSnapshot) -> Vec<(Role, String)> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut st = SettingsState::default();
        let platform = GalleryPlatform { dark: false };
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &theme::LIGHT, snap, &mut st, &platform);
        });
        out.textures_delta.clear();
        let update = out
            .platform_output
            .accesskit_update
            .expect("accesskit tree");
        update
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().or(n.value()).map(|l| (n.role(), l.to_string())))
            .collect()
    }

    #[test]
    fn settings_exposes_named_controls_and_sections_without_tabs() {
        let nodes = nodes(&fixture());
        let labels: Vec<&str> = nodes
            .iter()
            .filter(|(r, _)| *r == Role::Label)
            .map(|(_, l)| l.as_str())
            .collect();
        for name in [
            "Shortcut",
            "Microphone",
            "API Keys",
            "Vocabulary",
            "Meeting folder",
        ] {
            assert!(
                labels.contains(&name),
                "missing row label {name}: {labels:?}"
            );
        }
        assert!(
            nodes
                .iter()
                .any(|(r, l)| *r == Role::CheckBox && l == "Open at login"),
            "{nodes:?}"
        );
        assert!(nodes
            .iter()
            .all(|(r, _)| *r != Role::Tab && *r != Role::TabList));
        for button in ["Record", "Set", "Test Engine", "Choose…"] {
            assert!(
                nodes.iter().any(|(r, l)| *r == Role::Button && l == button),
                "missing {button}"
            );
        }
        // The key itself is never rendered; only its state.
        assert!(!nodes.iter().any(|(_, l)| l.starts_with("sk-or")));
    }
}
