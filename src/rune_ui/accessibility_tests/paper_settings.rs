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
        assert_eq!(element(&rt, &format!("{key}/dot")).opacity, 1.);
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
