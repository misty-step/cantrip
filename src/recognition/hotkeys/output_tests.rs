use super::*;
use crate::app_settings::{
    CONTROL_KEY_MASK, HotkeyModifiers, OPTION_KEY_MASK, RIGHT_OPTION_MASK, RuntimeHotkey,
    RuntimeHotkeys,
};
use InputEvent::Flags;
use Shortcut::{Audio, Clean, Dictation, Elevate, Raw};
use std::time::Duration;

const OPTION: u64 = OPTION_KEY_MASK | RIGHT_OPTION_MASK;
const CTRL: u64 = CONTROL_KEY_MASK;
const BOTH: u64 = CTRL | OPTION;

fn bindings() -> RuntimeHotkeys {
    let key = |code| {
        Some(RuntimeHotkey {
            modifiers: HotkeyModifiers::control_option(),
            key_code: Some(code),
        })
    };
    RuntimeHotkeys {
        dictation: RuntimeHotkey {
            modifiers: HotkeyModifiers::option(),
            key_code: None,
        },
        audio_dictation: key(0),
        raw_dictation: key(15),
        clean_dictation: key(8),
        elevate_dictation: key(14),
        ..RuntimeHotkeys::default()
    }
}

fn key(code: u16, down: bool, flags: u64) -> InputEvent {
    InputEvent::Key { code, down, flags }
}

struct Listener {
    keys: Hotkeys,
    settings: RuntimeHotkeys,
    at: CaptureInstant,
    starts: Vec<Shortcut>,
    finishes: Vec<bool>,
}

impl Listener {
    fn new() -> Self {
        Self {
            keys: super::tests::hotkeys(),
            settings: bindings(),
            at: CaptureInstant::ZERO,
            starts: vec![],
            finishes: vec![],
        }
    }

    fn send(&mut self, events: impl IntoIterator<Item = InputEvent>) {
        for event in events {
            self.at = self.at + Duration::from_millis(40);
            self.keys.configure_with(self.settings, self.at);
            for (owner, action) in self.keys.process(event, self.at) {
                let (raw, _) = self.keys.resolve_action(owner, action);
                match action {
                    HotkeyAction::Start => self.starts.push(owner),
                    HotkeyAction::Finish => self.finishes.push(raw),
                    HotkeyAction::Discard(_) => (),
                    _ => panic!("unexpected action {action:?} on {event:?}"),
                }
            }
        }
    }

    fn chord(&mut self, first: u64, code: u16) {
        self.send([
            Flags(first),
            Flags(BOTH),
            key(code, true, BOTH),
            key(code, true, BOTH),
            key(code, false, BOTH),
            Flags(first),
            Flags(0),
        ]);
    }
}

#[test]
fn single_press_latches_switches_and_finishes_even_with_option_first() {
    for first in [CTRL, OPTION] {
        for (code, output) in [(0, Audio), (15, Raw), (8, Clean), (14, Elevate)] {
            let mut l = Listener::new();
            l.chord(first, code);
            assert_eq!(l.keys.listening_output(), Some(output));
            assert!(l.keys.keyboard().unwrap().allow_audio);
            assert!(l.finishes.is_empty());
            let count = l.starts.len();
            for (k, selected) in [
                (
                    if output == Elevate { 8 } else { 14 },
                    if output == Elevate { Clean } else { Elevate },
                ),
                (0, Audio),
                (8, Clean),
                (15, Raw),
            ] {
                l.chord(first, k);
                assert_eq!(l.keys.listening_output(), Some(selected));
                assert!(l.finishes.is_empty());
                assert_eq!(l.starts.len(), count);
            }
            l.chord(first, 15);
            assert_eq!(l.finishes, [true]);
            assert!(!l.keys.any_recording());
            assert!(l.keys.active.is_none());
        }
    }
}

#[test]
fn double_tap_right_option_then_work_and_change_output_without_restarting() {
    let mut l = Listener::new();
    l.send([Flags(OPTION), Flags(0), Flags(OPTION), Flags(0)]);
    assert_eq!(l.keys.listening_output(), Some(Dictation));
    assert!(l.keys.keyboard().unwrap().allow_audio);
    l.starts.clear();
    l.finishes.clear();
    l.at = l.at + Duration::from_secs(45 * 60);
    for code in [53, 0, 8, 14, 15, 36, 53] {
        l.send([key(code, true, 0), key(code, false, 0)]);
    }
    assert!(!l.keys.takes_escape(l.at));
    assert!(l.keys.recording_cancel().is_none());
    l.send([
        Flags(OPTION),
        key(124, true, OPTION),
        key(124, false, OPTION),
        Flags(0),
    ]);
    l.send([Flags(OPTION), InputEvent::MouseDown, Flags(0)]);
    assert_eq!(l.keys.listening_output(), Some(Dictation));
    l.send([Flags(CTRL), Flags(BOTH)]);
    for (code, output) in [(15, Raw), (8, Clean), (0, Audio), (14, Elevate)] {
        l.send([key(code, true, BOTH), key(code, false, BOTH)]);
        assert_eq!(l.keys.listening_output(), Some(output));
    }
    l.send([Flags(OPTION), Flags(0)]);
    assert!(l.finishes.is_empty() && l.starts.is_empty());
    l.send([Flags(OPTION), Flags(0)]);
    assert_eq!(l.finishes, [false]);
    assert!(l.keys.keyboard().is_none());
    l.send([Flags(OPTION)]);
    assert!(!l.keys.keyboard().unwrap().allow_audio);
    l.at = l.at + Duration::from_secs(1);
    l.send([Flags(0)]);
    assert!(!l.keys.any_recording());
}

#[test]
fn output_selection_follows_the_bound_key_codes_across_layouts() {
    let mut l = Listener::new();
    for (code, binding) in [
        (31, &mut l.settings.raw_dictation),
        (34, &mut l.settings.clean_dictation),
        (2, &mut l.settings.elevate_dictation),
    ] {
        binding.as_mut().unwrap().key_code = Some(code);
    }
    l.chord(CTRL, 0);
    for (code, expected) in [(31, Raw), (34, Clean), (2, Elevate), (0, Audio)] {
        l.chord(OPTION, code);
        assert_eq!(l.keys.listening_output(), Some(expected));
    }
    l.chord(CTRL, 0);
    assert_eq!(l.starts, [Audio]);
    assert_eq!(l.finishes, [false]);
}

#[test]
fn command_and_already_streaming_takes_do_not_become_audio() {
    let mut l = Listener::new();
    assert!(l.keys.dictation.lock());
    l.keys.begin_capture(Dictation, true);
    l.chord(CTRL, 0);
    assert!(l.keys.listening_output().is_none());
    assert!(l.keys.active.as_ref().unwrap().raw);
    assert!(l.starts.is_empty() && l.finishes.is_empty());

    let mut l = Listener::new();
    l.settings.audio_dictation = None;
    l.chord(CTRL, 8);
    // Simulate a take already streaming for Stop phrase. Eligibility is
    // frozen at the press and a menu or later binding cannot change it.
    l.keys
        .active
        .as_mut()
        .unwrap()
        .keyboard
        .as_mut()
        .unwrap()
        .allow_audio = false;
    let menu = l.keys.output_menu().unwrap();
    assert!(
        l.keys
            .choose(output_menu::Selection {
                menu,
                output: Some(crate::dictation::indicator::ListeningOutput::Audio),
            })
            .is_empty()
    );
    assert_eq!(l.keys.listening_output(), Some(Clean));
    l.settings = bindings();
    l.chord(CTRL, 0);
    assert_eq!(l.keys.listening_output(), Some(Clean));
    l.chord(CTRL, 8);
    assert_eq!(l.finishes, [false]);
}

#[test]
fn both_options_cycle_without_global_shortcuts_and_do_not_finish() {
    let left = OPTION_KEY_MASK | crate::app_settings::LEFT_OPTION_MASK;
    let pair = left | OPTION;
    let mut l = Listener::new();
    l.settings.clean_dictation = None;
    l.settings.audio_dictation = None;
    l.settings.raw_dictation = None;
    l.settings.elevate_dictation = None;
    l.settings.cancel = Some(crate::app_settings::HotkeyBinding::cancel_default().runtime());
    l.settings.cancel_any_mode = true;
    l.send([Flags(OPTION), Flags(0), Flags(OPTION), Flags(0)]);
    l.starts.clear();
    l.finishes.clear();
    for (first, output) in [
        (left, Audio),
        (OPTION, Raw),
        (OPTION, Clean),
        (OPTION, Elevate),
        (left, Audio),
    ] {
        l.send([Flags(first), Flags(pair), Flags(OPTION), Flags(0)]);
        assert_eq!(l.keys.listening_output(), Some(output));
        assert_eq!(l.keys.recording_cancel(), None);
        l.send([key(53, true, 0), key(53, false, 0)]);
    }
    l.send([
        Flags(OPTION),
        Flags(pair),
        key(0, true, pair),
        key(0, false, pair),
        Flags(0),
    ]);
    assert_eq!(l.keys.listening_output(), Some(Audio));
    l.send([Flags(OPTION), Flags(pair), Flags(0)]);
    assert_eq!(l.keys.listening_output(), Some(Raw));
    assert!(l.starts.is_empty() && l.finishes.is_empty());
    l.send([Flags(OPTION), Flags(0)]);
    assert_eq!(l.finishes, [true]);
}

#[test]
fn idle_pair_opens_the_picker_without_latching_or_leaving_a_double_tap() {
    let left = OPTION_KEY_MASK | crate::app_settings::LEFT_OPTION_MASK;
    for first in [left, OPTION] {
        let mut l = Listener::new();
        l.send([Flags(first), Flags(left | OPTION), Flags(first), Flags(0)]);
        assert!(std::mem::take(&mut l.keys.open_picker));
        assert!(l.finishes.is_empty());
        assert!(!l.keys.any_recording());
        assert!(l.keys.active.is_none());
        l.send([Flags(OPTION), Flags(0)]);
        assert!(!l.keys.any_recording());
        assert!(!l.keys.open_picker);
    }
}

#[test]
fn slow_modifiers_chords_and_clicks_are_not_an_idle_picker_gesture() {
    let pair = OPTION | crate::app_settings::LEFT_OPTION_MASK;
    for event in [key(8, true, pair), InputEvent::MouseDown, Flags(BOTH)] {
        let mut l = Listener::new();
        l.send([Flags(OPTION), Flags(pair), event, Flags(0)]);
        assert!(!l.keys.open_picker);
    }
    let mut l = Listener::new();
    l.send([Flags(OPTION)]);
    l.at = l.at + Duration::from_secs(3);
    l.send([Flags(pair), Flags(0)]);
    assert!(!l.keys.open_picker);
    assert_eq!(l.finishes, [false]);
}

#[test]
fn menu_starts_changes_and_finishes_only_the_original_take() {
    use crate::dictation::indicator::ListeningOutput as O;
    use output_menu::{Menu, Selection};
    for (choice, expected) in [
        (O::Audio, Audio),
        (O::Raw, Raw),
        (O::Clean, Clean),
        (O::Elevate, Elevate),
    ] {
        let mut l = Listener::new();
        let start = Selection {
            menu: Menu::Start,
            output: Some(choice),
        };
        let actions = l.keys.choose(start);
        assert_eq!(actions, [(expected, HotkeyAction::Start)]);
        l.keys.resolve_action(expected, HotkeyAction::Start);
        let initial = l.keys.output_menu().unwrap();
        assert!(l.keys.choose(start).is_empty(), "stale idle menu");
        assert!(
            l.keys
                .choose(Selection {
                    menu: initial,
                    output: Some(choice)
                })
                .is_empty()
        );
        assert_eq!(l.keys.listening_output(), Some(expected));
        assert!(
            l.keys
                .choose(Selection {
                    menu: initial,
                    output: Some(O::Raw)
                })
                .is_empty()
        );
        assert_eq!(l.keys.listening_output(), Some(Raw));
        let stop = Selection {
            menu: l.keys.output_menu().unwrap(),
            output: None,
        };
        assert_eq!(l.keys.choose(stop), [(Dictation, HotkeyAction::Finish)]);
        assert!(l.keys.resolve_action(Dictation, HotkeyAction::Finish).0);
        assert_eq!(l.keys.output_menu(), Some(Menu::Start));
        assert!(l.keys.choose(stop).is_empty());
        let actions = l.keys.choose(Selection {
            menu: Menu::Start,
            output: Some(O::Raw),
        });
        assert_eq!(actions, [(Raw, HotkeyAction::Start)]);
        l.keys.resolve_action(Raw, HotkeyAction::Start);
        assert!(l.keys.choose(stop).is_empty(), "late stop on a new take");
        assert_eq!(l.keys.listening_output(), Some(Raw));
    }
}

#[test]
fn radial_changes_a_held_take_without_latching_or_moving_release() {
    use crate::dictation::indicator::ListeningOutput;
    let mut l = Listener::new();
    l.send([Flags(OPTION)]);
    let menu = l.keys.radial_menu().unwrap();
    let choice = output_menu::Selection {
        menu,
        output: Some(ListeningOutput::Raw),
    };
    assert!(l.keys.choose(choice).is_empty());
    assert_eq!(l.keys.listening_output(), None);
    assert_eq!(l.keys.keyboard().unwrap().output, Raw);
    l.at = l.at + Duration::from_secs(2);
    l.send([Flags(0)]);
    assert_eq!(l.finishes, [true]);
    assert!(l.keys.radial_menu().is_none());
    assert!(l.keys.choose(choice).is_empty());
    assert!(!l.keys.any_recording());
}

#[test]
fn hands_free_shortcuts_and_menus_share_one_recording_palette() {
    use crate::dictation::indicator::{
        DictationIndicatorEvent as Event, IndicatorModel, ListeningOutput as Output, Readout,
    };
    use std::time::Instant;

    let mut listener = Listener::new();
    listener.chord(CTRL, 8);
    let id = listener.keys.active.as_ref().unwrap().id;
    let start = Instant::now();
    let mut hud = IndicatorModel::new(Default::default(), start);
    hud.handle(Event::Started, start, false);
    let mut now = start;
    let mut check = |keys: &Hotkeys, expected, ink: [f32; 4]| {
        assert_eq!(keys.active.as_ref().unwrap().id, id);
        let flavour = keys.listening_output().unwrap().flavour();
        let previous = hud.frame().ink_mix;
        hud.handle(Event::ListeningOutput(flavour), now, false);
        hud.handle(Event::meter(&[-0.2, 0.2]).unwrap(), now, false);
        if now != start {
            assert_eq!(hud.frame().ink_mix, previous);
        }
        now += Duration::from_millis(300);
        let frame = hud.step(now, 0.016, false);
        assert_eq!(frame.readout, Readout::HandsFree(expected));
        assert_eq!(frame.ink_mix, ink);
        assert_eq!(frame.output_mix, [0., 0., 1., 0.]);
        assert_eq!(frame.flow_seconds, (now - start).as_secs_f32());
    };

    check(&listener.keys, Output::Clean, [0., 0., 1., 0.]);
    listener.chord(OPTION, 14);
    check(&listener.keys, Output::Elevate, [0., 0., 0., 1.]);
    let pair = OPTION | crate::app_settings::LEFT_OPTION_MASK;
    listener.send([Flags(OPTION), Flags(pair), Flags(0)]);
    check(&listener.keys, Output::Audio, [1., 0., 0., 0.]);

    let keys = &mut listener.keys;
    let status = output_menu::Selection {
        menu: keys.output_menu().unwrap(),
        output: Some(Output::Raw),
    };
    assert!(keys.choose(status).is_empty());
    check(keys, Output::Raw, [0., 1., 0., 0.]);
    let fan = output_menu::Selection {
        menu: keys.radial_menu().unwrap(),
        output: Some(Output::Clean),
    };
    assert!(keys.choose(fan).is_empty());
    check(keys, Output::Clean, [0., 0., 1., 0.]);
    assert_eq!(listener.starts, [Clean]);
    assert!(listener.finishes.is_empty());
}
