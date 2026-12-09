//! The global shortcut via Carbon `RegisterEventHotKey` (the `global-hotkey`
//! crate), which reports press *and* release on macOS — hold-to-talk and
//! tap-to-toggle both work — and needs no Accessibility or Input Monitoring
//! grant. Escape is registered as a second hot key only while a take is
//! active, so it is never captured otherwise.
//!
//! The manager must be created on the main thread (Carbon events arrive on
//! the main run loop, which winit drives). Not run on a Mac yet; type-checked
//! only (see `platform::macos` docs).

use crate::platform::heartbeat::KeyProbe;
use crate::platform::macos_logic as logic;
use crate::platform::{HotkeyMode, Hotkeys};
use cantrip_core::shortcut::{Chord, KeyEvent};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use objc2::MainThreadMarker;
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGPreflightListenEventAccess};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Hot key ids the event handler routes on.
#[derive(Default)]
struct Ids {
    chord: AtomicU32,
    escape: AtomicU32,
}

/// No chord key registered (virtual key codes are 0..=0x7f).
const NO_KEY: u32 = u32::MAX;

/// Physical state of the registered chord key through
/// `CGEventSourceKeyState(kCGEventSourceStateHIDSystemState, …)`, which reads
/// the hardware key state and works from any thread. Only the chord's key is
/// sampled, not its modifier flags: Carbon reports the release when that key
/// comes up, so letting go of ⌃ or ⌥ first must not end a hold early.
/// Without the Input Monitoring grant the key always reads up, so the probe
/// reports "cannot tell" instead of ending a real hold.
struct MacProbe {
    key: Arc<AtomicU32>,
    /// Carbon delivered the chord's press and not yet its release.
    down: Arc<AtomicBool>,
}

impl KeyProbe for MacProbe {
    fn chord_held(&self) -> Option<bool> {
        let key = u16::try_from(self.key.load(Ordering::SeqCst)).ok()?;
        if !CGPreflightListenEventAccess() {
            return None;
        }
        Some(CGEventSource::key_state(
            CGEventSourceStateID::HIDSystemState,
            key,
        ))
    }
    fn latched(&self) -> bool {
        self.down.load(Ordering::SeqCst)
    }
    fn reconcile_release(&self) {
        // Re-check first, so a press landing since the last sample keeps
        // its latch (and its release is still delivered).
        if self.chord_held() == Some(false) {
            self.down.store(false, Ordering::SeqCst);
        }
    }
}

pub struct MacHotkeys {
    manager: GlobalHotKeyManager,
    chord: Option<HotKey>,
    escape: HotKey,
    escape_on: bool,
    ids: Arc<Ids>,
    sink: Arc<Mutex<Option<Sender<KeyEvent>>>>,
    /// Virtual key code of the chord's key, for the heartbeat probe.
    key: Arc<AtomicU32>,
    /// The chord's press was delivered and its release not yet.
    down: Arc<AtomicBool>,
}

// The manager is only touched from the thread that created it (main); the
// trait requires Send so the Platform bundle can be assembled and moved into
// the UI owner on that same thread.
unsafe impl Send for MacHotkeys {}

impl MacHotkeys {
    pub fn new(_mtm: MainThreadMarker) -> anyhow::Result<Self> {
        let manager = GlobalHotKeyManager::new()
            .map_err(|e| anyhow::anyhow!("global shortcut unavailable: {e}"))?;
        let ids = Arc::new(Ids::default());
        let sink: Arc<Mutex<Option<Sender<KeyEvent>>>> = Arc::new(Mutex::new(None));
        let escape = HotKey::new(None, Code::Escape);
        ids.escape.store(escape.id(), Ordering::SeqCst);
        let down = Arc::new(AtomicBool::new(false));
        let (h_ids, h_sink, h_down) = (ids.clone(), sink.clone(), down.clone());
        GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
            let now = Instant::now();
            let event = if ev.id() == h_ids.escape.load(Ordering::SeqCst) {
                (ev.state() == HotKeyState::Pressed).then_some(KeyEvent::Escape)
            } else if ev.id() == h_ids.chord.load(Ordering::SeqCst) {
                let pressed = ev.state() == HotKeyState::Pressed;
                h_down.store(pressed, Ordering::SeqCst);
                Some(if pressed {
                    KeyEvent::Pressed(now)
                } else {
                    KeyEvent::Released(now)
                })
            } else {
                None
            };
            if let (Some(event), Ok(sink)) = (event, h_sink.lock()) {
                if let Some(tx) = sink.as_ref() {
                    let _ = tx.send(event);
                }
            }
        }));
        Ok(MacHotkeys {
            manager,
            chord: None,
            escape,
            escape_on: false,
            ids,
            sink,
            key: Arc::new(AtomicU32::new(NO_KEY)),
            down,
        })
    }
}

/// The Carbon hot key and the virtual key code of its key.
fn to_hotkey(chord: &Chord) -> Result<(HotKey, Option<u16>), String> {
    if !chord.is_valid() {
        return Err("Choose a shortcut with a modifier and a key".into());
    }
    let name = logic::chord_key_code_name(&chord.key)
        .ok_or_else(|| format!("{} cannot be used as a shortcut key", chord.key))?;
    let key = logic::virtual_key_code(&name);
    let code = Code::from_str(&name).map_err(|_| format!("unknown key {}", chord.key))?;
    let (ctrl, alt, shift, meta) = logic::chord_modifiers(chord);
    let mut mods = Modifiers::empty();
    if ctrl {
        mods |= Modifiers::CONTROL;
    }
    if alt {
        mods |= Modifiers::ALT;
    }
    if shift {
        mods |= Modifiers::SHIFT;
    }
    if meta {
        mods |= Modifiers::META;
    }
    Ok((HotKey::new(Some(mods), code), key))
}

impl Hotkeys for MacHotkeys {
    fn register(&mut self, chord: &Chord, sink: Sender<KeyEvent>) -> Result<HotkeyMode, String> {
        let (hotkey, key) = to_hotkey(chord)?;
        if let Some(old) = self.chord.take() {
            let _ = self.manager.unregister(old);
        }
        self.manager.register(hotkey).map_err(|e| {
            format!(
                "{} is already used by another app ({e})",
                chord.display_macos()
            )
        })?;
        self.ids.chord.store(hotkey.id(), Ordering::SeqCst);
        self.chord = Some(hotkey);
        self.key
            .store(key.map_or(NO_KEY, u32::from), Ordering::SeqCst);
        if let Ok(mut s) = self.sink.lock() {
            *s = Some(sink);
        }
        Ok(HotkeyMode::PressRelease)
    }

    fn key_probe(&self) -> Option<Arc<dyn KeyProbe>> {
        Some(Arc::new(MacProbe {
            key: self.key.clone(),
            down: self.down.clone(),
        }))
    }

    fn set_escape_grab(&mut self, active: bool) {
        if active == self.escape_on {
            return;
        }
        let ok = if active {
            self.manager.register(self.escape).is_ok()
        } else {
            self.manager.unregister(self.escape).is_ok()
        };
        if ok {
            self.escape_on = active;
        }
    }
}
