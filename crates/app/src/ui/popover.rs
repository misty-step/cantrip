//! The popover: exactly the 7 standing controls and, only while something is
//! staged, the one contextual recovery row. Labels come from
//! `cantrip_core::surface`, so names cannot drift from the contract.

use super::theme::{self, Palette};
use super::widgets::{self, ROW_H};
use cantrip_core::app::{Command, UiSnapshot};
use cantrip_core::surface::{RecoveryAction, StandingControl, MODES};
use eframe::egui::{self, Align, Layout, Sense, Ui, Vec2};

pub const WIDTH: f32 = 288.0;

#[derive(Default, Debug)]
pub struct PopoverState {
    /// Item id whose Discard… is awaiting confirmation.
    selected: Option<String>,
    pub confirm_discard: Option<String>,
}

/// What the popover asks the shell to do besides sending commands.
#[derive(Debug, PartialEq)]
pub enum Action {
    Send(Command),
    OpenSettings,
    Close,
}

pub fn show(ui: &mut Ui, p: &Palette, snap: &UiSnapshot, st: &mut PopoverState) -> Vec<Action> {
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
        let row = if snap.other_takes.is_empty() {
            row
        } else {
            let rows = std::iter::once(row).chain(&snap.other_takes);
            let current = rows
                .clone()
                .find(|r| Some(&r.item_id) == st.selected.as_ref())
                .unwrap_or(row);
            egui::ComboBox::from_id_salt("retained-takes")
                .selected_text(&current.text)
                .show_ui(ui, |ui| {
                    for take in rows {
                        if ui.selectable_label(take == current, &take.text).clicked() {
                            st.selected = Some(take.item_id.clone());
                            st.confirm_discard = None;
                        }
                    }
                });
            std::iter::once(row)
                .chain(&snap.other_takes)
                .find(|r| Some(&r.item_id) == st.selected.as_ref())
                .unwrap_or(row)
        };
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
            if snap.other_takes.is_empty() {
                // Text on its own line (wraps), actions right-aligned beneath.
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(14.0, 18.0), Sense::hover());
                    widgets::warning(ui, r.center(), 13.0, p.amber, p.bg);
                    let text = row.text.trim_start_matches('⚠').trim_start();
                    ui.add(egui::Label::new(egui::RichText::new(text)).wrap())
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, &row.text)
                        });
                });
            }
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
                            if *action == RecoveryAction::Discard {
                                st.confirm_discard = Some(row.item_id.clone());
                            } else {
                                out.push(Action::Send(Command::Recovery {
                                    item_id: row.item_id.clone(),
                                    action: *action,
                                }));
                                // 1-click re-paste: get out of the way, like
                                // Copy last dictation.
                                if *action == RecoveryAction::Copy {
                                    out.push(Action::Close);
                                }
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

    /// One popover pass with `events`; returns the actions and the tree.
    fn pass(
        snap: &UiSnapshot,
        st: &mut PopoverState,
        events: Vec<egui::Event>,
    ) -> (Vec<Action>, egui::accesskit::TreeUpdate) {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let p = theme::LIGHT;
        let mut actions = vec![];
        let raw = egui::RawInput {
            events: events.clone(),
            ..Default::default()
        };
        // Two passes on one context so widget ids line up with the click.
        let mut first = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &p, snap, st);
        });
        first.textures_delta.clear();
        let mut out = ctx.run_ui(raw, |ui| actions = show(ui, &p, snap, st));
        out.textures_delta.clear();
        (
            actions,
            out.platform_output.accesskit_update.take().unwrap(),
        )
    }

    /// The button named `label`: (node id, enabled).
    fn button(
        tree: &egui::accesskit::TreeUpdate,
        label: &str,
    ) -> Option<(egui::accesskit::NodeId, bool)> {
        tree.nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Button && n.label() == Some(label))
            .map(|(id, n)| (*id, !n.is_disabled()))
    }

    /// Click the button named `label` the way a screen reader (or a mouse)
    /// does; returns what the popover asked for.
    fn click(snap: &UiSnapshot, label: &str) -> Vec<Action> {
        click_in(snap, &mut PopoverState::default(), label)
    }

    fn click_in(snap: &UiSnapshot, st: &mut PopoverState, label: &str) -> Vec<Action> {
        let (_, tree) = pass(snap, st, vec![]);
        let (node, enabled) = button(&tree, label).unwrap_or_else(|| panic!("{label} shown"));
        assert!(enabled, "{label} enabled");
        let request = egui::accesskit::ActionRequest {
            action: egui::accesskit::Action::Click,
            target_tree: egui::accesskit::TreeId::ROOT,
            target_node: node,
            data: None,
        };
        pass(snap, st, vec![egui::Event::AccessKitActionRequest(request)]).0
    }

    #[test]
    fn copy_last_is_disabled_only_without_any_text() {
        let mut snap = fixture();
        snap.has_last_dictation = false;
        let (_, tree) = pass(&snap, &mut PopoverState::default(), vec![]);
        assert_eq!(
            button(&tree, "Copy last dictation").map(|b| b.1),
            Some(false)
        );
        snap.has_last_dictation = true;
        assert_eq!(
            click(&snap, "Copy last dictation"),
            vec![Action::Send(Command::CopyLastDictation), Action::Close]
        );
    }

    #[test]
    fn take_row_copy_is_a_one_click_repaste() {
        let mut snap = fixture();
        snap.recovery = Some(
            cantrip_core::surface::RecoveryRow::for_take("d-7", "09:15", 12, "delivered")
                .with_copy(),
        );
        assert_eq!(
            click(&snap, "Copy"),
            vec![
                Action::Send(Command::Recovery {
                    item_id: "d-7".into(),
                    action: RecoveryAction::Copy,
                }),
                Action::Close
            ]
        );
    }

    /// The real app over durable history, rebuilt from disk the way a
    /// relaunch does: nothing but `item.json` survives.
    mod restart {
        use super::*;
        use cantrip_core::app::{AppCore, AppDeps, Control};
        use cantrip_core::dictation::DictationDeps;
        use cantrip_core::meeting::MeetingDeps;
        use cantrip_core::ports::*;
        use cantrip_core::speech::OpenRouter;
        use cantrip_core::staging::{DictationState, Staging};
        use std::path::Path;
        use std::sync::{Arc, Mutex};

        #[derive(Default)]
        struct Clip(Mutex<Option<String>>);
        impl Clipboard for Clip {
            fn snapshot(&self) -> Option<ClipSnapshot> {
                None
            }
            fn write_text(&self, text: &str, _: bool) -> Result<ClipToken, String> {
                *self.0.lock().unwrap() = Some(text.into());
                Ok(ClipToken(1))
            }
            fn unchanged_since(&self, _: &ClipToken) -> bool {
                true
            }
            fn restore(&self, _: &ClipSnapshot, _: &ClipToken) -> bool {
                false
            }
        }

        /// Re-paste never touches the desktop, the mic or the network.
        struct Untouched;
        impl Desktop for Untouched {
            fn capture_target(&self) -> Option<Target> {
                None
            }
            fn focus_now(&self) -> Option<FocusNow> {
                None
            }
            fn app_alive(&self, _: &AppIdentity) -> bool {
                unreachable!()
            }
            fn missing_delivery_permission(&self) -> Option<String> {
                unreachable!()
            }
            fn session_epoch(&self) -> u64 {
                0
            }
            fn field_support(&self, _: &Target) -> FieldSupport {
                unreachable!()
            }
            fn read_field(&self, _: &Target) -> Option<FieldState> {
                unreachable!()
            }
            fn insert_text(&self, _: &Target, _: &str) -> InsertResult {
                unreachable!("re-paste inserted text")
            }
            fn can_address_paste(&self, _: &AppIdentity) -> bool {
                unreachable!()
            }
            fn post_paste(&self, _: &Target) -> PasteResult {
                unreachable!("re-paste posted a paste")
            }
        }
        impl Recorder for Untouched {
            fn devices(&self) -> Vec<(String, String)> {
                vec![]
            }
            fn start(&self, _: Option<&str>, _: &Path) -> Result<Box<dyn Recording>, MicError> {
                unreachable!("re-paste started the mic")
            }
        }
        impl SecretStore for Untouched {
            fn get_key(&self) -> Result<Option<String>, SecretError> {
                Ok(Some("k".into()))
            }
            fn set_key(&self, _: &str) -> Result<(), SecretError> {
                Ok(())
            }
            fn delete_key(&self) -> Result<(), SecretError> {
                Ok(())
            }
        }
        impl LocalRecognizer for Untouched {
            fn availability(&self) -> LocalAvailability {
                LocalAvailability::NoOnDeviceEnglish
            }
            fn recognize_on_device(&self, _: &Path) -> Result<String, String> {
                unreachable!()
            }
        }
        impl Transport for Untouched {
            fn post_json(
                &self,
                _: &str,
                _: &str,
                _: &serde_json::Value,
                _: Option<std::time::Duration>,
            ) -> Result<HttpReply, TransportError> {
                unreachable!("re-paste hit the network")
            }
        }
        impl MeetingCapture for Untouched {
            fn start(
                &self,
                _: Option<&str>,
                _: &Path,
                _: &Path,
            ) -> Result<Box<dyn MeetingRecording>, String> {
                unreachable!()
            }
        }
        impl LoginItem for Untouched {
            fn enabled(&self) -> bool {
                false
            }
            fn set_enabled(&self, _: bool) -> Result<(), String> {
                Ok(())
            }
        }

        /// A fresh process: new staging handle, new app, empty clipboard.
        fn relaunch(dir: &Path) -> (AppCore, Arc<Clip>) {
            let staging = Staging::open(&dir.join("stage")).unwrap();
            let clip = Arc::new(Clip::default());
            let u = Arc::new(Untouched);
            let openrouter = OpenRouter::with_base(u.clone(), "http://unused");
            let app = AppCore::new(AppDeps {
                dictation: DictationDeps {
                    recorder: u.clone(),
                    desktop: u.clone(),
                    clipboard: clip.clone(),
                    secrets: u.clone(),
                    local: u.clone(),
                    openrouter: openrouter.clone(),
                    staging: staging.clone(),
                    notify: Arc::new(|| {}),
                },
                meeting: MeetingDeps {
                    capture: u.clone(),
                    secrets: u.clone(),
                    openrouter,
                    staging,
                    notify: Arc::new(|| {}),
                },
                recorder: u.clone(),
                secrets: u.clone(),
                login: u,
                settings_path: dir.join("settings.json"),
                home: dir.to_path_buf(),
            })
            .unwrap();
            (app, clip)
        }

        /// A finished take as an earlier process left it on disk.
        fn durable_take(dir: &Path, started: u64, text: &str) -> String {
            let staging = Staging::open(&dir.join("stage")).unwrap();
            let (mut item, wav) = staging.new_dictation(started).unwrap();
            std::fs::write(&wav, cantrip_core::wav::encode_pcm16(&[0; 16_000], 16_000)).unwrap();
            item.state = DictationState::Delivered;
            item.raw_text = Some(text.to_lowercase());
            item.text = Some(text.into());
            let path = dir
                .join("stage/dictations")
                .join(&item.id)
                .join("item.json");
            std::fs::write(path, serde_json::to_vec(&item).unwrap()).unwrap();
            item.id
        }

        /// Forward popover actions exactly like the UI shell does.
        fn forward(app: &AppCore, actions: Vec<Action>) -> bool {
            let mut closed = false;
            for a in actions {
                match a {
                    Action::Send(cmd) => app.send(cmd),
                    Action::Close => closed = true,
                    Action::OpenSettings => {}
                }
            }
            closed
        }

        #[test]
        fn after_restart_copy_last_and_take_copy_repaste_from_disk() {
            let dir = tempfile::tempdir().unwrap();
            // Recent; opening staging never prunes anyway (keep-all default).
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let older = durable_take(dir.path(), now - 600, "Older take — kept.");
            let newer = durable_take(dir.path(), now - 60, "Newest take, ünïcode ✓");

            // Restart 1: zero RAM state, yet "Copy last dictation" is live.
            let (app, clip) = relaunch(dir.path());
            assert_eq!(app.dictation().last_text(), None, "nothing in RAM");
            let snap = app.snapshot();
            assert!(snap.has_last_dictation, "enabled from durable history");
            assert!(forward(&app, click(&snap, "Copy last dictation")));
            assert_eq!(
                clip.0.lock().unwrap().as_deref(),
                Some("Newest take, ünïcode ✓")
            );

            // Restart 2: the newest take's own Copy re-pastes it.
            let (app, clip) = relaunch(dir.path());
            let snap = app.snapshot();
            let row = snap.recovery.clone().unwrap();
            assert_eq!(row.item_id, newer);
            assert_eq!(row.actions[0], RecoveryAction::Copy);
            assert!(forward(&app, click(&snap, "Copy")));
            assert_eq!(
                clip.0.lock().unwrap().as_deref(),
                Some("Newest take, ünïcode ✓")
            );

            // Restart 3: pick the older take in the take list, then Copy.
            let (app, clip) = relaunch(dir.path());
            let snap = app.snapshot();
            assert_eq!(snap.other_takes[0].item_id, older);
            let mut st = PopoverState {
                selected: Some(older.clone()),
                ..Default::default()
            };
            assert!(forward(&app, click_in(&snap, &mut st, "Copy")));
            assert_eq!(
                clip.0.lock().unwrap().as_deref(),
                Some("Older take — kept.")
            );
            assert_eq!(
                app.dictation().last_text().as_deref(),
                Some("Older take — kept."),
                "Copy last now follows the re-pasted take"
            );
        }

        #[test]
        fn copy_last_stays_disabled_when_no_take_has_text() {
            let dir = tempfile::tempdir().unwrap();
            let staging = Staging::open(&dir.path().join("stage")).unwrap();
            let (item, _) = staging.new_dictation(1_700_000_000).unwrap();
            staging
                .set_dictation_state(&item.id, DictationState::Failed { reason: "x".into() })
                .unwrap();
            let (app, clip) = relaunch(dir.path());
            let snap = app.snapshot();
            assert!(!snap.has_last_dictation);
            assert!(!snap
                .recovery
                .unwrap()
                .actions
                .contains(&RecoveryAction::Copy));
            app.send(Command::CopyLastDictation);
            assert_eq!(*clip.0.lock().unwrap(), None);
        }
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
        assert_eq!(sorted(names), expected(&["Re-Transcribe", "Discard…"]));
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
