use super::*;
use crate::app_settings::{
    CONTROL_KEY_MASK, LEFT_OPTION_MASK, OPTION_KEY_MASK, RIGHT_OPTION_MASK, modifiers_from_flags,
};
use HotkeyAction::{Finish, Start};
use InputEvent::{Flags, MouseDown};

const OPTION: u64 = OPTION_KEY_MASK | RIGHT_OPTION_MASK;
const CHORD: u64 = OPTION | CONTROL_KEY_MASK;
const A: u16 = 0;

fn at(ms: u64) -> CaptureInstant {
    CaptureInstant::ZERO + Duration::from_millis(ms)
}

fn key(code: u16, down: bool, flags: u64) -> InputEvent {
    InputEvent::Key { code, down, flags }
}

fn hidden_key(ms: u64) -> InputEvent {
    InputEvent::PhysicalKeyDown {
        code: A,
        timing: HidTiming {
            raw: 0,
            clock: HidClock::Nanos,
            received_at: at(ms),
        },
    }
}

fn primary() -> DictationHotkey {
    let mut machine = DictationHotkey::with_binding(
        false,
        at(0),
        true,
        RuntimeHotkey {
            modifiers: modifiers_from_flags(OPTION_KEY_MASK),
            key_code: None,
        },
    );
    machine.set_keyboard_lock(true);
    machine
}

#[test]
fn hold_and_double_tap_keep_their_start_gestures_then_a_fresh_tap_finishes_on_release() {
    for option in [OPTION, OPTION_KEY_MASK | LEFT_OPTION_MASK] {
        let mut machine = primary();
        assert_eq!(machine.process(Flags(option), at(0)), Some(Start));
        assert!(!machine.can_latch());
        assert_eq!(machine.process(Flags(0), at(900)), Some(Finish));

        assert_eq!(machine.process(Flags(option), at(1400)), Some(Start));
        assert_eq!(machine.process(Flags(0), at(1450)), Some(Finish));
        assert_eq!(machine.process(Flags(option), at(1500)), Some(Start));
        assert!(machine.can_latch());
        assert_eq!(machine.process(Flags(0), at(1540)), None);
        assert!(machine.is_locked());
        assert_eq!(machine.process(Flags(option), at(4000)), None);
        machine.set_keyboard_lock(true);
        assert!(machine.is_locked() && machine.can_latch());
        assert_eq!(machine.process(Flags(0), at(4070)), Some(Finish));
        assert!(!machine.is_recording());
    }
}

#[test]
fn working_while_locked_never_commits_the_take() {
    for events in [
        vec![
            Flags(OPTION),
            Flags(CHORD),
            key(A, true, CHORD),
            key(A, false, CHORD),
            Flags(OPTION),
        ],
        vec![Flags(CONTROL_KEY_MASK), Flags(CHORD), Flags(OPTION)],
        vec![Flags(OPTION), MouseDown],
        vec![Flags(OPTION), hidden_key(20)],
        vec![Flags(OPTION), key(A, true, OPTION), key(A, false, OPTION)],
        vec![
            Flags(OPTION),
            key(ESCAPE_KEY_CODE, true, OPTION),
            key(ESCAPE_KEY_CODE, false, OPTION),
        ],
        vec![
            key(ESCAPE_KEY_CODE, true, 0),
            key(ESCAPE_KEY_CODE, false, 0),
        ],
        vec![key(A, true, 0), Flags(OPTION), key(A, false, OPTION)],
    ] {
        let mut machine = primary();
        assert!(machine.lock());
        for (i, event) in events.into_iter().enumerate() {
            let now = at(i as u64 * 20);
            assert_eq!(machine.process(event, now), None, "{event:?}");
            assert!(machine.is_locked());
            assert!(!machine.takes_escape(now));
            assert_eq!(machine.recording_cancel(), None);
        }
        assert_eq!(machine.process(Flags(0), at(150)), None);
        assert_eq!(machine.process(Flags(OPTION), at(240)), None);
        assert_eq!(machine.process(Flags(0), at(270)), Some(Finish));
    }
}

#[test]
fn hidden_key_overtaking_option_and_a_long_hold_are_not_taps() {
    let mut machine = primary();
    assert!(machine.lock());
    assert_eq!(machine.process(hidden_key(60), at(60)), None);
    assert_eq!(machine.process(Flags(OPTION), at(30)), None);
    assert_eq!(machine.process(Flags(0), at(110)), None);
    assert_eq!(machine.process(Flags(OPTION), at(300)), None);
    assert_eq!(machine.process(Flags(0), at(800)), None);
    assert!(machine.is_locked());
}

#[test]
fn recovery_after_a_missed_option_up_keeps_the_lock_and_forgets_the_tap() {
    let mut machine = primary();
    assert!(machine.lock());
    assert_eq!(machine.process(Flags(OPTION), at(10)), None);
    for ms in [30, 140] {
        machine.recover_stale_keys_with(|| at(ms), || 0, |_| false);
    }
    // Even a late key-up within the tap window cannot finish after recovery.
    assert_eq!(machine.process(Flags(0), at(160)), None);
    assert!(machine.is_locked());
    assert_eq!(machine.process(Flags(OPTION), at(200)), None);
    assert_eq!(machine.process(Flags(0), at(260)), Some(Finish));
}

#[test]
fn a_deliberately_bound_cancel_still_works_and_typing_escape_does_not_cancel() {
    let mut machine = primary();
    let cancel = RuntimeHotkey {
        modifiers: modifiers_from_flags(CHORD),
        key_code: Some(8),
    };
    machine.set_cancel(Some(cancel));
    machine.set_cancel_in_any_mode(true);
    assert!(machine.lock());
    assert_eq!(machine.recording_cancel(), Some(cancel));
    assert_eq!(machine.process(key(ESCAPE_KEY_CODE, true, 0), at(50)), None);
    assert_eq!(
        machine.process(key(ESCAPE_KEY_CODE, false, 0), at(60)),
        None
    );
    assert_eq!(machine.process(Flags(OPTION), at(65)), None);
    assert_eq!(machine.process(Flags(CHORD), at(70)), None);
    assert_eq!(
        machine.process(key(8, true, CHORD), at(80)),
        Some(HotkeyAction::CancelShortcut)
    );
    assert!(!machine.is_recording());
}

#[test]
fn output_handoff_tracks_releases_and_ignores_repeat_until_a_fresh_press() {
    let mut owner = primary();
    let mut selector = DictationHotkey::with_binding(
        false,
        at(0),
        false,
        RuntimeHotkey {
            modifiers: modifiers_from_flags(CHORD),
            key_code: Some(A),
        },
    );
    selector.set_toggle(true);
    let down = key(A, true, CHORD);
    let up = key(A, false, CHORD);
    assert_eq!(owner.process(Flags(OPTION), at(10)), Some(Start));
    assert!(!owner.lock_preserving_keys());
    assert_eq!(selector.process(Flags(OPTION), at(10)), None);
    assert_eq!(
        owner.process(Flags(CHORD), at(20)),
        Some(HotkeyAction::Discard(DiscardCause::ExtraModifier))
    );
    assert_eq!(selector.process(Flags(CHORD), at(20)), None);
    assert_eq!(owner.process(down, at(30)), None);
    assert_eq!(selector.process(down, at(30)), Some(Start));
    assert!(selector.can_latch());
    selector.release_selector();
    assert!(owner.lock_preserving_keys());
    assert_eq!(owner.tracked_key_codes(), [A]);
    assert_eq!(selector.tracked_key_codes(), [A]);
    assert_eq!(selector.process(down, at(140)), None);
    assert_eq!(selector.process(up, at(160)), None);
    assert_eq!(selector.process(down, at(220)), Some(Start));
    assert_eq!(owner.process(up, at(160)), None);
    assert_eq!(owner.process(Flags(OPTION), at(180)), None);
    assert_eq!(owner.process(Flags(0), at(190)), None);
    assert!(owner.is_locked());
}
