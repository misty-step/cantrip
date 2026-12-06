//! The popover: exactly the 7 standing controls and, whenever a take is
//! retained or a meeting needs recovery, the one contextual recovery row.
//! The row's `Takes…` opens the take list in place of the controls: each
//! retained take with its time, duration and status, a one-click
//! Re-Transcribe, and a separate Delete… that asks to confirm. Labels come
//! from `cantrip_core::surface`, so names cannot drift from the contract.

use super::theme::{self, Palette};
use super::widgets::{self, ROW_H};
use cantrip_core::app::{Command, UiSnapshot};
use cantrip_core::surface::{
    RecoveryAction, StandingControl, DELETE_TAKE, DELETE_TAKE_WARNING, MODES, RETRANSCRIBE,
};
use eframe::egui::{self, Align, Layout, Sense, Ui, Vec2};

pub const WIDTH: f32 = 288.0;

#[derive(Default, Debug)]
pub struct PopoverState {
    /// Item id whose Discard… is awaiting confirmation.
    pub confirm_discard: Option<String>,
    /// The take list is shown instead of the standing controls.
    pub take_list: bool,
    /// Take id whose Delete… is awaiting confirmation.
    pub confirm_delete: Option<String>,
}

/// What the popover asks the shell to do besides sending commands.
#[derive(Debug, PartialEq)]
pub enum Action {
    Send(Command),
    OpenSettings,
    Close,
}

pub fn show(ui: &mut Ui, p: &Palette, snap: &UiSnapshot, st: &mut PopoverState) -> Vec<Action> {
    if st.take_list {
        return take_list(ui, p, snap, st);
    }
    let mut out = Vec::new();
    let label = |c: StandingControl| c.label(snap.dictating, snap.meeting_active);

    // Header: "Cantrip" + status.
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new("Cantrip")
                .font(theme::sans(theme::TITLE))
                .strong(),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(&snap.status)
                    .font(theme::sans(theme::SMALL))
                    .color(p.text_muted),
            );
            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            let busy = snap.dictating || snap.meeting_active;
            let color = if busy { p.red } else { p.text_muted };
            widgets::dot(ui, r.center(), if busy { 4.0 } else { 3.5 }, color);
        });
    });
    ui.add_space(2.0);
    widgets::hairline(ui, p);

    // (1) Start/stop dictation, shortcut right-aligned in tabular mono.
    let shortcut = snap.shortcut.display();
    if widgets::menu_row(
        ui,
        p,
        label(StandingControl::Dictation),
        Some(&shortcut),
        true,
    )
    .clicked()
    {
        out.push(Action::Send(Command::ToggleDictation));
        out.push(Action::Close);
    }
    // (2) Start/stop meeting.
    if widgets::menu_row(ui, p, label(StandingControl::Meeting), None, true).clicked() {
        out.push(Action::Send(Command::ToggleMeeting));
        out.push(Action::Close);
    }
    // (3) Mode.
    labelled_row(ui, p, label(StandingControl::Mode), |ui| {
        let names: Vec<&str> = MODES.iter().map(|m| m.label()).collect();
        let sel = MODES.iter().position(|m| *m == snap.mode).unwrap_or(0);
        if let Some(i) = widgets::segmented(ui, p, "mode", &names, sel) {
            out.push(Action::Send(Command::SetMode(MODES[i])));
        }
    });
    // (4) Post-Processing.
    labelled_row(ui, p, label(StandingControl::PostProcessing), |ui| {
        let on = snap.post_processing;
        if widgets::switch(ui, p, label(StandingControl::PostProcessing), on).clicked() {
            out.push(Action::Send(Command::SetPostProcessing(!on)));
        }
    });
    // (5) Copy last dictation (visible, disabled when empty).
    if widgets::menu_row(
        ui,
        p,
        label(StandingControl::CopyLastDictation),
        None,
        snap.has_last_dictation,
    )
    .clicked()
    {
        out.push(Action::Send(Command::CopyLastDictation));
        out.push(Action::Close);
    }
    widgets::hairline(ui, p);
    // (6) Settings…  (7) Quit.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(2.0);
        if widgets::text_button(ui, p, label(StandingControl::Settings), p.text).clicked() {
            out.push(Action::Send(Command::OpenSettings));
            out.push(Action::OpenSettings);
            out.push(Action::Close);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(2.0);
            if widgets::text_button(ui, p, label(StandingControl::Quit), p.text).clicked() {
                out.push(Action::Send(Command::Quit));
            }
        });
    });

    // (8) Contextual recovery row — only while an item is staged.
    if let Some(row) = &snap.recovery {
        widgets::hairline(ui, p);
        if st.confirm_discard.as_deref() == Some(row.item_id.as_str()) {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&row.discard_warning).font(theme::sans(theme::SMALL)),
                    )
                    .wrap(),
                );
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(2.0);
                    if widgets::text_button(ui, p, "Discard", p.red).clicked() {
                        out.push(Action::Send(Command::Recovery {
                            item_id: row.item_id.clone(),
                            action: RecoveryAction::Discard,
                        }));
                        st.confirm_discard = None;
                    }
                    if widgets::text_button(ui, p, "Cancel", p.text).clicked() {
                        st.confirm_discard = None;
                    }
                });
            });
        } else {
            // Text on its own line (wraps), actions right-aligned beneath.
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 18.0), Sense::hover());
                widgets::warning(ui, r.center(), 13.0, p.amber, p.bg);
                let text = row.text.trim_start_matches('⚠').trim_start();
                ui.add(egui::Label::new(egui::RichText::new(text)).wrap())
                    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &row.text));
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(2.0);
                    for action in row.actions.iter().rev() {
                        let color = if *action == RecoveryAction::Discard {
                            p.text
                        } else {
                            p.accent
                        };
                        if widgets::text_button(ui, p, action.label(), color).clicked() {
                            if *action == RecoveryAction::TakeList {
                                st.take_list = true;
                                out.push(Action::Send(Command::OpenTakeList));
                            } else if *action == RecoveryAction::Discard {
                                st.confirm_discard = Some(row.item_id.clone());
                            } else {
                                out.push(Action::Send(Command::Recovery {
                                    item_id: row.item_id.clone(),
                                    action: *action,
                                }));
                            }
                        }
                    }
                });
            });
        }
    } else {
        st.confirm_discard = None;
    }

    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        if st.confirm_discard.is_some() {
            st.confirm_discard = None;
        } else {
            out.push(Action::Close);
        }
    }
    out
}

/// The take list: every retained take, newest first.
fn take_list(ui: &mut Ui, p: &Palette, snap: &UiSnapshot, st: &mut PopoverState) -> Vec<Action> {
    let mut out = Vec::new();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(2.0);
        if widgets::text_button(ui, p, "‹ Back", p.accent).clicked() {
            st.take_list = false;
            st.confirm_delete = None;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(format!(
                    "{} take{}",
                    snap.takes.len(),
                    if snap.takes.len() == 1 { "" } else { "s" }
                ))
                .font(theme::sans(theme::SMALL))
                .color(p.text_muted),
            );
        });
    });
    widgets::hairline(ui, p);
    if snap.takes.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new("No takes are kept").color(p.text_muted));
        });
    }
    // Re-Transcribe waits while a take is live or another one runs.
    let busy = snap.dictating || snap.retranscribing;
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (i, take) in snap.takes.iter().enumerate() {
                if i > 0 {
                    widgets::hairline(ui, p);
                }
                let summary = format!(
                    "{}{} · {} · {}",
                    if take.alert { "Attention: " } else { "" },
                    take.time,
                    take.duration,
                    take.status
                );
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    if take.alert {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 18.0), Sense::hover());
                        widgets::warning(ui, r.center(), 12.0, p.amber, p.bg);
                    }
                    ui.label(
                        egui::RichText::new(format!("{}  {}", take.time, take.duration))
                            .font(theme::mono(theme::SMALL)),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&take.status)
                                .font(theme::sans(theme::SMALL))
                                .color(p.text_muted),
                        )
                        .truncate(),
                    );
                })
                .response
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &summary));
                if st.confirm_delete.as_deref() == Some(take.id.as_str()) {
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(DELETE_TAKE_WARNING)
                                    .font(theme::sans(theme::SMALL)),
                            )
                            .wrap(),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(2.0);
                            if widgets::text_button(ui, p, "Delete", p.red).clicked() {
                                out.push(Action::Send(Command::DeleteTake(take.id.clone())));
                                st.confirm_delete = None;
                            }
                            if widgets::text_button(ui, p, "Cancel", p.text).clicked() {
                                st.confirm_delete = None;
                            }
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(2.0);
                            if widgets::text_button(ui, p, DELETE_TAKE, p.text).clicked() {
                                st.confirm_delete = Some(take.id.clone());
                            }
                            let color = if busy { p.text_disabled } else { p.accent };
                            if widgets::text_button(ui, p, RETRANSCRIBE, color).clicked() && !busy {
                                out.push(Action::Send(Command::RetranscribeTake(take.id.clone())));
                            }
                        });
                    });
                }
            }
        });
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        if st.confirm_delete.is_some() {
            st.confirm_delete = None;
        } else {
            st.take_list = false;
        }
    }
    out
}

/// A row with a label on the left and a control on the right.
fn labelled_row(ui: &mut Ui, p: &Palette, label: &str, control: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW_H + 2.0), Sense::hover());
    let mut label_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(10.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    label_ui.label(egui::RichText::new(label).color(p.text));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(10.0, 0.0)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    control(&mut child);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::gallery::fixture;
    use eframe::egui::accesskit::Role;

    /// Accessible (role, name) pairs of interactive nodes in one popover pass.
    fn controls(snap: &UiSnapshot) -> Vec<(Role, String)> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let p = theme::LIGHT;
        let mut st = PopoverState::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &p, snap, &mut st);
        });
        out.textures_delta.clear();
        let update = out
            .platform_output
            .accesskit_update
            .expect("accesskit tree");
        update
            .nodes
            .iter()
            .filter(|(_, n)| matches!(n.role(), Role::Button | Role::RadioButton | Role::Switch))
            .filter_map(|(_, n)| n.label().map(|l| (n.role(), l.to_string())))
            .collect()
    }

    fn sorted(mut v: Vec<String>) -> Vec<String> {
        v.sort();
        v
    }

    fn expected(extra: &[&str]) -> Vec<String> {
        let base = [
            "Start dictation",
            "Start meeting",
            "Raw",
            "Clean",
            "Elevated",
            "Post-Processing",
            "Copy last dictation",
            "Settings…",
            "Quit",
        ];
        sorted(base.iter().chain(extra).map(|s| s.to_string()).collect())
    }

    #[test]
    fn exactly_seven_standing_controls_without_recovery() {
        // 7 controls; Mode is one control with three segments.
        let mut snap = fixture();
        snap.recovery = None;
        let names = controls(&snap).into_iter().map(|(_, n)| n).collect();
        assert_eq!(sorted(names), expected(&[]));
    }

    #[test]
    fn recovery_row_adds_only_its_actions() {
        let names = controls(&fixture()).into_iter().map(|(_, n)| n).collect();
        assert_eq!(sorted(names), expected(&["Takes…", "Retry", "Discard…"]));
    }

    #[test]
    fn take_list_offers_retranscribe_and_delete_per_take() {
        let snap = fixture();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut st = PopoverState {
            take_list: true,
            ..Default::default()
        };
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &theme::LIGHT, &snap, &mut st);
        });
        out.textures_delta.clear();
        let update = out.platform_output.accesskit_update.unwrap();
        let labels: Vec<String> = update
            .nodes
            .iter()
            .filter_map(|(_, n)| n.label().or(n.value()).map(str::to_string))
            .collect();
        let count = |l: &str| labels.iter().filter(|x| *x == l).count();
        assert_eq!(count(RETRANSCRIBE), snap.takes.len());
        assert_eq!(count(DELETE_TAKE), snap.takes.len());
        assert_eq!(count("‹ Back"), 1);
        assert!(
            labels.contains(&"Attention: 10:42 · 0:12 · Not delivered".to_string()),
            "{labels:?}"
        );
        // No standing control is shown inside the take list.
        assert_eq!(count("Quit"), 0);
    }

    #[test]
    fn failed_parts_row_offers_save_partial_notes() {
        let mut snap = fixture();
        snap.recovery = Some(cantrip_core::surface::RecoveryRow::for_item(
            "m",
            &cantrip_core::surface::RecoveryKind::MeetingPartsFailed { failed_parts: 2 },
            "14:00",
        ));
        let names = controls(&snap).into_iter().map(|(_, n)| n).collect();
        assert_eq!(
            sorted(names),
            expected(&["Retry", "Save partial notes", "Discard…"])
        );
    }
}
