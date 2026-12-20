//! Labs › Compositor shortcuts: on a Wayland compositor that offers the
//! wayland-protocols `xx-hotkey-v1` protocol (Hyprland 0.57 and newer), Hex
//! asks the compositor for exactly the keys Settings records, and the
//! compositor answers each with `bound` or `denied` and then reports its
//! presses and releases. Without the lab, or on a compositor without the
//! protocol, the listener uses the shortcuts portal as before.
//!
//! The protocol keeps nothing: every binding lives as long as its object and
//! this connection, so stopping the listener releases every key.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use color_eyre::eyre::{Result, WrapErr, eyre};
use wayland_client::backend::WaylandError;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};

use self::protocol::xx_hotkey_manager_v1::{self, Modifiers, XxHotkeyManagerV1};
use self::protocol::xx_hotkey_v1::{self, DenyReason, XxHotkeyV1};
use super::{Backend, Dispatcher, HotkeyOptions, Input, LinuxHotkey, PORTAL_WAIT, Shortcut};
use crate::desktop::host::{DesktopGrantedShortcut, DesktopShortcuts};

mod protocol {
    //! `xx-hotkey-v1.xml`, vendored from wayland-protocols' experimental
    //! directory (MIT, see the file's copyright header).

    #![allow(
        dead_code,
        non_camel_case_types,
        non_upper_case_globals,
        non_snake_case,
        unused_imports,
        unused_variables
    )]

    // The generated interfaces reach this through `super::wayland_client`.
    #[allow(clippy::single_component_path_imports)]
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("src/linux/protocols/xx-hotkey-v1.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("src/linux/protocols/xx-hotkey-v1.xml");
}

/// The global a compositor advertises when it offers the protocol.
const MANAGER: &str = "xx_hotkey_manager_v1";
/// How long startup waits for the compositor to answer every shortcut; a
/// later answer still updates Settings.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);

/// Whether this Wayland compositor offers `xx-hotkey-v1`.
pub(super) fn offered() -> bool {
    crate::linux::paste::wayland_offers(MANAGER)
}

/// Whether this session is Wayland and the compositor offers `xx-hotkey-v1`.
pub(crate) fn active() -> bool {
    crate::linux::session::LinuxSession::detect().is_wayland() && offered()
}

/// Left and right keysyms for a lone modifier shortcut (tap triggers in
/// `xx-hotkey-v1`).
pub(crate) fn lone_modifier_keysyms(key: &LinuxHotkey) -> Option<&'static [u32]> {
    if !key.key.trim().is_empty() {
        return None;
    }
    match (key.alt, key.super_key, key.control, key.shift) {
        (true, false, false, false) => Some(&[0xffe9, 0xffea]),
        (false, true, false, false) => Some(&[0xffeb, 0xffec]),
        (false, false, true, false) => Some(&[0xffe3, 0xffe4]),
        (false, false, false, true) => Some(&[0xffe1, 0xffe2]),
        _ => None,
    }
}

/// Validates a Wayland shortcut, permitting a lone modifier when
/// `xx-hotkey-v1` is active (except for Cancel, which is not a tap).
pub(crate) fn validate_for_wayland(is_cancel: bool, key: &LinuxHotkey) -> Result<()> {
    if !is_cancel && active() && lone_modifier_keysyms(key).is_some() {
        return Ok(());
    }
    key.validate()?;
    if !is_cancel {
        key.portal_trigger()?;
    }
    Ok(())
}

/// What the compositor has answered across all objects for one shortcut.
/// A lone modifier creates one `xx_hotkey_v1` per side (left and right).
#[derive(Clone, Debug, Default, PartialEq)]
struct Slot {
    expected: usize,
    bound: usize,
    refused: usize,
    reason: Option<String>,
}

/// What the compositor has told this connection.
#[derive(Default)]
struct Hotkeys {
    slots: [Slot; Shortcut::ALL.len()],
    held: [bool; Shortcut::ALL.len()],
    inputs: Vec<Input>,
}

impl Hotkeys {
    fn answered(&self, requested: &[Option<(Shortcut, &LinuxHotkey)>]) -> bool {
        requested.iter().flatten().all(|(shortcut, _)| {
            let slot = &self.slots[shortcut.index()];
            slot.bound + slot.refused >= slot.expected
        })
    }

    /// What Settings shows for each requested shortcut, in request order.
    fn granted(
        &self,
        requested: &[Option<(Shortcut, &LinuxHotkey)>],
    ) -> Vec<DesktopGrantedShortcut> {
        requested
            .iter()
            .flatten()
            .map(|(shortcut, key)| {
                let slot = &self.slots[shortcut.index()];
                let trigger = (slot.bound > 0).then(|| key.label());
                let refused = slot.bound == 0 && slot.refused > 0;
                DesktopGrantedShortcut {
                    name: shortcut.portal_id().1.into(),
                    trigger,
                    unconfirmed: slot.bound == 0 && !refused,
                    reason: refused.then(|| slot.reason.clone()).flatten(),
                }
            })
            .collect()
    }
}

/// The keysym and modifiers `key` asks the compositor for: the keys the
/// shortcuts portal accepts, so Escape and mouse buttons stay unbound.
fn trigger(key: &LinuxHotkey) -> Result<(u32, Modifiers)> {
    key.portal_trigger()?;
    let mut modifiers = Modifiers::empty();
    for (held, modifier) in [
        (key.shift, Modifiers::Shift),
        (key.control, Modifiers::Ctrl),
        (key.alt, Modifiers::Alt),
        (key.super_key, Modifiers::Super),
    ] {
        if held {
            modifiers |= modifier;
        }
    }
    Ok((key.keysym()?.value, modifiers))
}

/// All `(keysym, modifiers)` triggers a shortcut asks `xx-hotkey-v1` for.
/// A lone modifier maps to both its left and right keysyms with empty
/// modifiers so tapping either side triggers without consuming modifier chords.
fn triggers(key: &LinuxHotkey) -> Result<Vec<(u32, Modifiers)>> {
    if let Some(keysyms) = lone_modifier_keysyms(key) {
        return Ok(keysyms
            .iter()
            .map(|&keysym| (keysym, Modifiers::empty()))
            .collect());
    }
    Ok(vec![trigger(key)?])
}

fn has_modifiers(key: &LinuxHotkey) -> bool {
    key.control || key.alt || key.shift || key.super_key
}

impl Backend {
    /// Binds every shortcut through `xx-hotkey-v1` and runs the listener on
    /// the compositor's presses and releases until it stops.
    pub(super) fn run_compositor_hotkeys(
        self,
        mut dispatcher: Dispatcher,
        binding: LinuxHotkey,
        options: HotkeyOptions,
    ) -> Result<()> {
        let connection =
            Connection::connect_to_env().wrap_err("there is no Wayland display to reach")?;
        let (globals, mut queue) = registry_queue_init::<Hotkeys>(&connection)
            .wrap_err("the Wayland registry could not be read")?;
        let handle = queue.handle();
        let manager: XxHotkeyManagerV1 = globals
            .bind(&handle, 1..=1, ())
            .wrap_err("this compositor offers no xx_hotkey_manager_v1")?;
        manager.set_app_id(crate::linux::portal::APP_ID.into());
        let requested = Shortcut::requested(&binding, &options);
        let mut state = Hotkeys::default();
        let mut hotkeys = Vec::new();
        for (shortcut, key) in requested.iter().flatten() {
            match triggers(key) {
                Ok(list) => {
                    state.slots[shortcut.index()].expected = list.len();
                    for (keysym, modifiers) in list {
                        let hotkey = manager.create_hotkey(&handle, *shortcut);
                        hotkey.set_description(shortcut.portal_id().1.into());
                        hotkey.set_key_trigger(keysym, modifiers);
                        hotkey.commit();
                        hotkeys.push(hotkey);
                    }
                }
                Err(error) => {
                    tracing::warn!(
                        name = shortcut.portal_id().1,
                        error = format!("{error:#}"),
                        "the compositor can't bind this Cantrip shortcut"
                    );
                    let slot = &mut state.slots[shortcut.index()];
                    slot.expected = 1;
                    slot.refused = 1;
                    slot.reason = Some(error.to_string());
                }
            }
        }
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        while !state.answered(&requested) && !self.stopping() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            wait(&connection, &mut queue, &mut state, left.min(PORTAL_WAIT))?;
        }
        let mut shown = state.granted(&requested);
        // The status outlives a re-registration: a portal that ran before
        // may have offered the desktop's shortcut dialog, which nothing
        // serves here.
        self.status.configurable.store(false, Ordering::Release);
        self.status.configure.store(false, Ordering::Release);
        self.mark_ready(DesktopShortcuts::Portal(shown.clone()));
        let with_modifiers = Shortcut::ALL.map(|shortcut| {
            requested
                .iter()
                .flatten()
                .any(|(requested, key)| *requested == shortcut && has_modifiers(key))
        });
        while !self.stopping() {
            if let Err(error) = wait(&connection, &mut queue, &mut state, PORTAL_WAIT) {
                dispatcher.keys.released_all();
                dispatcher.input(Input::Lost);
                let _ = dispatcher.flush();
                return Err(error);
            }
            for input in std::mem::take(&mut state.inputs) {
                match input {
                    Input::Pressed(shortcut) if with_modifiers[shortcut.index()] => {
                        dispatcher.keys.pressed(shortcut);
                    }
                    Input::Released(shortcut) if with_modifiers[shortcut.index()] => {
                        dispatcher.keys.released(shortcut);
                    }
                    _ => {}
                }
                dispatcher.input(input);
            }
            let granted = state.granted(&requested);
            if granted != shown {
                self.status
                    .set_shortcuts(DesktopShortcuts::Portal(granted.clone()));
                shown = granted;
            }
            dispatcher.expire();
            dispatcher.commands();
            if !dispatcher.flush()? {
                break;
            }
        }
        for hotkey in hotkeys {
            hotkey.destroy();
        }
        manager.destroy();
        let _ = connection.flush();
        Ok(())
    }
}

/// Applies the compositor's events, waiting up to `timeout` for some.
fn wait(
    connection: &Connection,
    queue: &mut EventQueue<Hotkeys>,
    state: &mut Hotkeys,
    timeout: Duration,
) -> Result<()> {
    let lost = |error: WaylandError| eyre!("the compositor closed Cantrip's shortcuts: {error}");
    queue
        .dispatch_pending(state)
        .map_err(|error| eyre!("{error}"))?;
    match connection.flush() {
        Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
        result => result.map_err(lost)?,
    }
    if let Some(guard) = queue.prepare_read()
        && crate::linux::remote_desktop::wayland_readable(
            guard.connection_fd(),
            Instant::now() + timeout,
        )
    {
        match guard.read() {
            Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            result => {
                result.map_err(lost)?;
            }
        }
    }
    queue
        .dispatch_pending(state)
        .map_err(|error| eyre!("{error}"))?;
    Ok(())
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Hotkeys {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XxHotkeyManagerV1, ()> for Hotkeys {
    fn event(
        _: &mut Self,
        _: &XxHotkeyManagerV1,
        _: xx_hotkey_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XxHotkeyV1, Shortcut> for Hotkeys {
    fn event(
        state: &mut Self,
        hotkey: &XxHotkeyV1,
        event: xx_hotkey_v1::Event,
        shortcut: &Shortcut,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // A revoked binding's object is spent: the protocol asks the client
        // to destroy it and never commit the same trigger again on its own.
        // Shutdown's later destroy of the same object sends nothing.
        let revoked = matches!(event, xx_hotkey_v1::Event::Revoked { .. });
        state.apply(*shortcut, event);
        if revoked {
            hotkey.destroy();
        }
    }
}

impl Hotkeys {
    fn apply(&mut self, shortcut: Shortcut, event: xx_hotkey_v1::Event) {
        let index = shortcut.index();
        let name = shortcut.portal_id().1;
        match event {
            xx_hotkey_v1::Event::Bound => self.slots[index].bound += 1,
            xx_hotkey_v1::Event::Denied { reason, message } => {
                let reason = match reason {
                    WEnum::Value(DenyReason::AlreadyBound) => "another shortcut holds this key",
                    _ => "the compositor does not allow this key",
                };
                tracing::warn!(
                    name,
                    reason,
                    message,
                    "the compositor refused a Cantrip shortcut"
                );
                let detail = (!message.trim().is_empty())
                    .then(|| message.trim().to_owned())
                    .or_else(|| Some(reason.to_owned()));
                let slot = &mut self.slots[index];
                slot.refused += 1;
                slot.reason = detail;
            }
            xx_hotkey_v1::Event::Revoked { message } => {
                tracing::warn!(name, message, "the compositor withdrew a Cantrip shortcut");
                let detail = (!message.trim().is_empty()).then(|| message.trim().to_owned());
                let release = {
                    let slot = &mut self.slots[index];
                    slot.bound = slot.bound.saturating_sub(1);
                    slot.refused += 1;
                    slot.reason = detail;
                    slot.bound == 0
                };
                if release {
                    self.release(shortcut);
                }
            }
            xx_hotkey_v1::Event::Triggered { .. } => {
                self.held[index] = true;
                self.inputs.push(Input::Pressed(shortcut));
            }
            xx_hotkey_v1::Event::Released { .. } => self.release(shortcut),
        }
    }

    fn release(&mut self, shortcut: Shortcut) {
        if std::mem::take(&mut self.held[shortcut.index()]) {
            self.inputs.push(Input::Released(shortcut));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(control: bool, shift: bool, key: &str) -> LinuxHotkey {
        LinuxHotkey {
            control,
            alt: false,
            shift,
            super_key: false,
            key: key.into(),
        }
    }

    /// The compositor gets the unshifted keysym and the exact modifiers
    /// Settings recorded, and the keys the portal refuses stay unbound.
    #[test]
    fn triggers_name_the_recorded_key_exactly() {
        let (keysym, modifiers) = trigger(&LinuxHotkey::default()).unwrap();
        assert_eq!((keysym, modifiers), (0x20, Modifiers::Alt));
        let (keysym, modifiers) = trigger(&key(true, true, "Q")).unwrap();
        assert_eq!(
            (keysym, modifiers),
            (u32::from('q'), Modifiers::Ctrl | Modifiers::Shift)
        );
        let (keysym, modifiers) = trigger(&key(false, false, "f9")).unwrap();
        assert_eq!((keysym, modifiers), (0xffc6, Modifiers::empty()));
        assert!(trigger(&key(false, false, "escape")).is_err());
    }

    /// A lone modifier expands to both left and right keysyms with empty
    /// modifiers so `xx-hotkey-v1` binds them as non-consuming taps.
    #[test]
    fn lone_modifiers_expand_to_left_and_right_tap_triggers() {
        let cases = [
            (
                LinuxHotkey {
                    alt: true,
                    key: String::new(),
                    ..key(false, false, "")
                },
                vec![(0xffe9, Modifiers::empty()), (0xffea, Modifiers::empty())],
            ),
            (
                LinuxHotkey {
                    super_key: true,
                    key: String::new(),
                    ..key(false, false, "")
                },
                vec![(0xffeb, Modifiers::empty()), (0xffec, Modifiers::empty())],
            ),
            (
                key(true, false, ""),
                vec![(0xffe3, Modifiers::empty()), (0xffe4, Modifiers::empty())],
            ),
            (
                key(false, true, ""),
                vec![(0xffe1, Modifiers::empty()), (0xffe2, Modifiers::empty())],
            ),
        ];
        for (hotkey, expected) in cases {
            assert_eq!(triggers(&hotkey).unwrap(), expected);
        }
        // Multiple modifiers without a key are not a lone-modifier tap.
        let both = LinuxHotkey {
            control: true,
            alt: true,
            key: String::new(),
            ..key(false, false, "")
        };
        assert_eq!(lone_modifier_keysyms(&both), None);
        assert!(triggers(&both).is_err());
    }

    /// A lone modifier with two objects stays granted while at least one side
    /// is bound, and becomes refused only once no side remains bound.
    #[test]
    fn multi_object_slot_tracks_partial_bind_and_revoke() {
        let alt = LinuxHotkey {
            alt: true,
            key: String::new(),
            ..key(false, false, "")
        };
        let requested = [Some((Shortcut::Dictation, &alt))];
        let mut state = Hotkeys::default();
        state.slots[Shortcut::Dictation.index()].expected = 2;
        assert!(!state.answered(&requested));
        assert!(state.granted(&requested)[0].unconfirmed);

        state.apply(Shortcut::Dictation, xx_hotkey_v1::Event::Bound);
        assert!(!state.answered(&requested));
        let shown = state.granted(&requested);
        assert_eq!(shown[0].trigger.as_deref(), Some(alt.label().as_str()));
        assert!(!shown[0].unconfirmed);

        state.apply(
            Shortcut::Dictation,
            xx_hotkey_v1::Event::Denied {
                reason: WEnum::Value(DenyReason::AlreadyBound),
                message: "right alt held".into(),
            },
        );
        assert!(state.answered(&requested));
        assert_eq!(
            state.granted(&requested)[0].trigger.as_deref(),
            Some(alt.label().as_str())
        );
        assert_eq!(state.granted(&requested)[0].reason, None);

        state.apply(
            Shortcut::Dictation,
            xx_hotkey_v1::Event::Triggered { serial: 1, time: 1 },
        );
        state.apply(
            Shortcut::Dictation,
            xx_hotkey_v1::Event::Revoked {
                message: "left alt withdrawn".into(),
            },
        );
        assert_eq!(
            state.inputs,
            [
                Input::Pressed(Shortcut::Dictation),
                Input::Released(Shortcut::Dictation)
            ]
        );
        let shown = state.granted(&requested);
        assert_eq!(shown[0].trigger, None);
        assert!(!shown[0].unconfirmed);
        assert_eq!(shown[0].reason.as_deref(), Some("left alt withdrawn"));
    }

    /// Settings shows what the compositor answered: the key when bound, a
    /// refusal when denied or revoked, and an unconfirmed key before any
    /// answer. A press revoked while held is released.
    #[test]
    fn answers_become_what_settings_shows() {
        let dictation = LinuxHotkey::default();
        let paste = key(true, false, "v");
        let requested = [
            Some((Shortcut::Dictation, &dictation)),
            Some((Shortcut::PasteLast, &paste)),
        ];
        let mut state = Hotkeys::default();
        state.slots[Shortcut::Dictation.index()].expected = 1;
        state.slots[Shortcut::PasteLast.index()].expected = 1;
        assert!(!state.answered(&requested));
        assert!(
            state
                .granted(&requested)
                .iter()
                .all(|shown| shown.unconfirmed)
        );

        state.apply(Shortcut::Dictation, xx_hotkey_v1::Event::Bound);
        state.apply(
            Shortcut::PasteLast,
            xx_hotkey_v1::Event::Denied {
                reason: WEnum::Value(DenyReason::AlreadyBound),
                message: String::new(),
            },
        );
        assert!(state.answered(&requested));
        let shown = state.granted(&requested);
        assert_eq!(
            shown[0].trigger.as_deref(),
            Some(dictation.label().as_str())
        );
        assert!(!shown[0].unconfirmed);
        assert_eq!(shown[1].trigger, None);
        assert!(!shown[1].unconfirmed);
        assert_eq!(
            shown[1].reason.as_deref(),
            Some("another shortcut holds this key")
        );

        state.apply(
            Shortcut::PasteLast,
            xx_hotkey_v1::Event::Denied {
                reason: WEnum::Value(DenyReason::AlreadyBound),
                message: "the trigger is reserved by a compositor keybind (Toggle raw dictation)"
                    .into(),
            },
        );
        assert_eq!(
            state.granted(&requested)[1].reason.as_deref(),
            Some("the trigger is reserved by a compositor keybind (Toggle raw dictation)")
        );

        state.apply(
            Shortcut::PasteLast,
            xx_hotkey_v1::Event::Denied {
                reason: WEnum::Value(DenyReason::NotPermitted),
                message: String::new(),
            },
        );
        assert_eq!(
            state.granted(&requested)[1].reason.as_deref(),
            Some("the compositor does not allow this key")
        );

        state.apply(
            Shortcut::Dictation,
            xx_hotkey_v1::Event::Triggered { serial: 1, time: 1 },
        );
        state.apply(
            Shortcut::Dictation,
            xx_hotkey_v1::Event::Revoked {
                message: String::new(),
            },
        );
        assert_eq!(
            state.inputs,
            [
                Input::Pressed(Shortcut::Dictation),
                Input::Released(Shortcut::Dictation)
            ]
        );
        assert_eq!(state.granted(&requested)[0].trigger, None);
        assert_eq!(state.granted(&requested)[0].reason, None);
    }
}
