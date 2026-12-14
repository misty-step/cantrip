//! The window as screen readers and automation read it: the accessibility
//! tree Rune builds from the panes.
//! Every control a person can reach has a name, switches say whether they
//! are on, choices say what they choose and their value, the sidebar says
//! which pane shows, and lists say how long they are.

use rune::accesskit::Action;
use rune::text::TextSystem;
use rune::{Env, Runtime};
use serde_json::Value;

use super::*;

mod paper_settings;

const SIZE: (f32, f32) = (980.0, 760.0);

pub(super) fn runtime(scene: &str) -> Runtime<Ui> {
    at_size(scene, SIZE)
}

fn at_size(scene: &str, size: (f32, f32)) -> Runtime<Ui> {
    let mut state = Ui::with(AppSettings::default(), Service::Fixture(Vec::new()));
    let (_, apply) = SCENES
        .iter()
        .find(|(name, _)| *name == scene)
        .unwrap_or_else(|| panic!("no scene {scene}"));
    apply(&mut state);
    let env = Env {
        system_dark: true,
        scale: 2.0,
    };
    let text = TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = offscreen::runtime(state, view, size, env, text);
    rt.poll = Some(poll);
    rt.on_key = Some(on_key);
    rt.settle_all();
    rt.frame(0.0);
    rt
}

fn settle(rt: &mut Runtime<Ui>) {
    for _ in 0..90 {
        rt.frame(1.0 / 30.0);
    }
    rt.settle_all();
    rt.frame(0.0);
}

/// Every node of `tree` with the path of keys and roles above it.
fn nodes(tree: &Value) -> Vec<(String, &Value)> {
    fn walk<'a>(node: &'a Value, path: String, out: &mut Vec<(String, &'a Value)>) {
        let step = node["key"].as_str().map_or_else(
            || node["role"].as_str().unwrap_or("?").to_owned(),
            str::to_owned,
        );
        let path = if path.is_empty() {
            step
        } else {
            format!("{path}/{step}")
        };
        out.push((path.clone(), node));
        for child in node["children"].as_array().into_iter().flatten() {
            walk(child, path.clone(), out);
        }
    }
    let mut out = Vec::new();
    walk(tree, String::new(), &mut out);
    out
}

/// The node keyed `key` in `rt`'s accessibility tree.
pub(super) fn node(rt: &Runtime<Ui>, key: &str) -> Value {
    let tree = rt.accessibility_json();
    let all = nodes(&tree);
    all.iter()
        .find(|(_, node)| node["key"].as_str() == Some(key))
        .map(|(_, node)| (*node).clone())
        .unwrap_or_else(|| {
            let paths: Vec<&str> = all.iter().map(|(path, _)| path.as_str()).collect();
            panic!(
                "no accessible element keyed {key}; drawn at {:?}; the tree:\n{}",
                rt.find(key),
                paths.join("\n")
            )
        })
}

/// The accessible value of the element keyed `key`: a choice's chosen item.
pub(super) fn a11y_value(rt: &Runtime<Ui>, key: &str) -> Option<String> {
    node(rt, key)["value"].as_str().map(str::to_owned)
}

fn states(node: &Value) -> Vec<&str> {
    node["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn name(node: &Value) -> &str {
    node["name"].as_str().unwrap_or_default().trim()
}

/// Roles a person operates, so assistive technology must say what they do.
const CONTROLS: &[&str] = &[
    "button",
    "default-button",
    "check-box",
    "switch",
    "radio-button",
    "combo-box",
    "text-input",
    "search-input",
    "multiline-text-input",
    "slider",
    "link",
    "menu-item",
    "menu-item-check-box",
    "menu-item-radio",
    "list-box-option",
    "list-item",
    "tab",
];

/// A control with no name is a control a screen reader user can't use, and
/// one automation can't find by what it says.
#[test]
fn every_control_in_every_scene_has_a_name() {
    let mut unnamed = Vec::new();
    for (scene, _) in SCENES.iter().filter(|(name, _)| *name != "live") {
        let rt = runtime(scene);
        let tree = rt.accessibility_json();
        for (path, node) in nodes(&tree) {
            let role = node["role"].as_str().unwrap_or_default();
            let acts = node["actions"]
                .as_array()
                .is_some_and(|actions| actions.iter().any(|a| a == "click" || a == "focus"));
            if (acts || CONTROLS.contains(&role)) && name(node).is_empty() {
                unnamed.push(format!("{scene}: {path} ({role})"));
            }
        }
    }
    assert!(
        unnamed.is_empty(),
        "controls without a name:\n{}",
        unnamed.join("\n")
    );
}

/// The window's tree starts at the pane's title, a heading.
#[test]
fn the_pane_title_is_its_heading() {
    let rt = runtime("history");
    let title = node(&rt, "pane-title");
    assert_eq!(title["role"], "heading");
    assert_eq!(title["level"], 1);
    assert_eq!(name(&title), "History");
}

#[test]
fn the_footer_refresh_button_is_named() {
    let rt = runtime("mac-settings");
    let check = node(&rt, "update-check");
    assert_eq!(check["role"], "button");
    assert_eq!(name(&check), "Check for updates");
}

#[test]
fn the_local_build_footer_keeps_its_commit_in_the_description() {
    let rt = runtime("mac-local-build");
    let version = node(&rt, "version");
    assert_eq!(name(&version), "v3.4.0 · Local build");
    assert_eq!(
        version["description"],
        "Local build · updates off\nfc837db2a56858eeef61411c97737d2435e60a88"
    );
    assert!(rt.find("update-status").is_none());
    assert!(rt.find("update-check").is_none());
    assert!(rt.find("build-badge").is_none());
    if host::QUIT_IN_WINDOW {
        let [x, y, w, _] = rt.presented("version").unwrap().0;
        let [qx, qy, qw, _] = rt.presented("quit").unwrap().0;
        let [sx, _, sw, _] = rt.presented("sidebar").unwrap().0;
        assert_eq!(y, qy, "the English version and Quit fit on one line");
        assert!(sx <= x && x + w <= qx && qx + qw <= sx + sw);
    }
}

/// The stats dialog's daily chart is one image, and its name carries today's
/// count and the busiest day's.
#[test]
fn the_stats_chart_names_todays_and_the_busiest_days_counts() {
    let rt = runtime("history-stats");
    let tree = rt.accessibility_json();
    let chart = nodes(&tree)
        .into_iter()
        .find(|(path, node)| path.ends_with("/bars") && node["role"] == "image")
        .map(|(_, node)| node)
        .expect("the daily chart");
    assert_eq!(
        name(chart),
        "Dictations per day: 5 today, 9 on the busiest day"
    );
}

/// The sidebar is a list whose shown pane is selected, and choosing
/// another through accessibility switches to it, as a click does.
#[test]
fn the_sidebar_says_which_pane_shows_and_switches_through_accessibility() {
    let mut rt = runtime("portal");
    let general = node(&rt, "nav-general");
    assert_eq!(general["role"], "list-item");
    assert_eq!(name(&general), "General");
    assert!(states(&general).contains(&"selected"), "{general}");
    assert!(!states(&node(&rt, "nav-history")).contains(&"selected"));

    assert!(rt.accessibility_action("nav-history", Action::Click, None));
    settle(&mut rt);
    assert_eq!(rt.state.pane, Pane::History);
    assert!(states(&node(&rt, "nav-history")).contains(&"selected"));
    assert!(!states(&node(&rt, "nav-general")).contains(&"selected"));
    assert_eq!(name(&node(&rt, "pane-title")), "History");

    let news = node(&rt, "nav-whats-new");
    assert_eq!(news["role"], "list-item");
    assert!(!states(&news).contains(&"selected"));
    assert!(rt.accessibility_action("nav-whats-new", Action::Click, None));
    settle(&mut rt);
    assert!(states(&node(&rt, "nav-whats-new")).contains(&"selected"));
    assert_eq!(name(&node(&rt, "pane-title")), "What's new");
    assert_eq!(rt.find("quit").is_some(), host::QUIT_IN_WINDOW);

    assert!(rt.accessibility_action("nav-labs", Action::Click, None));
    settle(&mut rt);
    assert!(!states(&node(&rt, "nav-whats-new")).contains(&"selected"));
    assert!(states(&node(&rt, "nav-labs")).contains(&"selected"));
}

/// History's list says how many entries it holds and each row its place,
/// its text, and what made it.
#[test]
fn history_lists_its_entries_with_their_place() {
    let rt = runtime("history");
    let list = node(&rt, "history-list");
    assert_eq!(list["role"], "list");
    assert_eq!(name(&list), "History");
    assert_eq!(list["setSize"], 3);
    let first = node(&rt, "history-entry3");
    assert_eq!(first["role"], "list-item");
    assert_eq!(first["position"], 1);
    assert_eq!(
        name(&first),
        "Let's move the standup to ten thirty tomorrow."
    );
    assert!(
        first["description"]
            .as_str()
            .is_some_and(|description| description.starts_with("Dictation · WezTerm")),
        "{first}"
    );
    assert!(states(&node(&rt, "history-entry2")).contains(&"selected"));
    assert_eq!(node(&rt, "history-entry1")["position"], 3);
}

/// A settings switch is the whole row: named by its title, described by its
/// note, and on or off; pressing it through accessibility flips it.
#[test]
fn settings_switches_say_whether_they_are_on() {
    let mut rt = runtime("portal");
    let release = rt.state.settings.release_microphone_while_idle;
    let row = node(&rt, "microphone-mode");
    assert_eq!(row["role"], "switch");
    assert_eq!(name(&row), "Turn off the mic when not dictating");
    assert!(row["description"].as_str().is_some_and(|d| !d.is_empty()));
    let on = |row: &Value| states(row).contains(&"checked");
    assert_eq!(on(&row), release);

    assert!(rt.accessibility_action("microphone-mode", Action::Click, None));
    settle(&mut rt);
    assert_eq!(rt.state.settings.release_microphone_while_idle, !release);
    assert_eq!(on(&node(&rt, "microphone-mode")), !release);
}

/// A choice reads as what it chooses, with the current choice as its value.
#[test]
fn choices_name_what_they_choose_and_read_their_value() {
    let rt = runtime("portal");
    let model = node(&rt, "transcription-control");
    assert_eq!(name(&model), "Speech model");
    assert_eq!(
        a11y_value(&rt, "transcription-control").as_deref(),
        Some("Parakeet Unified English")
    );
    let microphone = node(&rt, "microphone-control");
    assert_eq!(name(&microphone), "Microphone");
    assert!(microphone["value"].as_str().is_some_and(|v| !v.is_empty()));
}

/// The Sounds sheet's volume reads as a percent, and each set's play
/// button is named inside the set's row.
#[test]
fn the_sounds_sheet_names_its_slider_and_play_buttons() {
    let mut rt = runtime("sound-sets");
    rt.state.settings.sound_effect_volume = 0.35;
    settle(&mut rt);
    let tree = rt.accessibility_json();
    let all = nodes(&tree);
    let slider = all
        .iter()
        .find(|(path, node)| path.contains("sound-volume-slider") && node["role"] == "slider")
        .map(|(_, node)| *node)
        .expect("the volume slider");
    assert_eq!(name(slider), "Sound volume");
    assert_eq!(slider["value"].as_str(), Some("35%"));
    let plays: Vec<_> = all
        .iter()
        .filter(|(path, node)| path.contains("set-") && node["key"] == "play")
        .collect();
    // Every set but Rise and fall, which waits for its lab.
    assert_eq!(plays.len(), crate::feedback::SoundSet::ALL.len() - 1);
    assert!(
        !plays
            .iter()
            .any(|(path, _)| path.contains("set-riseandfall"))
    );
    assert!(plays.iter().all(|(_, node)| name(node) == "Play"));
}

/// Labs › Rise and fall sounds lists Rise and fall in the Sounds sheet. A
/// saved Rise and fall with the lab off checks Classic keys, which plays,
/// and stays saved.
#[test]
fn the_sounds_sheet_lists_rise_and_fall_with_its_lab() {
    use crate::feedback::SoundSet;
    let mut rt = runtime("sound-sets");
    rt.state.settings.sound_theme = SoundSet::RiseAndFall;
    settle(&mut rt);
    assert!(rt.find("set-riseandfall").is_none());
    assert!(rt.find("set-classic/check/mark").is_some());
    assert_eq!(rt.state.settings.sound_theme, SoundSet::RiseAndFall);

    rt.state.settings.labs.rise_and_fall_sounds = true;
    settle(&mut rt);
    assert!(rt.find("set-riseandfall").is_some());
    assert!(rt.find("set-riseandfall/check/mark").is_some());
    assert!(rt.find("set-classic/check/mark").is_none());
}

/// The model picker is a dialog named by its title, the only part of the
/// window a screen reader reaches while it is open.
#[test]
fn the_model_picker_is_a_named_modal_dialog() {
    let mut rt = runtime("portal");
    assert!(rt.accessibility_action("transcription-control", Action::Click, None));
    settle(&mut rt);
    assert!(rt.state.is_modal(Modal::Picker));
    let picker = node(&rt, "transcription-picker");
    assert_eq!(picker["role"], "dialog");
    assert!(!name(&picker).is_empty());
    assert!(states(&picker).contains(&"modal"), "{picker}");
    let tree = rt.accessibility_json();
    assert!(
        !nodes(&tree)
            .iter()
            .any(|(_, node)| node["key"] == "nav-general"),
        "the window behind the picker leaves the tree"
    );
}

/// Closing Settings and opening it again keeps the window's runtime but
/// gives it a new accessibility adapter. With assistive technology on, the
/// new adapter's first update must hold the whole tree: a partial one
/// panicked AccessKit, which took the window down on reopen.
#[test]
fn settings_reopened_sends_its_whole_tree_to_the_new_adapter() {
    let mut rt = runtime("portal");
    let mut first = rune::AccessibilityLink::new();
    first.activate();
    let opened = first
        .service(&mut rt, "Hex")
        .expect("the first window's tree");
    assert!(opened.tree.is_some());
    assert!(rt.accessibility_action("transcription-control", Action::Click, None));
    settle(&mut rt);
    assert!(
        first
            .service(&mut rt, "Hex")
            .expect("the picker opened")
            .tree
            .is_none()
    );

    rt.update(on_close);
    settle(&mut rt);
    drop(first);

    rt.update(|ui, tx| show(ui, Destination::Settings, tx));
    settle(&mut rt);
    let mut reopened = rune::AccessibilityLink::new();
    if let Some(update) = reopened.service(&mut rt, "Hex") {
        assert!(
            update.tree.is_some(),
            "a partial tree before the client asked"
        );
    }
    reopened.activate();
    let update = reopened
        .service(&mut rt, "Hex")
        .expect("the reopened window's tree");
    assert!(update.tree.is_some());
    assert!(
        update
            .nodes
            .iter()
            .any(|(_, node)| node.author_id() == Some("transcription-control")),
        "the reopened window shows Settings"
    );
}

#[test]
fn airpods_direct_capture_lab_switch_is_off_by_default_and_flips_through_accessibility() {
    let mut rt = runtime("linux-labs");
    assert!(!rt.state.settings.labs.airpods_direct_capture);
    let row = node(&rt, "lab-airpods-direct-capture");
    assert_eq!(row["role"], "switch");
    assert_eq!(name(&row), "AirPods direct microphone");
    assert!(!states(&row).contains(&"checked"));

    assert!(rt.accessibility_action("lab-airpods-direct-capture", Action::Click, None));
    settle(&mut rt);
    assert!(rt.state.settings.labs.airpods_direct_capture);
    assert!(states(&node(&rt, "lab-airpods-direct-capture")).contains(&"checked"));
}

#[test]
fn keep_bluetooth_mic_warm_lab_switch_is_off_by_default_and_flips_through_accessibility() {
    let mut rt = runtime("mac-labs");
    assert!(!rt.state.settings.labs.keep_bluetooth_mic_warm);
    let row = node(&rt, "lab-keep-bluetooth-mic-warm");
    assert_eq!(row["role"], "switch");
    assert_eq!(name(&row), "Keep Bluetooth microphone warm");
    assert!(!states(&row).contains(&"checked"));

    assert!(rt.accessibility_action("lab-keep-bluetooth-mic-warm", Action::Click, None));
    settle(&mut rt);
    assert!(rt.state.settings.labs.keep_bluetooth_mic_warm);
    assert!(states(&node(&rt, "lab-keep-bluetooth-mic-warm")).contains(&"checked"));
}

#[test]
fn airpods_stereo_lab_switch_is_off_by_default_and_flips_through_accessibility() {
    let mut rt = runtime("mac-labs");
    assert!(!rt.state.settings.labs.airpods_stereo);
    let row = node(&rt, "lab-airpods-stereo");
    assert_eq!(row["role"], "switch");
    assert_eq!(name(&row), "Keep AirPods in stereo");
    assert!(!states(&row).contains(&"checked"));

    assert!(rt.accessibility_action("lab-airpods-stereo", Action::Click, None));
    settle(&mut rt);
    assert!(rt.state.settings.labs.airpods_stereo);
    assert!(states(&node(&rt, "lab-airpods-stereo")).contains(&"checked"));
}

#[test]
fn classic_indicator_lab_switch_is_off_by_default_and_flips_through_accessibility() {
    let mut rt = runtime("mac-labs");
    assert!(!rt.state.settings.labs.classic_indicator);
    let row = node(&rt, "lab-classic-indicator");
    assert_eq!(row["role"], "switch");
    assert_eq!(name(&row), "Classic indicator");
    assert!(!states(&row).contains(&"checked"));

    assert!(rt.accessibility_action("lab-classic-indicator", Action::Click, None));
    settle(&mut rt);
    assert!(rt.state.settings.labs.classic_indicator);
    assert!(states(&node(&rt, "lab-classic-indicator")).contains(&"checked"));
}

#[cfg(target_os = "macos")]
#[test]
fn liquid_glass_hud_lab_switch_is_off_by_default_and_flips_through_accessibility() {
    let mut rt = runtime("mac-labs");
    assert!(!rt.state.settings.labs.liquid_glass_hud);
    let row = node(&rt, "lab-liquid-glass-hud");
    assert_eq!(row["role"], "switch");
    assert_eq!(name(&row), "Liquid Glass HUD");
    assert!(!states(&row).contains(&"checked"));

    assert!(rt.accessibility_action("lab-liquid-glass-hud", Action::Click, None));
    settle(&mut rt);
    assert!(rt.state.settings.labs.liquid_glass_hud);
    assert!(states(&node(&rt, "lab-liquid-glass-hud")).contains(&"checked"));
}

#[cfg(target_os = "macos")]
#[test]
fn voice_remote_lab_switch_is_off_by_default_and_flips_through_accessibility() {
    let mut rt = runtime("mac-labs");
    assert!(!rt.state.settings.labs.voice_remote);
    let row = node(&rt, "lab-voice-remote");
    assert_eq!(row["role"], "switch");
    assert_eq!(name(&row), "Voice remote");
    assert!(!states(&row).contains(&"checked"));

    assert!(rt.accessibility_action("lab-voice-remote", Action::Click, None));
    settle(&mut rt);
    assert!(rt.state.settings.labs.voice_remote);
    assert!(states(&node(&rt, "lab-voice-remote")).contains(&"checked"));
}

#[test]
fn meetings_without_speech_offer_the_saved_audio_directly() {
    use platform::{MeetingRequest, PlatformHost, PlatformRequest};
    let mut rt = runtime("meetings-failed");
    assert!(rt.find("meeting-reveal-audio").is_none());
    let empty = rt
        .state
        .meetings
        .meetings
        .iter_mut()
        .find(|m| m.id == "preview-failed")
        .unwrap();
    empty.has_saved_audio = true;
    empty.status = meetings::Status::Complete;
    empty.error = None;
    let folder = empty.folder.clone();
    rt.invalidate();
    settle(&mut rt);
    assert!(
        texts(&rt)
            .iter()
            .any(|text| text == "No speech was transcribed.")
    );
    assert_eq!(name(&node(&rt, "meeting-reveal-audio")), "Reveal files");
    assert!(rt.accessibility_action("meeting-reveal-audio", Action::Click, None));
    settle(&mut rt);
    let PlatformHost::Fixture(sent) = &rt.state.host else {
        panic!("expected fixture host")
    };
    assert_eq!(
        sent.as_slice(),
        [PlatformRequest::Meeting(MeetingRequest::Reveal(
            crate::meeting::RevealTarget::Folder(folder)
        ))]
    );
}

#[test]
fn meetings_disclose_cloud_audio_before_and_after_opt_in() {
    use crate::transcription::models::TranscriptionModelId;
    let mut rt = runtime("cantrip-meetings");
    let disclosure = "Cloud speech providers can receive your microphone and call audio.";
    assert!(texts(&rt).iter().any(|text| text == disclosure));
    rt.update(|ui, _| ui.settings.meetings.enabled = false);
    settle(&mut rt);
    assert!(rt.find("meetings-turn-on").is_some());
    assert!(texts(&rt).iter().any(|text| text == disclosure));
    rt.update(|ui, _| ui.settings.transcription.model = TranscriptionModelId::ParakeetV3);
    settle(&mut rt);
    assert!(!texts(&rt).iter().any(|text| text == disclosure));
    rt.update(|ui, _| ui.settings.transcription.model = TranscriptionModelId::OpenRouterAudio);
    settle(&mut rt);
    assert!(rt.accessibility_action("meetings-turn-on", Action::Click, None));
    settle(&mut rt);
    assert!(rt.find("meeting-cloud-audio").is_some());
}

fn texts(rt: &Runtime<Ui>) -> Vec<String> {
    rt.elements().into_iter().filter_map(|e| e.text).collect()
}

#[test]
fn cantrip_production_panels_show_archive_progress_and_recovery() {
    let tour = runtime("cantrip-onboarding");
    let tour_copy = texts(&tour).join(" ");
    assert!(tour_copy.contains("Setting up Cantrip"), "{tour_copy}");
    assert!(
        tour_copy.contains("Cloud models receive audio"),
        "{tour_copy}"
    );
    let settings = runtime("cantrip-settings");
    let copy = texts(&settings).join(" ");
    assert!(copy.contains("Ready"), "{copy}");
    for expected in [
        "Cloud access",
        "Transcription",
        "Share audio and vocabulary hints.",
        "Editing",
        "Share transcripts, vocabulary and optional context.",
        "Dictation",
    ] {
        assert!(copy.contains(expected), "{copy}");
    }
    assert!(copy.contains("More settings") && copy.contains("Offline backup ready"));
    assert!(copy.contains("Audio and text saved on this device"));
    assert!(copy.contains("Recent activity") && copy.contains("45 min"));
    assert!(settings.find("cantrip-cleanup-model-control").is_none());
    assert!(settings.find("transcription-control").is_none());
    for permission in ["cloud-audio", "cloud-text"] {
        assert!(states(&node(&settings, permission)).contains(&"checked"));
    }
    assert_eq!(name(&node(&settings, "shortcut-hint")), "Change shortcut");
    assert!(states(&node(&settings, "style-clean")).contains(&"checked"));
    assert!(!copy.contains("key ready") && !copy.contains("→"));
    assert!(!copy.contains("Local archive keeps audio and text"));
    let advanced = at_size("cantrip-advanced", (980.0, 1720.0));
    let copy = texts(&advanced).join(" ");
    assert!(
        copy.contains("GPT-6.1 Terra") && copy.contains("Gemini Transcribe 1"),
        "{copy}"
    );
    assert_eq!(
        name(&node(&advanced, "cantrip-cleanup-model-control")),
        "Cleanup model"
    );
    assert_eq!(
        name(&node(&advanced, "transcription-control")),
        "Speech model"
    );
    assert!(
        copy.contains("Local archive keeps audio and text"),
        "{copy}"
    );
    assert!(!copy.contains("/Users/"));
    let local = runtime("cantrip-local");
    assert!(!texts(&local).join(" ").contains("Recent activity"));
    for key in ["cloud-audio", "cloud-text"] {
        assert!(!states(&node(&local, key)).contains(&"checked"));
    }
    let setup = runtime("cantrip-setup-required");
    assert!(setup.find("transcription-control").is_some());
    assert!(setup.find("cantrip-cleanup-model-control").is_some());
    let copy = texts(&setup).join(" ");
    assert!(
        copy.contains("Missing Gemini key") && copy.contains("Missing OpenRouter key"),
        "{copy}"
    );
    assert!(copy.contains("Setup required"), "{copy}");
    assert_eq!(name(&node(&setup, "dictation-hotkey")), "Set shortcut");
    let transcribing = runtime("cantrip-transcribing");
    assert!(texts(&transcribing).iter().any(|line| line == "Processing"));
    let picker = runtime("cantrip-cloud-picker");
    assert!(
        texts(&picker)
            .iter()
            .any(|line| line == "Offline backup ready")
    );
    assert!(picker.find("fallback-local-row").is_none());
    let mut history = runtime("cantrip-history-fallback");
    assert_eq!(name(&node(&history, "again-copy-audio")), "Copy audio");
    assert!(texts(&history).iter().any(|line| line == "Fallback used"));
    let (x, y) = history.find("retry-cleanup").unwrap();
    history.pointer_down(x, y);
    history.pointer_up(x, y);
    settle(&mut history);
    // A preview cannot send data to a provider, even via a scripted click.
    assert!(history.state.history.again.is_none());
}

#[test]
fn cantrip_output_shortcuts_have_named_recorders_and_distinct_targets() {
    let mut rt = at_size("cantrip-advanced", (980.0, 1720.0));
    assert!(
        texts(&rt)
            .join(" ")
            .contains("The app must accept WAV files.")
    );
    let hint = texts(&rt).join(" ");
    assert!(hint.contains("cantrip cloud access · cantrip settings list"));
    let (x, y) = rt.find("agent-prompt-teach").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert!(
        rt.copy_request
            .as_deref()
            .unwrap()
            .contains("cantrip cloud access CHOICE --dry-run --json")
    );
    assert!(hint.contains("Press once to record hands-free."));
    #[cfg(target_os = "macos")]
    assert!(hint.contains("Tap both Option keys together"));
    for (key, label, target) in [
        (
            "audio-dictation-hotkey",
            "Audio file",
            ShortcutTarget::AudioDictation,
        ),
        (
            "raw-dictation-hotkey",
            "Raw transcript",
            ShortcutTarget::RawDictation,
        ),
        (
            "clean-dictation-hotkey",
            "Clean",
            ShortcutTarget::CleanDictation,
        ),
        (
            "elevate-dictation-hotkey",
            "Elevate",
            ShortcutTarget::ElevateDictation,
        ),
    ] {
        assert_eq!(name(&node(&rt, key)), format!("Set shortcut · {label}"));
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(&mut rt);
        assert!(
            matches!(rt.state.capture, settings::Capture::Listening { target: active, .. } if active == target)
        );
        rt.key(rune::KeyEvent {
            key: rune::Key::Escape,
            mods: rune::Mods::default(),
        });
        settle(&mut rt);
        assert_eq!(rt.state.capture, settings::Capture::Idle);
    }
    assert!(rt.find("paste-last-hotkey").is_some());
}

#[test]
fn cantrip_audio_only_history_offers_the_file_instead_of_empty_text() {
    let rt = runtime("cantrip-history-audio");
    assert_eq!(name(&node(&rt, "again-copy-audio")), "Copy audio");
    assert_eq!(name(&node(&rt, "history-again-trigger")), "Transcribe");
    assert!(texts(&rt).iter().any(|text| text == "Audio file"));
    assert!(rt.find("history-copy").is_none());
    assert!(rt.find("retry-cleanup").is_none());
}

#[test]
fn cantrip_paper_radio_controls_drive_the_actual_panes() {
    let mut rt = at_size("cantrip-settings", (860.0, 560.0));
    let activate = |rt: &mut Runtime<Ui>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(rt);
    };
    for (key, audio, text) in [
        ("cloud-text", true, false),
        ("cloud-audio", false, false),
        ("cloud-text", false, true),
        ("cloud-audio", true, true),
    ] {
        activate(&mut rt, key);
        assert_eq!(
            states(&node(&rt, "cloud-audio")).contains(&"checked"),
            audio
        );
        assert_eq!(states(&node(&rt, "cloud-text")).contains(&"checked"), text);
    }
    activate(&mut rt, "advanced-toggle");
    for (field, title) in [
        ("transcription-control", "Speech model"),
        ("cantrip-cleanup-model-control", "Cleanup model"),
    ] {
        activate(&mut rt, field);
        assert_eq!(name(&node(&rt, "transcription-picker")), title);
        assert!(rt.find("model-search").is_some());
        assert!(rt.find("refresh-catalog").is_some());
        assert!(rt.find("model-0").is_some());
        activate(&mut rt, "models-openrouter");
        assert!(name(&node(&rt, "model-0")).contains("OpenRouter"));
        activate(&mut rt, "models-gemini");
        assert!(name(&node(&rt, "model-0")).contains("Gemini"));
        activate(&mut rt, "model-search");
        rt.key(rune::KeyEvent {
            key: rune::Key::Text("2.5 pro".into()),
            mods: rune::Mods::default(),
        });
        settle(&mut rt);
        assert!(name(&node(&rt, "model-0")).contains("2.5 Pro"));
        assert!(rt.find("model-1").is_none());
        activate(&mut rt, "refresh-catalog");
        assert!(rt.find("model-1").is_none());
        activate(&mut rt, "close-picker");
        assert!(rt.find("model-search").is_none());
    }
    activate(&mut rt, "style-raw");
    assert!(states(&node(&rt, "style-raw")).contains(&"checked"));
    assert!(rt.find("cantrip-cleanup-model-control").is_none());
    activate(&mut rt, "style-elevate");
    assert!(
        a11y_value(&rt, "cantrip-cleanup-model-control")
            .unwrap()
            .contains("Inkling")
    );
    activate(&mut rt, "shortcut-hint");
    assert!(rt.state.advanced.contains(&Pane::General));
    assert_eq!(name(&node(&rt, "dictation-hotkey")), "Change shortcut");
    for pane in [Pane::History, Pane::Meetings, Pane::General] {
        activate(&mut rt, pane.key());
        assert_eq!(rt.state.pane, pane);
    }
}
