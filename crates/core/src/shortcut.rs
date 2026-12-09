//! The one global shortcut: chord model, per-OS display, and the press-length
//! state machine that tells hold-to-talk from tap-to-toggle without a setting.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Holds at least this long are hold-to-talk; shorter presses toggle.
pub const HOLD_THRESHOLD: Duration = Duration::from_millis(300);

/// One user-chosen chord: at least one modifier plus one non-modifier key.
/// Modifier-only and Fn chords are not representable in v2.0.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// ⌘ on macOS, Super on Linux.
    pub meta: bool,
    /// Key name: "Space", "A".."Z", "0".."9", "F1".."F12", "Enter", "Tab", …
    pub key: String,
}

impl Chord {
    /// `⌃⌥Space` on macOS, `Ctrl+Alt+Space` on Linux — the same chord.
    pub fn platform_default() -> Chord {
        Chord {
            ctrl: true,
            alt: true,
            shift: false,
            meta: false,
            key: "Space".into(),
        }
    }

    /// A chord is valid with at least one modifier and a non-modifier key.
    pub fn is_valid(&self) -> bool {
        (self.ctrl || self.alt || self.shift || self.meta)
            && !self.key.is_empty()
            && !matches!(
                self.key.as_str(),
                "Ctrl" | "Alt" | "Shift" | "Meta" | "Super" | "Fn" | "Escape"
            )
    }

    /// macOS rendering: `⌃⌥⇧⌘Space` (Apple's modifier order).
    pub fn display_macos(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push('⌃');
        }
        if self.alt {
            s.push('⌥');
        }
        if self.shift {
            s.push('⇧');
        }
        if self.meta {
            s.push('⌘');
        }
        s.push_str(&self.key);
        s
    }

    /// Linux rendering: `Ctrl+Alt+Shift+Super+Space`.
    pub fn display_linux(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.meta {
            parts.push("Super");
        }
        parts.push(&self.key);
        parts.join("+")
    }

    /// The rendering for the OS this binary was built for.
    pub fn display(&self) -> String {
        if cfg!(target_os = "macos") {
            self.display_macos()
        } else {
            self.display_linux()
        }
    }
}

/// Raw shortcut input as a backend reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyEvent {
    /// The chord went down (macOS, X11, Wayland portals that report release).
    Pressed(Instant),
    /// A press relayed over IPC (`cantrip ipc hotkey-down`, a compositor
    /// binding marker): possibly another key, so the hold it starts is
    /// [`HoldOwner::Ipc`] and only its own key-up
    /// ([`KeyEvent::IpcReleased`]) ends it.
    IpcPressed(Instant),
    /// The chord came up. Ends only a [`HoldOwner::Physical`] hold.
    Released(Instant),
    /// A release relayed over IPC (`cantrip ipc hotkey-up`, or the next
    /// `hotkey-down` after a lost one). Ends only a [`HoldOwner::Ipc`] hold:
    /// a delayed IPC key-up never ends a physical hold begun after it.
    IpcReleased(Instant),
    /// Activation-only session (Wayland portal without release): every
    /// activation is a tap.
    Activated(Instant),
    /// Escape while a take is active.
    Escape,
    /// Periodic physical-state sample of the chord key (macOS
    /// `CGEventSourceKeyState`, X11 `XQueryKeymap`). `held: false` while the
    /// tracker believes the key is down means the key-up was lost (secure
    /// input, sleep, focus quirks): it is applied as a release at `at`. A
    /// heartbeat never starts a take, and one sampled during an earlier hold
    /// (`generation` is no longer [`PressTracker::hold`]'s) is ignored. It
    /// only ever ends a [`HoldOwner::Physical`] hold (the platform heartbeat
    /// never samples a [`HoldOwner::Ipc`] hold either).
    Heartbeat {
        held: bool,
        at: Instant,
        generation: u64,
    },
}

/// What the dictation controller should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutAction {
    Start,
    Stop,
    Cancel,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    /// Down, take started at `since`; undecided between hold and tap.
    Down {
        since: Instant,
    },
    /// Tap-started take is running, key is up.
    Toggled,
    /// Second press of a toggled take is down; the take stops on release.
    StoppingDown,
}

/// Who started the current hold: whose key-up may end it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldOwner {
    /// The registered chord ([`KeyEvent::Pressed`]), which the platform
    /// heartbeat can sample; only [`KeyEvent::Released`] or a heartbeat
    /// release ends it.
    Physical,
    /// An IPC relay ([`KeyEvent::IpcPressed`]): the physical chord key and
    /// any backend latch say nothing about it; only
    /// [`KeyEvent::IpcReleased`] ends it.
    Ipc,
}

/// The tracker's hold as a heartbeat samples it, read under one lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hold {
    /// Bumped at every hold boundary.
    pub generation: u64,
    /// The chord is believed down ([`PressTracker::key_down`]).
    pub held: bool,
    /// Who pressed it; meaningful while `held`.
    pub owner: HoldOwner,
}

/// Hold-vs-tap state machine. Press starts a take immediately (HUD within
/// 100 ms); release ≥ 300 ms later stops it (hold-to-talk); an earlier release
/// leaves it running until the next press (tap-to-toggle).
#[derive(Debug)]
pub struct PressTracker {
    state: State,
    /// Bumped at every hold boundary (key believed down ↔ up), so a sampler
    /// can tell a new hold from the one it last saw.
    generation: u64,
    /// Source of the press that began the current hold.
    owner: HoldOwner,
}

impl Default for PressTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl PressTracker {
    pub fn new() -> Self {
        PressTracker {
            state: State::Idle,
            generation: 0,
            owner: HoldOwner::Physical,
        }
    }

    /// True while a take started by the shortcut is active.
    pub fn active(&self) -> bool {
        self.state != State::Idle
    }

    /// True while the tracker believes the chord is physically down, which is
    /// exactly when a lost key-up would leave it stuck: the window in which
    /// a platform heartbeat ([`KeyEvent::Heartbeat`]) needs to sample.
    pub fn key_down(&self) -> bool {
        matches!(self.state, State::Down { .. } | State::StoppingDown)
    }

    /// Generation, key-down and owner read together: the hold a heartbeat
    /// samples.
    pub fn hold(&self) -> Hold {
        Hold {
            generation: self.generation,
            held: self.key_down(),
            owner: self.owner,
        }
    }

    fn set_state(&mut self, state: State) {
        let was = self.key_down();
        self.state = state;
        if self.key_down() != was {
            self.generation += 1;
        }
    }

    /// The take was started or stopped elsewhere (popover button, failure):
    /// keep the machine in step.
    pub fn sync_active(&mut self, active: bool) {
        self.set_state(match (active, self.state) {
            (false, _) => State::Idle,
            (true, State::Idle) => State::Toggled,
            (true, s) => s,
        });
    }

    pub fn on_event(&mut self, ev: KeyEvent) -> ShortcutAction {
        use ShortcutAction as A;
        // Normalize to the physical shape and remember whose event it is: a
        // press takes ownership of the hold it begins; a release (or a
        // heartbeat release) ends only a hold its own source began.
        let (ev, owner) = match ev {
            KeyEvent::IpcPressed(t) => (KeyEvent::Pressed(t), HoldOwner::Ipc),
            KeyEvent::IpcReleased(t) => (KeyEvent::Released(t), HoldOwner::Ipc),
            KeyEvent::Pressed(_) | KeyEvent::Released(_) | KeyEvent::Heartbeat { .. } => {
                (ev, HoldOwner::Physical)
            }
            KeyEvent::Activated(_) | KeyEvent::Escape => (ev, self.owner),
        };
        match (self.state, ev) {
            (_, KeyEvent::Escape) => {
                if self.state == State::Idle {
                    A::None
                } else {
                    self.set_state(State::Idle);
                    A::Cancel
                }
            }
            (State::Idle, KeyEvent::Pressed(t)) => {
                self.owner = owner;
                self.set_state(State::Down { since: t });
                A::Start
            }
            (State::Down { since }, KeyEvent::Released(t)) if owner == self.owner => {
                if t.saturating_duration_since(since) >= HOLD_THRESHOLD {
                    self.set_state(State::Idle);
                    A::Stop
                } else {
                    self.set_state(State::Toggled);
                    A::None
                }
            }
            (State::Toggled, KeyEvent::Pressed(_)) => {
                self.owner = owner;
                self.set_state(State::StoppingDown);
                A::Stop
            }
            (State::StoppingDown, KeyEvent::Released(_)) if owner == self.owner => {
                self.set_state(State::Idle);
                A::None
            }
            (State::Idle, KeyEvent::Activated(_)) => {
                self.set_state(State::Toggled);
                A::Start
            }
            (State::Toggled | State::Down { .. }, KeyEvent::Activated(_)) => {
                self.set_state(State::Idle);
                A::Stop
            }
            (
                State::Down { .. } | State::StoppingDown,
                KeyEvent::Heartbeat {
                    held: false,
                    at,
                    generation,
                },
            ) if generation == self.generation && self.owner == HoldOwner::Physical => {
                self.on_event(KeyEvent::Released(at))
            }
            // Auto-repeat presses while down, stray releases, the other
            // source's key-up during a hold it did not begin: ignore.
            _ => A::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> Instant {
        Instant::now()
    }

    #[test]
    fn default_chord_reads_per_os() {
        let c = Chord::platform_default();
        assert_eq!(c.display_macos(), "⌃⌥Space");
        assert_eq!(c.display_linux(), "Ctrl+Alt+Space");
        assert!(c.is_valid());
    }

    #[test]
    fn modifier_only_and_bare_keys_are_invalid() {
        let mut c = Chord::platform_default();
        c.key = "Alt".into();
        assert!(!c.is_valid());
        let bare = Chord {
            ctrl: false,
            alt: false,
            shift: false,
            meta: false,
            key: "A".into(),
        };
        assert!(!bare.is_valid());
    }

    #[test]
    fn hold_of_300ms_or_more_is_hold_to_talk() {
        let t = t0();
        let mut m = PressTracker::new();
        assert_eq!(m.on_event(KeyEvent::Pressed(t)), ShortcutAction::Start);
        assert_eq!(
            m.on_event(KeyEvent::Released(t + Duration::from_millis(300))),
            ShortcutAction::Stop
        );
        assert!(!m.active());
    }

    #[test]
    fn short_press_toggles_and_next_press_stops() {
        let t = t0();
        let mut m = PressTracker::new();
        assert_eq!(m.on_event(KeyEvent::Pressed(t)), ShortcutAction::Start);
        assert_eq!(
            m.on_event(KeyEvent::Released(t + Duration::from_millis(299))),
            ShortcutAction::None
        );
        assert!(m.active());
        let t2 = t + Duration::from_secs(5);
        assert_eq!(m.on_event(KeyEvent::Pressed(t2)), ShortcutAction::Stop);
        // Releasing the stopping press does not start a new take.
        assert_eq!(
            m.on_event(KeyEvent::Released(t2 + Duration::from_millis(900))),
            ShortcutAction::None
        );
        assert!(!m.active());
    }

    #[test]
    fn autorepeat_presses_while_held_are_ignored() {
        let t = t0();
        let mut m = PressTracker::new();
        m.on_event(KeyEvent::Pressed(t));
        assert_eq!(
            m.on_event(KeyEvent::Pressed(t + Duration::from_millis(50))),
            ShortcutAction::None
        );
        assert_eq!(
            m.on_event(KeyEvent::Released(t + Duration::from_millis(800))),
            ShortcutAction::Stop
        );
    }

    #[test]
    fn escape_cancels_in_every_active_state_and_is_inert_when_idle() {
        let t = t0();
        let mut m = PressTracker::new();
        assert_eq!(m.on_event(KeyEvent::Escape), ShortcutAction::None);
        m.on_event(KeyEvent::Pressed(t));
        assert_eq!(m.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
        assert!(!m.active());
        // A release after Escape must not stop or start anything.
        assert_eq!(
            m.on_event(KeyEvent::Released(t + Duration::from_secs(1))),
            ShortcutAction::None
        );
        m.on_event(KeyEvent::Pressed(t));
        m.on_event(KeyEvent::Released(t + Duration::from_millis(10)));
        assert_eq!(m.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
    }

    #[test]
    fn activation_only_sessions_treat_every_press_as_a_tap() {
        let t = t0();
        let mut m = PressTracker::new();
        assert_eq!(m.on_event(KeyEvent::Activated(t)), ShortcutAction::Start);
        assert_eq!(
            m.on_event(KeyEvent::Activated(t + Duration::from_secs(3))),
            ShortcutAction::Stop
        );
        assert!(!m.active());
    }

    #[test]
    fn a_hold_is_owned_by_the_press_that_began_it() {
        let t = t0();
        let mut m = PressTracker::new();
        assert_eq!(m.on_event(KeyEvent::IpcPressed(t)), ShortcutAction::Start);
        assert_eq!(m.hold().owner, HoldOwner::Ipc);
        // A physical press during an IPC hold is a repeat, not a new owner.
        m.on_event(KeyEvent::Pressed(t + Duration::from_millis(50)));
        assert_eq!(m.hold().owner, HoldOwner::Ipc);
        // Nor does the physical key-up end it.
        assert_eq!(
            m.on_event(KeyEvent::Released(t + Duration::from_millis(80))),
            ShortcutAction::None
        );
        assert!(m.key_down() && m.hold().owner == HoldOwner::Ipc);
        assert_eq!(
            m.on_event(KeyEvent::IpcReleased(t + Duration::from_millis(100))),
            ShortcutAction::None
        );
        assert!(m.active() && !m.key_down(), "a tap: toggled on");
        assert_eq!(
            m.on_event(KeyEvent::Pressed(t + Duration::from_secs(2))),
            ShortcutAction::Stop
        );
        let h = m.hold();
        assert!(h.held && h.owner == HoldOwner::Physical);
    }

    /// The cold verifier's trace: a physical hold is cancelled by Escape with
    /// the chord still down; an IPC hold begins at 65 ms; the delayed physical
    /// key-up at 500 ms must not end it; the IPC key-up at 700 ms stops it.
    #[test]
    fn a_delayed_physical_release_never_ends_an_ipc_hold() {
        let t = t0();
        let ms = |n| t + Duration::from_millis(n);
        let mut m = PressTracker::new();
        assert_eq!(m.on_event(KeyEvent::Pressed(ms(10))), ShortcutAction::Start);
        assert_eq!(m.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
        assert_eq!(
            m.on_event(KeyEvent::IpcPressed(ms(65))),
            ShortcutAction::Start
        );
        let gen = m.hold().generation;
        assert_eq!(
            m.on_event(KeyEvent::Released(ms(500))),
            ShortcutAction::None,
            "the delayed physical key-up is a stray"
        );
        let h = m.hold();
        assert!(m.active() && h.held && h.owner == HoldOwner::Ipc);
        assert_eq!(h.generation, gen, "the IPC hold is untouched");
        // Nor can a heartbeat release end it, even one of this generation.
        let hb = KeyEvent::Heartbeat {
            held: false,
            at: ms(550),
            generation: gen,
        };
        assert_eq!(m.on_event(hb), ShortcutAction::None);
        assert!(m.key_down());
        assert_eq!(
            m.on_event(KeyEvent::IpcReleased(ms(700))),
            ShortcutAction::Stop,
            "the IPC key-up stops recording"
        );
        assert!(!m.active());

        // StoppingDown: a toggled take stopped by an IPC press ends only on
        // the IPC key-up.
        let mut m = PressTracker::new();
        m.on_event(KeyEvent::Pressed(ms(10)));
        m.on_event(KeyEvent::Released(ms(50)));
        assert!(m.active() && !m.key_down(), "toggled");
        assert_eq!(
            m.on_event(KeyEvent::IpcPressed(ms(1000))),
            ShortcutAction::Stop
        );
        assert_eq!(m.hold().owner, HoldOwner::Ipc);
        assert_eq!(
            m.on_event(KeyEvent::Released(ms(1100))),
            ShortcutAction::None
        );
        assert!(m.key_down(), "still stopping-down");
        assert_eq!(
            m.on_event(KeyEvent::IpcReleased(ms(1200))),
            ShortcutAction::None
        );
        assert!(!m.active() && !m.key_down(), "idle");
        assert_eq!(
            m.on_event(KeyEvent::Pressed(ms(2000))),
            ShortcutAction::Start
        );
    }

    /// The mirror: an IPC hold is cancelled; a physical hold begins at 65 ms;
    /// the delayed IPC key-up at 500 ms must not end it; the physical key-up
    /// at 700 ms stops it.
    #[test]
    fn a_delayed_ipc_release_never_ends_a_physical_hold() {
        let t = t0();
        let ms = |n| t + Duration::from_millis(n);
        let mut m = PressTracker::new();
        assert_eq!(
            m.on_event(KeyEvent::IpcPressed(ms(10))),
            ShortcutAction::Start
        );
        assert_eq!(m.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
        assert_eq!(m.on_event(KeyEvent::Pressed(ms(65))), ShortcutAction::Start);
        assert_eq!(
            m.on_event(KeyEvent::IpcReleased(ms(500))),
            ShortcutAction::None,
            "the delayed IPC key-up is a stray"
        );
        let h = m.hold();
        assert!(m.active() && h.held && h.owner == HoldOwner::Physical);
        assert_eq!(
            m.on_event(KeyEvent::Released(ms(700))),
            ShortcutAction::Stop,
            "the physical key-up stops recording"
        );
        assert!(!m.active());
    }

    #[test]
    fn popover_started_take_is_stopped_by_the_next_press() {
        let t = t0();
        let mut m = PressTracker::new();
        m.sync_active(true);
        assert_eq!(m.on_event(KeyEvent::Pressed(t)), ShortcutAction::Stop);
    }
}
