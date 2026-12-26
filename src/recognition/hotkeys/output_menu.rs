//! One menu belongs to one take. The listener owns the actual choice.
//! AppKit only reads a copy and sends the intent back on the control channel.
use std::sync::Mutex;

use super::*;
use crate::app_settings::{
    HOTKEY_MODIFIERS_MASK, HotkeyModifiers, LEFT_OPTION_MASK, RIGHT_OPTION_MASK,
};
use crate::dictation::{
    BOTH_SIDES_WINDOW, DictationFlavour, MINIMUM_HOLD_DURATION, indicator::ListeningOutput,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu {
    Start,
    Recording {
        id: CaptureInstant,
        output: DictationFlavour,
        allow_audio: bool,
    },
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Selection {
    pub menu: Menu,
    /// None is the separate Stop row. Selecting a checked mode never submits.
    pub output: Option<ListeningOutput>,
}

// The status menu can also start a recording. The HUD can only edit an
// existing one, including a push-to-talk take before the key comes up.
static CURRENT: Mutex<(Option<Menu>, Option<Menu>)> = Mutex::new((None, None));

pub(crate) fn current() -> Option<Menu> {
    CURRENT.lock().unwrap().0
}

pub(crate) fn radial() -> Option<Menu> {
    CURRENT.lock().unwrap().1
}

pub(in crate::recognition) fn publish(keys: Option<&Hotkeys>) {
    *CURRENT.lock().unwrap() = (
        keys.and_then(Hotkeys::output_menu),
        keys.and_then(Hotkeys::radial_menu),
    );
}

impl Hotkeys {
    pub(super) fn radial_menu(&self) -> Option<Menu> {
        if self.suspended || !self.any_recording() {
            return None;
        }
        let output = self.keyboard()?.output.flavour();
        (output != DictationFlavour::Audio).then_some(Menu::Recording {
            id: self.active.as_ref()?.id,
            output,
            allow_audio: false,
        })
    }

    pub(in crate::recognition) fn output_menu(&self) -> Option<Menu> {
        if self.suspended {
            return None;
        }
        if !self.any_recording() && self.active.is_none() {
            return Some(Menu::Start);
        }
        Some(Menu::Recording {
            id: self.active.as_ref()?.id,
            output: self.listening_output()?.flavour(),
            allow_audio: self.keyboard()?.allow_audio,
        })
    }

    pub(in crate::recognition) fn choose(
        &mut self,
        selection: Selection,
    ) -> Vec<(Shortcut, HotkeyAction)> {
        let mut actions = Vec::new();
        // A menu may outlive a take or open on an idle listener which has
        // since started recording. Never let it move a different boundary.
        let radial = self.radial_menu() == Some(selection.menu);
        if !radial && self.output_menu() != Some(selection.menu) {
            return actions;
        }
        if let Some(output) = selection.output {
            let shortcut = match output {
                ListeningOutput::Audio => Shortcut::Audio,
                ListeningOutput::Raw => Shortcut::Raw,
                ListeningOutput::Clean => Shortcut::Clean,
                ListeningOutput::Elevate => Shortcut::Elevate,
            };
            if radial && !self.dictation.is_locked() {
                if shortcut != Shortcut::Audio
                    && let Some(active) = &mut self.active
                    && let Some(take) = &mut active.keyboard
                {
                    take.output = shortcut;
                    active.raw = shortcut == Shortcut::Raw;
                }
            } else if self.listening_output() != Some(shortcut) {
                self.select_output(shortcut, &mut actions);
            }
        } else if let Menu::Recording { .. } = selection.menu
            && let Some(end) = self.finish_hands_free()
        {
            actions.push(end);
        }
        actions
    }

    /// A keyless either-Option binding already owns its provisional press.
    /// Consume a *clean*, simultaneous tap of the pair before the release
    /// could arm a double tap. A hold, a chord or an existing lock wins.
    pub(super) fn start_picker(&mut self, event: InputEvent, at: CaptureInstant) -> bool {
        let button = self.dictation.binding();
        let candidate = self.pair.take();
        let InputEvent::Flags(flags) = event else {
            return false;
        };
        if button.key_code.is_some()
            || button.modifiers != HotkeyModifiers::option()
            || self.dictation.is_locked()
            || self.recording_besides(Shortcut::Dictation)
        {
            return false;
        }
        if flags & HOTKEY_MODIFIERS_MASK == 0 {
            return (self.dictation.is_holding() && self.keyboard().is_some()
                || self.dictation.has_pending_gesture())
                && candidate.is_some_and(|(start, both)| {
                    both && at
                        .checked_duration_since(start)
                        .is_some_and(|d| d < MINIMUM_HOLD_DURATION)
                });
        }
        if button.exact_modifiers(flags) {
            let (start, paired) = match candidate {
                Some(pair) => pair,
                None if !self.dictation.suppresses_recognition() => (at, false),
                None => return false,
            };
            let both = flags & LEFT_OPTION_MASK != 0 && flags & RIGHT_OPTION_MASK != 0;
            self.pair = Some((
                start,
                paired
                    || (both
                        && at
                            .checked_duration_since(start)
                            .is_some_and(|d| d <= BOTH_SIDES_WINDOW)),
            ));
        }
        false
    }

    /// Cycling requires no assigned output shortcuts and never submits.
    pub(super) fn next_output(&self) -> Option<Shortcut> {
        use Shortcut::{Audio, Clean, Elevate, Raw};
        let take = self.keyboard()?;
        let choices = [Audio, Raw, Clean, Elevate];
        let offset = choices
            .iter()
            .position(|s| *s == take.output)
            .map_or(0, |i| i + 1);
        choices
            .into_iter()
            .cycle()
            .skip(offset)
            .take(choices.len())
            .find(|&s| s != take.output && (s != Audio || take.allow_audio))
    }

    // The primary owns every stop, regardless of the selected output.
    pub(super) fn select_output(
        &mut self,
        shortcut: Shortcut,
        actions: &mut Vec<(Shortcut, HotkeyAction)>,
    ) {
        if !self.any_recording() {
            if self.dictation.lock_preserving_keys() {
                actions.push((shortcut, HotkeyAction::Start));
            }
            return;
        }
        if !self.dictation.is_locked() {
            return;
        }
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let Some(take) = active.keyboard.as_mut() else {
            return;
        };
        if take.output == shortcut {
            if let Some(end) = self.dictation.finish_hands_free() {
                actions.push((Shortcut::Dictation, end));
            }
        } else if shortcut != Shortcut::Audio || take.allow_audio {
            take.output = shortcut;
            active.raw = shortcut == Shortcut::Raw;
        }
    }
}
