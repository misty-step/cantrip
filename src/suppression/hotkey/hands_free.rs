//! Hands-free ownership, including the handoff from an output shortcut.

use super::*;
use crate::caps_lock_dictation::{CapsAction, CapsState, press_action};

impl DictationHotkey {
    /// A capture which is hands-free now or may lock on this release.
    pub fn can_latch(&self) -> bool {
        self.is_locked()
            || matches!(self.state, State::Recording { previous_release, .. }
                if self.toggle || previous_release.is_some())
    }

    /// The primary machine also owns mouse and command captures. Only
    /// keyboard captures defer a modifier-only finish and pass Escape through.
    pub fn set_keyboard_lock(&mut self, enabled: bool) {
        self.keyboard_lock = enabled;
        if !enabled && matches!(self.state, State::LockedTap { .. }) {
            self.state = State::Locked;
        }
    }

    /// Option-down is also the beginning of shortcuts such as ⌥⌃A. Wait for
    /// a clean tap. A key, extra modifier or click invalidates the candidate,
    /// including a key hidden by another app's global shortcut.
    pub(super) fn locked_tap(
        &mut self,
        event: InputEvent,
        now: CaptureInstant,
        trigger_pressed: bool,
    ) -> Option<HotkeyAction> {
        use crate::app_settings::{HotkeyModifiers, LEFT_OPTION_MASK, RIGHT_OPTION_MASK};
        const SIDES: u64 = LEFT_OPTION_MASK | RIGHT_OPTION_MASK;
        let pair = |flags: u64| {
            self.binding.modifiers == HotkeyModifiers::option()
                && self.binding.exact_modifiers(flags)
                && flags & SIDES == SIDES
        };
        match event {
            InputEvent::Flags(flags) if trigger_pressed => {
                self.state = State::LockedTap {
                    started_at: now,
                    both_options: pair(flags),
                };
            }
            InputEvent::Flags(flags) if pair(flags) => {
                if let State::LockedTap { started_at, .. } = self.state {
                    self.state = if now
                        .checked_duration_since(started_at)
                        .is_some_and(|dt| dt <= BOTH_SIDES_WINDOW)
                    {
                        State::LockedTap {
                            started_at,
                            both_options: true,
                        }
                    } else {
                        State::Locked
                    };
                }
            }
            InputEvent::Flags(flags) if flags & HOTKEY_MODIFIERS_MASK == 0 => {
                if let State::LockedTap { started_at, both_options } = self.state
                    && self.held.keys_empty()
                    && now.checked_duration_since(started_at).is_some_and(|d| d < MINIMUM_HOLD_DURATION)
                    // HID evidence can arrive ahead of the modifier-down.
                    && !self.physical_key_downs.iter().any(|(at, ..)| (started_at..=now).contains(at))
                {
                    if both_options {
                        self.state = State::Locked;
                        return Some(HotkeyAction::CycleOutput);
                    }
                    return self.finish_hands_free();
                }
                self.state = State::Locked;
            }
            // A binding may have several modifiers released one by one.
            InputEvent::Flags(flags) if self.binding.covers_modifiers(flags) => {}
            _ => self.state = State::Locked,
        }
        None
    }

    /// A control command can start only on an idle or pending machine.
    pub fn lock(&mut self) -> bool {
        if !matches!(self.state, State::Idle { .. }) && !self.state.is_pending_gesture() {
            return false;
        }
        self.held.clear();
        self.enter_lock();
        true
    }

    /// An output chord can leave the primary machine Dirty by adding a
    /// modifier to a provisional press. Keep tracking its keys through release.
    pub fn lock_preserving_keys(&mut self) -> bool {
        if self.is_recording() {
            return false;
        }
        self.enter_lock();
        true
    }

    /// Lock a held recording so releasing the key keeps recording.
    pub fn lock_active(&mut self) -> bool {
        if !self.is_holding() {
            return false;
        }
        self.enter_lock();
        true
    }

    fn enter_lock(&mut self) {
        self.state = State::Locked;
        self.stale_keys_neutral_since = None;
        self.chord_break_at = None;
        self.cancel_confirm.started(std::time::Instant::now());
    }

    /// The primary machine owns the take. Keep the selector's held key so
    /// autorepeat cannot select twice, even if the modifiers stay down.
    pub fn release_selector(&mut self) {
        self.idle_preserving_keys();
    }

    pub(super) fn idle_preserving_keys(&mut self) {
        self.state = State::IDLE;
        self.stale_keys_neutral_since = None;
        self.chord_break_at = None;
        self.cancel_confirm.ended();
    }

    /// A stop phrase or a deliberate finishing gesture ends only a lock.
    pub fn finish_hands_free(&mut self) -> Option<HotkeyAction> {
        if !self.is_locked() {
            return None;
        }
        self.idle_preserving_keys();
        Some(HotkeyAction::Finish)
    }

    /// A physical Caps Lock press (Labs › Caps Lock dictation). A held
    /// capture or a pending double tap is left alone.
    pub fn caps_lock_toggle(&mut self) -> Option<HotkeyAction> {
        let state = match &self.state {
            State::Idle { .. } => CapsState::Idle,
            State::Locked | State::LockedTap { .. } => CapsState::Recording,
            _ => CapsState::Busy,
        };
        match press_action(state) {
            CapsAction::Start => self.lock().then_some(HotkeyAction::Start),
            CapsAction::Finish => {
                self.held.clear();
                self.finish_hands_free()
            }
            CapsAction::Ignore => None,
        }
    }
}

#[cfg(test)]
mod tests;
