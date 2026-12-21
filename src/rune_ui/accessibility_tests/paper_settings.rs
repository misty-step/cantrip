use super::*;

fn element(rt: &Runtime<Ui>, path: &str) -> rune::ElementInfo {
    let suffix = format!("/{path}");
    rt.elements()
        .into_iter()
        .find(|e| !e.exiting && e.path.ends_with(&suffix))
        .unwrap_or_else(|| panic!("missing {path}"))
}

fn command(rt: &mut Runtime<Ui>, n: char) {
    rt.key(rune::KeyEvent {
        key: rune::Key::Command(n),
        mods: rune::Mods {
            cmd: true,
            ..Default::default()
        },
    });
    rt.frame(1. / 60.);
}

#[test]
fn status_and_shortcut_align_inside_the_hit_area() {
    for size in [SIZE, (860., 560.)] {
        let rt = at_size("cantrip-settings", size);
        let rect = |key: &str| element(&rt, key).rect;
        let [x, _, width, _] = rect("shortcut-hint");
        let label = rect("shortcut-hint/prefix")[0];
        let [end, _, w, _] = rect("shortcut-hint/suffix");
        assert!((rect("hero-status-row/status")[0] - label).abs() < 1.);
        assert!(label - x >= 11.5 && x + width - end - w >= 11.5);
        let [_, y, _, height] = rect("advanced-toggle");
        assert!(y + height <= size.1);
        let [_, y, _, height] = rect("cantrip-activity");
        assert!(y + height <= size.1);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn tabs_clear_the_mac_titlebar_and_accept_presses_near_the_top() {
    for size in [SIZE, (860., 560.)] {
        let mut rt = at_size("cantrip-settings", size);
        rt.set_native_titlebar_band(42.);
        for target in [Pane::History, Pane::Meetings, Pane::General] {
            let [x, y, w, h] = element(&rt, target.key()).rect;
            assert!(y >= 48. && h >= 48.);
            rt.pointer_down(x + w / 2., y + 3.);
            assert!(rt.take_titlebar_action().is_none());
            rt.pointer_up(x + w / 2., y + 3.);
            settle(&mut rt);
            assert_eq!(rt.state.pane, target);
        }
    }
}

#[test]
fn pane_changes_keep_keyboard_navigation_immediate_and_fade_only_the_new_page() {
    for reduced in [false, true] {
        let mut rt = runtime("cantrip-settings");
        rt.set_system_reduced_motion(reduced);
        settle(&mut rt);
        command(&mut rt, '2');
        assert_eq!(rt.state.pane, Pane::History);
        assert!(rt.find("shortcut-hint").is_none());
        rt.frame(1. / 60.);
        assert_eq!(element(&rt, "wordmark").opacity, 1.);
        let alpha = element(&rt, "page-nav-history").opacity;
        assert!(alpha >= 0.6);
        assert_eq!(alpha == 1., reduced, "first frames at {alpha}");
        command(&mut rt, '1');
        assert_eq!(rt.state.pane, Pane::General);
        settle(&mut rt);
        assert_eq!(element(&rt, "page-nav-general").opacity, 1.);
    }
}

#[test]
fn hover_and_press_feedback_leave_the_control_in_place() {
    let mut rt = runtime("cantrip-settings");
    for key in [
        "nav-general",
        "shortcut-hint",
        "advanced-toggle",
        "style-clean",
        "cloud-audio",
        "cloud-text",
    ] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        let hover = element(&rt, key).hover;
        assert!(hover > 0. && hover < 1., "{key} hover at {hover}");
        settle(&mut rt);
        rt.pointer_down(x, y);
        rt.frame(1. / 60.);
        rt.frame(1. / 60.);
        let press = element(&rt, key).press;
        assert!(press > 0. && press < 1., "{key} press at {press}");
        rt.pointer_move(1., 1.);
        rt.pointer_up(1., 1.);
        settle(&mut rt);
        assert_eq!(rt.find(key), Some((x, y)));
        assert_eq!(element(&rt, key).hover, 0.);
        assert_eq!(element(&rt, key).press, 0.);
    }
}

#[test]
fn ready_motion_sleeps_when_hidden_or_reduced() {
    let mut rt = runtime("cantrip-settings-motion");
    for (visible, reduced) in [(true, false), (false, false), (true, true), (true, false)] {
        rt.state.on_screen = visible;
        rt.set_system_reduced_motion(reduced);
        rt.invalidate();
        settle(&mut rt);
        assert_eq!(
            rt.frame(1. / 60.),
            visible && !reduced,
            "visible {visible}, reduced {reduced}"
        );
    }
}

#[test]
fn changing_editing_style_keeps_labels_stationary() {
    let mut rt = runtime("cantrip-settings");
    let labels = |rt: &Runtime<Ui>| {
        [
            "style-raw/label",
            "style-clean/label",
            "style-elevate/label",
        ]
        .map(|path| element(rt, path).rect)
    };
    let before = labels(&rt);
    for key in ["style-elevate", "style-raw", "style-clean"] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert_eq!(labels(&rt), before);
        for option in ["style-raw", "style-clean", "style-elevate"] {
            assert_eq!(
                states(&node(&rt, option)).contains(&"checked"),
                option == key
            );
        }
    }
}

#[test]
fn more_settings_keeps_the_header_still_and_the_shortcut_link_centers_its_target() {
    let mut rt = at_size("cantrip-settings", (860., 560.));
    let top = element(&rt, "hero-status-row").rect;
    for key in ["advanced-toggle", "shortcut-hint"] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        if key == "advanced-toggle" {
            assert_eq!(top, element(&rt, "hero-status-row").rect);
        }
    }
    let [_, y, _, h] = element(&rt, "dictation-shortcut").rect;
    assert!(y > 120. && y + h < 520., "shortcut viewport {y}, {h}");
}

fn press_editor(rt: &mut Runtime<Ui>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing control {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn edit_prompt(rt: &mut Runtime<Ui>, key: &str, value: &str) {
    press_editor(rt, key);
    command(rt, 'a');
    rt.paste(value);
    settle(rt);
}

#[test]
fn effort_beside_cleanup_model_tracks_each_style_and_capabilities() {
    let mut rt = runtime("cantrip-advanced");
    let key = "primary-effort-field-trigger";
    assert_eq!(a11y_value(&rt, key).as_deref(), Some("Low"));
    press_editor(&mut rt, key);
    assert!(rt.find("primary-effort-item4").is_none());
    assert!(element(&rt, "primary-effort-item1").rect[3] >= 44.);
    press_editor(&mut rt, "primary-effort-item3");
    assert_eq!(a11y_value(&rt, key).as_deref(), Some("High"));
    press_editor(&mut rt, "style-elevate");
    assert_eq!(a11y_value(&rt, key).as_deref(), Some("Medium"));
    press_editor(&mut rt, key);
    press_editor(&mut rt, "primary-effort-item1");
    press_editor(&mut rt, "style-clean");
    assert_eq!(a11y_value(&rt, key).as_deref(), Some("High"));

    let before = element(&rt, key).rect;
    press_editor(&mut rt, "cantrip-cleanup-model-control");
    press_editor(&mut rt, "model-search");
    rt.paste("Claude Sonnet");
    settle(&mut rt);
    assert!(name(&node(&rt, "model-0")).contains("Claude Sonnet"));
    press_editor(&mut rt, "model-0");
    assert!(rt.find(key).is_none());
    assert_eq!(before, element(&rt, "reasoning-unavailable").rect);
    press_editor(&mut rt, "style-elevate");
    assert_eq!(a11y_value(&rt, key).as_deref(), Some("Low"));
}

#[test]
fn retired_models_offer_explicit_updates_without_changing_the_other_route() {
    let mut rt = at_size("cantrip-retired", (980., 1000.));
    let before = rt.state.cantrip_config();
    assert!(rt.find("primary-effort-field-trigger").is_none());
    press_editor(&mut rt, "replace-cleanup");
    let after = rt.state.cantrip_config();
    assert_eq!(before.transcription, after.transcription);
    assert_ne!(
        before.post_processing.effective_target().0,
        after.post_processing.effective_target().0
    );
    assert!(rt.find("replace-cleanup").is_none());
    press_editor(&mut rt, "replace-speech");
    let changed = rt.state.cantrip_config();
    assert_ne!(after.transcription.model, changed.transcription.model);
    assert_eq!(after.post_processing, changed.post_processing);
    assert!(rt.find("replace-speech").is_none());
}

#[test]
fn model_and_effort_share_a_row_at_narrow_and_desktop_widths() {
    for size in [(390., 844.), (860., 560.), (1280., 880.)] {
        let rt = at_size("cantrip-advanced", size);
        let [x, y, w, h] = element(&rt, "cantrip-cleanup-model-control").rect;
        let [left, top, width, height] = element(&rt, "primary-effort-field-trigger").rect;
        assert!(x >= 0. && w >= 44. && h >= 44.);
        assert!(left >= x + w && left + width <= size.0 && width >= 44.);
        assert_eq!((y, h), (top, height));
    }
}

#[test]
fn backup_effort_is_separate_and_escape_closes_only_the_menu() {
    let mut rt = at_size("cantrip-advanced", (980., 1000.));
    rt.update(|ui, _| {
        ui.preview_config.post_processing.fallback_model =
            "thinkingmachines/inkling-2-small".into();
    });
    settle(&mut rt);
    press_editor(&mut rt, "backup-effort-field-trigger");
    assert!(rt.state.open.is_some());
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    settle(&mut rt);
    assert!(rt.state.open.is_none());
    press_editor(&mut rt, "backup-effort-field-trigger");
    press_editor(&mut rt, "backup-effort-item3");
    assert_eq!(
        a11y_value(&rt, "backup-effort-field-trigger").as_deref(),
        Some("High")
    );
    assert_eq!(
        a11y_value(&rt, "primary-effort-field-trigger").as_deref(),
        Some("Low")
    );
}

#[test]
fn prompt_editor_keeps_independent_drafts_and_changes_neither_mode_nor_permissions() {
    use crate::cantrip::config::PostProcMode;

    let mut rt = runtime("cantrip-advanced");
    assert_eq!(name(&node(&rt, "edit-prompts")), "Edit prompts");
    press_editor(&mut rt, "edit-prompts");
    assert_eq!(name(&node(&rt, "input")), "Prompt");
    edit_prompt(&mut rt, "clean-prompt", "First paragraph.");
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: Default::default(),
    });
    rt.paste("Second paragraph.");
    settle(&mut rt);
    press_editor(&mut rt, "segment1");
    edit_prompt(&mut rt, "elevate-prompt", "Polish the prose.");
    press_editor(&mut rt, "segment0");
    assert_eq!(
        rt.state.cantrip_config().post_processing.prompt(),
        PostProcMode::Clean.default_prompt()
    );
    press_editor(&mut rt, "save-prompts");
    assert!(rt.state.modal.is_none());
    let cfg = rt.state.cantrip_config();
    assert_eq!(cfg.cloud_access, None);
    let mut pp = cfg.post_processing;
    assert_eq!(pp.mode, PostProcMode::Clean);
    assert_eq!(pp.prompt(), "First paragraph.\nSecond paragraph.");
    assert_eq!(pp.effective_target().1, "low");
    pp.mode = PostProcMode::Elevate;
    assert_eq!(pp.prompt(), "Polish the prose.");
    assert_eq!(pp.effective_target().1, "medium");
    press_editor(&mut rt, "edit-prompts");
    press_editor(&mut rt, "reset-prompt");
    press_editor(&mut rt, "cancel-prompts");
    assert_eq!(
        rt.state.cantrip_config().post_processing.prompt(),
        "First paragraph.\nSecond paragraph."
    );
    press_editor(&mut rt, "edit-prompts");
    press_editor(&mut rt, "reset-prompt");
    press_editor(&mut rt, "save-prompts");
    assert_eq!(
        rt.state.cantrip_config().post_processing.prompt(),
        PostProcMode::Clean.default_prompt()
    );
}

#[test]
fn prompt_editor_small_window_blocks_blank_prompt() {
    let mut rt = at_size("cantrip-prompts", (860., 560.));
    edit_prompt(&mut rt, "clean-prompt", "   ");
    assert!(rt.find("prompt-error").is_some());
    press_editor(&mut rt, "save-prompts");
    assert!(rt.state.is_modal(Modal::Editor));
    press_editor(&mut rt, "reset-prompt");
    assert!(rt.find("prompt-error").is_none());
    press_editor(&mut rt, "cancel-prompts");
    assert!(rt.state.modal.is_none());
}

#[test]
fn prompt_editor_handles_long_local_prompts_and_keyboard_save_while_raw() {
    use crate::cantrip::config::{CloudAccess, PostProcMode};

    let mut rt = runtime("cantrip-advanced");
    rt.state.preview_config.cloud_access = Some(CloudAccess::Local);
    rt.state.preview_config.post_processing.mode = PostProcMode::Raw;
    settle(&mut rt);
    press_editor(&mut rt, "edit-prompts");
    assert!(rt.find("primary-effort-field-trigger").is_none());
    assert!(rt.find("backup-effort-field-trigger").is_none());
    press_editor(&mut rt, "segment1");
    let draft = "Keep the spelling of proper names.\n".repeat(70);
    edit_prompt(&mut rt, "elevate-prompt", &draft);
    assert!(element(&rt, "elevate-prompt").rect[3] < 200.);
    rt.key(rune::KeyEvent {
        key: rune::Key::Enter,
        mods: rune::Mods {
            cmd: true,
            ..Default::default()
        },
    });
    settle(&mut rt);
    assert!(rt.state.modal.is_none());
    let cfg = rt.state.cantrip_config();
    assert_eq!(cfg.cloud_access, Some(CloudAccess::Local));
    assert_eq!(cfg.post_processing.mode, PostProcMode::Raw);
    assert_eq!(
        cfg.post_processing.elevate.prompt.as_deref(),
        Some(draft.trim())
    );
    assert!(cfg.post_processing.clean.prompt.is_none());
}

#[test]
fn download_disclosure_follows_the_viewport() {
    for size in [
        (860., 560.),
        SIZE,
        (980., 710.),
        (980., 1400.),
        (1200., 760.),
    ] {
        let rt = at_size("cantrip-onboarding", size);
        let [x, y, w, h] = element(&rt, "first-note").rect;
        let [_, top, _, height] = element(&rt, "download").rect;
        assert!((x + w * 0.5 - size.0 * 0.5).abs() < 1.);
        assert!((size.1 - y - h - 40.).abs() < 1.);
        assert!(y > top + height);
    }
}

#[test]
fn api_keys_stay_visible_in_general_and_do_not_change_permissions() {
    for (scene, entry, action) in [
        ("cantrip-local", "api-keys", "Paste and replace"),
        ("cantrip-settings", "api-keys", "Paste and replace"),
        ("cantrip-setup-required", "setup-api-keys", "Paste and save"),
    ] {
        let mut rt = at_size(scene, (860., 560.));
        let before = rt.state.cantrip_config().cloud_access;
        assert_eq!(name(&node(&rt, entry)), "API keys");
        let [_, y, _, h] = element(&rt, entry).rect;
        assert!(y >= 0. && y + h <= 560., "{scene}: entry at {y} + {h}");
        press_editor(&mut rt, entry);
        assert!(rt.state.is_modal(Modal::ApiKeys));
        assert_eq!(name(&node(&rt, "api-keys-sheet")), "API keys");
        assert_eq!(name(&node(&rt, "gemini-get")), "Google AI Studio keys");
        assert_eq!(name(&node(&rt, "openrouter-get")), "OpenRouter keys");
        for (key, name_text) in [("gemini-save", "Gemini"), ("openrouter-save", "OpenRouter")] {
            assert_eq!(name(&node(&rt, key)), format!("{name_text} · {action}"));
            // Fixture clicks must never touch a real clipboard or provider.
            press_editor(&mut rt, key);
        }
        let copy = texts(&rt).join(" ");
        assert!(copy.contains("Saving a key doesn’t test it or change cloud access."));
        assert!(!copy.contains("Copy a Gemini API key") && !copy.contains("Saved"));
        press_editor(&mut rt, "api-keys-done");
        assert!(rt.state.modal.is_none());
        assert_eq!(rt.state.cantrip_config().cloud_access, before);
    }
}

#[test]
fn mac_account_and_api_keys_are_distinct_targets() {
    for size in [SIZE, (860., 560.)] {
        let rt = at_size("cantrip-settings", size);
        assert_eq!(name(&node(&rt, "account-sync")), "Account");
        let [x, _, width, _] = element(&rt, "account-sync").rect;
        let [keys, _, _, _] = element(&rt, "api-keys").rect;
        assert!(x + width <= keys);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn account_controls_pair_and_require_consent_for_changes() {
    for size in [SIZE, (860., 560.)] {
        let mut rt = at_size("cantrip-account", size);
        let before = rt.state.cantrip_config().cloud_access;
        assert_eq!(name(&node(&rt, "join-account")), "Join");
        press_editor(&mut rt, "create-account");
        assert_eq!(name(&node(&rt, "create")), "Create account");
        press_editor(&mut rt, "back");
        press_editor(&mut rt, "done");
        assert!(rt.state.modal.is_none());
        press_editor(&mut rt, "account-sync");
        assert!(rt.state.is_modal(Modal::Account));
        assert_eq!(rt.state.cantrip_config().cloud_access, before);
        let mut rt = at_size("cantrip-devices", size);
        assert!(rt.find("remove-0").is_none());
        assert_eq!(name(&node(&rt, "invite")), "Add device");
        press_editor(&mut rt, "remove-1");
        let visible = texts(&rt).join(" ");
        assert!(visible.contains(&cantrip_account::device_label("626ade4edebd")));
        assert!(!visible.contains("626ade4edebd"));
        assert_eq!(name(&node(&rt, "confirm")), "Remove");
        press_editor(&mut rt, "cancel");
        assert!(rt.find("confirm").is_none());
    }
    let mut rt = runtime("cantrip-devices");
    press_editor(&mut rt, "share-OpenRouter");
    assert!(texts(&rt).join(" ").contains("saved OpenRouter key"));
    press_editor(&mut rt, "cancel");
    press_editor(&mut rt, "unshare-Gemini");
    assert!(texts(&rt).join(" ").contains("Stop sharing Gemini?"));
}

#[test]
fn shared_history_has_search_and_versions_but_no_delete_or_retry() {
    let mut rt = runtime("cantrip-history-shared");
    assert!(rt.find("phone-recording").is_some());
    assert!(rt.find("phone-copy-1").is_some());
    assert!(rt.find("history-delete").is_none());
    press_editor(&mut rt, "history-entry2");
    assert!(rt.find("phone-recording").is_none());
    press_editor(&mut rt, "history-iphone-0");
    assert!(rt.find("phone-recording").is_some());
    edit_prompt(&mut rt, "history-search", "other text");
    assert!(rt.find("phone-recording").is_none());
    edit_prompt(&mut rt, "history-search", "meet lighthouse");
    assert!(rt.find("phone-copy-1").is_some());
}
