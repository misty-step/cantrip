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
    assert!(!l.keys.keyboard().unwrap().allow_audio);
    l.settings = bindings();
    l.chord(CTRL, 0);
    assert_eq!(l.keys.listening_output(), Some(Clean));
    l.chord(CTRL, 8);
    assert_eq!(l.finishes, [false]);
}

#[test]
fn both_options_cycle_assigned_outputs_only_and_do_not_finish() {
    let left = OPTION_KEY_MASK | crate::app_settings::LEFT_OPTION_MASK;
    let pair = left | OPTION;
    let mut l = Listener::new();
    l.settings.clean_dictation = None;
    l.settings.cancel = Some(crate::app_settings::HotkeyBinding::cancel_default().runtime());
    l.settings.cancel_any_mode = true;
    l.send([Flags(OPTION), Flags(0), Flags(OPTION), Flags(0)]);
    l.starts.clear();
    l.finishes.clear();
    for (first, output) in [
        (left, Audio),
        (OPTION, Raw),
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
    l.settings.raw_dictation = None;
    l.settings.elevate_dictation = None;
    l.send([Flags(OPTION), Flags(pair), Flags(0)]);
    assert_eq!(l.keys.listening_output(), Some(Audio));
    assert!(l.starts.is_empty() && l.finishes.is_empty());
    l.send([Flags(OPTION), Flags(0)]);
    assert_eq!(l.finishes, [false]);
}
