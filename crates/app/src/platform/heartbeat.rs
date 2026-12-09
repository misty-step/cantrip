//! Lost key-up reconciliation for the global shortcut. A hotkey backend can
//! miss the chord's release (secure input, sleep, a grab handed to another
//! client, focus quirks). The core tracker would then stay `Down` and treat
//! every later press as auto-repeat, so the take could not be stopped from
//! the keyboard. While the chord is believed held, this samples the *physical*
//! key every 50 ms through the backend's [`KeyProbe`]. When the key is up on
//! two consecutive samples, it sends [`KeyEvent::Heartbeat`] `{ held: false }`
//! (applied as a release at the first "up" sample) and clears the backend's
//! own down latch. A release is therefore reconciled within two periods
//! (50–100 ms) of the key coming up, including a tap shorter than one period
//! whose key-up was lost before the first sample. Every hold is sampled
//! afresh: the tracker's hold generation moves at each boundary, so trust
//! never carries from one hold into the next even when both fall between two
//! polls, and a heartbeat that lands after its hold ended is ignored. A hold
//! begun over IPC ([`HoldOwner::Ipc`]) is never sampled: neither the physical
//! key nor a backend latch left by an earlier physical hold speaks for it.
//!
//! OS-free: the probes live in `platform/{linux,macos}`.

use cantrip_core::shortcut::{Hold, HoldOwner, KeyEvent};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Sampling period while the chord is believed held.
pub const PERIOD: Duration = Duration::from_millis(50);

/// A snapshot of the backend's own down latch. `generation` moves at every
/// press the backend delivers, so a snapshot names one press: a clear made
/// for it can never erase a newer press that landed after it was taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Latch {
    /// The backend delivered the chord's press and not yet its release.
    pub latched: bool,
    /// Presses the backend has delivered (monotonic).
    pub generation: u64,
}

/// Physical state of the registered chord key, read by the heartbeat thread.
pub trait KeyProbe: Send + Sync {
    /// `Some(true)` while the chord's key is physically down, `Some(false)`
    /// while it is up, `None` when this session cannot tell right now.
    fn chord_held(&self) -> Option<bool>;
    /// The backend's down latch (it would swallow the next press as a
    /// repeat while latched). Read *before* [`KeyProbe::chord_held`].
    fn latch(&self) -> Latch {
        Latch::default()
    }
    /// A lost key-up was reconciled for the press `seen` names: forget the
    /// backend's down latch, but only if no press was delivered since `seen`
    /// was read (compare-and-swap on the generation). `false` means a newer
    /// press owns the latch now and it was kept.
    fn reconcile_release(&self, _seen: Latch) -> bool {
        true
    }
}

/// The sampling decision, separate from threads and clocks so it is tested
/// directly.
#[derive(Debug, Default)]
pub struct Reconciler {
    /// The tracker's hold generation this state belongs to.
    generation: u64,
    /// First of the consecutive "up" samples seen while believed down.
    up_since: Option<Instant>,
    /// The probe has reported the key held during *this* hold. A hold driven
    /// by `cantrip ipc hotkey-down` from another key reads "up" throughout and
    /// must never be ended by it, so without a backend latch "up" is trusted
    /// only after "down" was seen since the hold began.
    trusted: bool,
    /// The backend latch generation the current "up" streak belongs to: a
    /// press delivered mid-streak restarts it.
    latch_generation: u64,
}

impl Reconciler {
    /// One sample. `generation`: the tracker's hold generation; a new one
    /// starts from nothing, never inheriting the last hold's trust or grace.
    /// `believed_down`: the tracker or the backend thinks the chord is held.
    /// `latch`: the backend's latch, read before `held`. When latched, the
    /// backend itself saw this chord's key go down and has not seen it come
    /// up, so an "up" reading is trusted at once — a tap shorter than one
    /// period whose key-up was lost is never sampled "down" and would
    /// otherwise stay latched. `held`: the probe's
    /// physical reading; a probe that cannot see the key (macOS without the
    /// Input Monitoring grant) reports `None` and never ends a hold.
    pub fn sample(
        &mut self,
        generation: u64,
        believed_down: bool,
        latch: Latch,
        held: Option<bool>,
        now: Instant,
    ) -> Option<KeyEvent> {
        if !believed_down || generation != self.generation {
            *self = Reconciler {
                generation,
                latch_generation: latch.generation,
                ..Reconciler::default()
            };
        }
        if !believed_down {
            return None;
        }
        if latch.generation != self.latch_generation {
            // A press was delivered since the streak began: its up samples
            // only count from here.
            self.latch_generation = latch.generation;
            self.up_since = None;
        }
        let latched = latch.latched;
        match held {
            Some(true) => {
                self.trusted = true;
                self.up_since = None;
                None
            }
            Some(false) if self.trusted || latched => match self.up_since {
                // A real key-up is normally delivered well inside one period;
                // wait one more sample so it always wins the race.
                None => {
                    self.up_since = Some(now);
                    None
                }
                Some(at) if now.saturating_duration_since(at) >= PERIOD => {
                    self.up_since = None;
                    Some(KeyEvent::Heartbeat {
                        held: false,
                        at,
                        generation,
                    })
                }
                Some(_) => None,
            },
            Some(false) | None => {
                self.up_since = None;
                None
            }
        }
    }
}

impl Reconciler {
    /// One poll of the heartbeat thread: reads the probe for the tracker's
    /// `hold` and clears the backend latch when a release is reconciled.
    /// While an IPC-owned hold is held, nothing is read or trusted — not
    /// even a backend latch a cancelled physical hold left set when its
    /// key-up was lost — so no synthetic release can end it.
    ///
    /// The latch is read before the key, and the clear is a compare-and-swap
    /// on that reading's generation: a press delivered between the key read
    /// and the clear keeps its latch, no release is sent, and the streak
    /// starts again for the new press. A release is sent only together with
    /// a clear the probe accepted; when it refuses (a newer press, the key
    /// down again, or a blind re-read) the hold simply continues.
    pub fn poll(&mut self, hold: Hold, probe: &dyn KeyProbe, now: Instant) -> Option<KeyEvent> {
        if hold.held && hold.owner == HoldOwner::Ipc {
            return self.sample(hold.generation, false, Latch::default(), None, now);
        }
        let latch = probe.latch();
        let down = hold.held || latch.latched;
        let held = if down { probe.chord_held() } else { None };
        let ev = self.sample(hold.generation, down, latch, held, now)?;
        if probe.reconcile_release(latch) {
            Some(ev)
        } else {
            None
        }
    }
}

/// Run the heartbeat for the app's lifetime. `hold` reads the core tracker's
/// [`Hold`] ([`cantrip_core::app::AppCore::shortcut_hold`]); events go to the
/// same channel as the backend's presses and releases, so they stay ordered.
pub fn spawn(
    probe: Arc<dyn KeyProbe>,
    hold: impl Fn() -> Hold + Send + 'static,
    sink: Sender<KeyEvent>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("cantrip-key-heartbeat".into())
        .spawn(move || {
            let mut r = Reconciler::default();
            loop {
                std::thread::sleep(PERIOD);
                if let Some(ev) = r.poll(hold(), &*probe, Instant::now()) {
                    if sink.send(ev).is_err() {
                        return;
                    }
                }
            }
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantrip_core::shortcut::{PressTracker, ShortcutAction};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Mutex};

    const UNLATCHED: Latch = Latch {
        latched: false,
        generation: 0,
    };
    const LATCHED: Latch = Latch {
        latched: true,
        generation: 0,
    };

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn two_up_samples_end_a_hold_at_the_first() {
        let t0 = Instant::now();
        let mut r = Reconciler::default();
        assert_eq!(r.sample(0, true, UNLATCHED, Some(true), ms(t0, 50)), None);
        assert_eq!(
            r.sample(0, true, UNLATCHED, Some(false), ms(t0, 400)),
            None,
            "grace"
        );
        assert_eq!(
            r.sample(0, true, UNLATCHED, Some(false), ms(t0, 450)),
            Some(KeyEvent::Heartbeat {
                held: false,
                at: ms(t0, 400),
                generation: 0
            })
        );
    }

    #[test]
    fn a_key_down_again_or_a_delivered_release_cancels_the_grace() {
        let t0 = Instant::now();
        let mut r = Reconciler::default();
        r.sample(0, true, UNLATCHED, Some(true), ms(t0, 50));
        r.sample(0, true, UNLATCHED, Some(false), ms(t0, 100));
        assert_eq!(r.sample(0, true, UNLATCHED, Some(true), ms(t0, 150)), None);
        assert_eq!(r.sample(0, true, UNLATCHED, Some(false), ms(t0, 200)), None);
        // The real key-up arrived: the tracker no longer believes down.
        assert_eq!(r.sample(0, false, UNLATCHED, None, ms(t0, 250)), None);
        assert_eq!(r.sample(0, true, UNLATCHED, Some(false), ms(t0, 300)), None);
    }

    #[test]
    fn a_probe_that_never_saw_the_key_held_never_ends_a_hold() {
        let t0 = Instant::now();
        let mut r = Reconciler::default();
        for i in 1..100 {
            assert_eq!(
                r.sample(0, true, UNLATCHED, Some(false), ms(t0, 50 * i)),
                None
            );
        }
        let mut r = Reconciler::default();
        for i in 1..100 {
            assert_eq!(r.sample(0, true, UNLATCHED, None, ms(t0, 50 * i)), None);
        }
    }

    /// A tap shorter than one period whose key-up was lost before the first
    /// poll: the probe never samples "down", yet the backend latched the
    /// press, so the first "up" sample starts the grace and the second ends
    /// the hold — within two periods of the press, never latched for good.
    #[test]
    fn a_lost_key_up_on_a_tap_never_sampled_down_unlatches_within_two_periods() {
        let t0 = Instant::now(); // Pressed; the key-up at ~20 ms is lost
        let mut tracker = PressTracker::new();
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(t0)),
            ShortcutAction::Start
        );
        let Hold {
            generation,
            held: down,
            ..
        } = tracker.hold();
        let mut r = Reconciler::default();
        assert_eq!(
            r.sample(generation, down, LATCHED, Some(false), ms(t0, 50)),
            None,
            "grace"
        );
        let ev = r.sample(generation, down, LATCHED, Some(false), ms(t0, 100));
        assert_eq!(
            ev,
            Some(KeyEvent::Heartbeat {
                held: false,
                at: ms(t0, 50),
                generation
            }),
            "unlatched at the second up sample, 2 × PERIOD after the press"
        );
        // Released at the first up sample: a tap, so the take toggles on.
        assert_eq!(tracker.on_event(ev.unwrap()), ShortcutAction::None);
        assert!(!tracker.key_down(), "the tracker no longer believes down");
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(ms(t0, 500))),
            ShortcutAction::Stop,
            "one press stops the toggled take"
        );
    }

    /// The verifier's trace: hold #1 is sampled down at 50 ms, then cancelled
    /// and released; an IPC hold #2 (another key: the chord stays up and
    /// unlatched) begins at 65 ms, before the next poll. The polls at 100 and
    /// 150 ms read "up" but belong to a new generation, so they inherit no
    /// trust and never turn hold #2 into a toggle; the IPC key-up at 700 ms
    /// stops the take. A heartbeat stamped with hold #1's generation is
    /// ignored by hold #2.
    #[test]
    fn a_new_hold_between_polls_never_inherits_the_last_holds_trust() {
        let t0 = Instant::now();
        let mut tracker = PressTracker::new();
        let mut r = Reconciler::default();
        let mut poll = |tracker: &PressTracker, latched: bool, held, at| {
            let Hold {
                generation,
                held: down,
                ..
            } = tracker.hold();
            let latch = if latched { LATCHED } else { UNLATCHED };
            r.sample(generation, down || latched, latch, held, ms(t0, at))
        };
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(ms(t0, 10))),
            ShortcutAction::Start
        );
        let hold1 = tracker.hold().generation;
        assert_eq!(
            poll(&tracker, true, Some(true), 50),
            None,
            "hold #1 sampled down"
        );
        assert_eq!(tracker.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
        // The chord comes up (its release is a stray now); backend unlatched.
        assert_eq!(
            tracker.on_event(KeyEvent::Released(ms(t0, 55))),
            ShortcutAction::None
        );
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(ms(t0, 65))),
            ShortcutAction::Start,
            "IPC hold #2"
        );
        assert_ne!(tracker.hold().generation, hold1, "a new hold generation");
        assert_eq!(poll(&tracker, false, Some(false), 100), None);
        assert_eq!(
            poll(&tracker, false, Some(false), 150),
            None,
            "no inherited trust"
        );
        for at in (200..700).step_by(50) {
            assert_eq!(
                poll(&tracker, false, Some(false), at),
                None,
                "IPC hold never cut"
            );
        }
        let stale = KeyEvent::Heartbeat {
            held: false,
            at: ms(t0, 100),
            generation: hold1,
        };
        assert_eq!(
            tracker.on_event(stale),
            ShortcutAction::None,
            "stale tick ignored"
        );
        assert!(tracker.key_down(), "hold #2 is still a hold, not a toggle");
        assert_eq!(
            tracker.on_event(KeyEvent::Released(ms(t0, 700))),
            ShortcutAction::Stop,
            "the IPC key-up stops recording"
        );
        assert!(!tracker.active());
    }

    #[test]
    fn a_latched_hold_with_a_blind_probe_is_never_ended() {
        let t0 = Instant::now();
        let mut r = Reconciler::default();
        for i in 1..100 {
            assert_eq!(r.sample(0, true, LATCHED, None, ms(t0, 50 * i)), None);
        }
    }

    #[test]
    fn trust_is_earned_again_on_every_hold() {
        let t0 = Instant::now();
        let mut r = Reconciler::default();
        r.sample(0, true, UNLATCHED, Some(true), ms(t0, 50));
        r.sample(0, false, UNLATCHED, None, ms(t0, 100)); // that hold ended normally
                                                          // A later hold the probe cannot see (another key via IPC, or a
                                                          // revoked permission) is never cut short.
        for i in 3..100 {
            assert_eq!(
                r.sample(0, true, UNLATCHED, Some(false), ms(t0, 50 * i)),
                None
            );
        }
    }

    struct Probe {
        held: AtomicBool,
        latch: AtomicBool,
        reconciled: Mutex<usize>,
    }
    impl KeyProbe for Probe {
        fn chord_held(&self) -> Option<bool> {
            Some(self.held.load(Ordering::SeqCst))
        }
        fn latch(&self) -> Latch {
            Latch {
                latched: self.latched(),
                generation: 0,
            }
        }
        fn reconcile_release(&self, _seen: Latch) -> bool {
            self.latch.store(false, Ordering::SeqCst);
            *self.reconciled.lock().unwrap() += 1;
            true
        }
    }
    impl Probe {
        fn latched(&self) -> bool {
            self.latch.load(Ordering::SeqCst)
        }
    }

    /// The production thread: a tap whose key-up was lost before the first
    /// poll (the probe never reads the key held) is still reconciled.
    #[test]
    fn the_heartbeat_thread_unlatches_a_tap_never_sampled_down() {
        let probe = Arc::new(Probe {
            held: AtomicBool::new(false),
            latch: AtomicBool::new(true),
            reconciled: Mutex::new(0),
        });
        let tracker = Arc::new(Mutex::new(PressTracker::new()));
        assert_eq!(
            tracker
                .lock()
                .unwrap()
                .on_event(KeyEvent::Pressed(Instant::now())),
            ShortcutAction::Start
        );
        let (tx, rx) = mpsc::channel();
        let t = tracker.clone();
        spawn(probe.clone(), move || t.lock().unwrap().hold(), tx).unwrap();
        let ev = rx.recv_timeout(Duration::from_secs(2)).expect("heartbeat");
        assert!(matches!(ev, KeyEvent::Heartbeat { held: false, .. }));
        assert_eq!(tracker.lock().unwrap().on_event(ev), ShortcutAction::None);
        assert!(!tracker.lock().unwrap().key_down(), "no longer latched");
        assert!(!probe.latched(), "backend latch released");
        assert_eq!(*probe.reconciled.lock().unwrap(), 1);
    }

    /// The cold verifier's trace: physical hold #1 latches the backend, is
    /// sampled down at 50 ms and cancelled by Escape, and its key-up is lost,
    /// so the backend latch stays set. An IPC hold #2 begins at 65 ms with
    /// the chord physically up. The 100 and 150 ms polls (and every one
    /// after) read "up" with the stale latch still set, yet the hold is
    /// IPC-owned: no synthetic release, hold #2 stays a hold, and its IPC
    /// key-up at 700 ms stops the take. Only then is the stale latch cleared.
    #[test]
    fn a_stale_physical_latch_never_ends_an_ipc_hold() {
        let t0 = Instant::now();
        let probe = Probe {
            held: AtomicBool::new(true),
            latch: AtomicBool::new(true),
            reconciled: Mutex::new(0),
        };
        let mut tracker = PressTracker::new();
        let mut r = Reconciler::default();
        assert_eq!(
            tracker.on_event(KeyEvent::Pressed(ms(t0, 10))),
            ShortcutAction::Start
        );
        assert_eq!(r.poll(tracker.hold(), &probe, ms(t0, 50)), None);
        assert_eq!(tracker.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
        probe.held.store(false, Ordering::SeqCst); // key-up lost: still latched
        assert_eq!(
            tracker.on_event(KeyEvent::IpcPressed(ms(t0, 65))),
            ShortcutAction::Start,
            "IPC hold #2"
        );
        assert!(probe.latched(), "the stale latch outlives hold #1");
        assert_eq!(r.poll(tracker.hold(), &probe, ms(t0, 100)), None);
        assert_eq!(
            r.poll(tracker.hold(), &probe, ms(t0, 150)),
            None,
            "no synthetic release from a stale latch"
        );
        for at in (200..700).step_by(50) {
            assert_eq!(r.poll(tracker.hold(), &probe, ms(t0, at)), None);
        }
        assert!(tracker.key_down(), "hold #2 is still a hold, not a toggle");
        assert_eq!(*probe.reconciled.lock().unwrap(), 0);
        assert_eq!(
            tracker.on_event(KeyEvent::IpcReleased(ms(t0, 700))),
            ShortcutAction::Stop,
            "the IPC key-up stops recording"
        );
        assert!(!tracker.active());
        // Hold #2 over: the stale latch is reconciled, changing nothing.
        assert_eq!(r.poll(tracker.hold(), &probe, ms(t0, 750)), None);
        let ev = r
            .poll(tracker.hold(), &probe, ms(t0, 800))
            .expect("unlatch");
        assert_eq!(tracker.on_event(ev), ShortcutAction::None);
        assert!(!probe.latched(), "backend latch released");
    }

    /// The production thread on the same trace: a cancelled physical hold
    /// whose key-up was lost leaves the backend latched; an IPC hold started
    /// before the next poll is never cut by the heartbeat.
    #[test]
    fn the_heartbeat_thread_never_ends_an_ipc_hold_on_a_stale_latch() {
        let probe = Arc::new(Probe {
            held: AtomicBool::new(true),
            latch: AtomicBool::new(true),
            reconciled: Mutex::new(0),
        });
        let tracker = Arc::new(Mutex::new(PressTracker::new()));
        assert_eq!(
            tracker
                .lock()
                .unwrap()
                .on_event(KeyEvent::Pressed(Instant::now())),
            ShortcutAction::Start
        );
        let (tx, rx) = mpsc::channel();
        let t = tracker.clone();
        spawn(probe.clone(), move || t.lock().unwrap().hold(), tx).unwrap();
        std::thread::sleep(Duration::from_millis(150)); // hold #1 sampled held
        {
            let mut t = tracker.lock().unwrap(); // all between two polls
            assert_eq!(t.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
            probe.held.store(false, Ordering::SeqCst); // key-up lost
            assert_eq!(
                t.on_event(KeyEvent::IpcPressed(Instant::now())),
                ShortcutAction::Start
            );
        }
        std::thread::sleep(Duration::from_millis(400));
        assert!(rx.try_recv().is_err(), "no heartbeat cut the IPC hold");
        assert!(probe.latched());
        assert_eq!(
            tracker
                .lock()
                .unwrap()
                .on_event(KeyEvent::IpcReleased(Instant::now())),
            ShortcutAction::Stop,
            "the IPC key-up stops recording"
        );
    }

    /// The production thread: hold #1 is sampled held, then cancelled and
    /// released, and an IPC hold #2 starts before the next poll with the
    /// chord up and unlatched. No heartbeat cuts hold #2; its IPC key-up
    /// stops the take.
    #[test]
    fn the_heartbeat_thread_never_carries_trust_into_an_ipc_hold() {
        let probe = Arc::new(Probe {
            held: AtomicBool::new(true),
            latch: AtomicBool::new(true),
            reconciled: Mutex::new(0),
        });
        let tracker = Arc::new(Mutex::new(PressTracker::new()));
        let pressed = |t: &Mutex<PressTracker>| {
            t.lock()
                .unwrap()
                .on_event(KeyEvent::Pressed(Instant::now()))
        };
        assert_eq!(pressed(&tracker), ShortcutAction::Start);
        let (tx, rx) = mpsc::channel();
        let t = tracker.clone();
        spawn(probe.clone(), move || t.lock().unwrap().hold(), tx).unwrap();
        std::thread::sleep(Duration::from_millis(150)); // hold #1 sampled held
        {
            let mut t = tracker.lock().unwrap(); // all between two polls
            assert_eq!(t.on_event(KeyEvent::Escape), ShortcutAction::Cancel);
            probe.held.store(false, Ordering::SeqCst);
            probe.latch.store(false, Ordering::SeqCst);
            t.on_event(KeyEvent::Released(Instant::now()));
            assert_eq!(
                t.on_event(KeyEvent::Pressed(Instant::now())),
                ShortcutAction::Start
            );
        }
        std::thread::sleep(Duration::from_millis(400));
        assert!(rx.try_recv().is_err(), "no heartbeat cut the IPC hold");
        assert_eq!(
            tracker
                .lock()
                .unwrap()
                .on_event(KeyEvent::Released(Instant::now())),
            ShortcutAction::Stop,
            "the IPC key-up stops recording"
        );
    }

    /// The production thread against the core tracker: a hold whose key-up
    /// the backend lost still stops, and the backend latch is released so
    /// the next press starts a new take.
    #[test]
    fn the_heartbeat_thread_stops_a_hold_whose_key_up_was_lost() {
        let probe = Arc::new(Probe {
            held: AtomicBool::new(true),
            latch: AtomicBool::new(true),
            reconciled: Mutex::new(0),
        });
        let tracker = Arc::new(Mutex::new(PressTracker::new()));
        let t0 = Instant::now();
        assert_eq!(
            tracker.lock().unwrap().on_event(KeyEvent::Pressed(t0)),
            ShortcutAction::Start
        );
        let (tx, rx) = mpsc::channel();
        let t = tracker.clone();
        spawn(probe.clone(), move || t.lock().unwrap().hold(), tx).unwrap();
        std::thread::sleep(Duration::from_millis(400)); // held ≥ 300 ms
        probe.held.store(false, Ordering::SeqCst); // key-up never delivered
        let ev = rx.recv_timeout(Duration::from_secs(2)).expect("heartbeat");
        assert!(matches!(ev, KeyEvent::Heartbeat { held: false, .. }));
        assert_eq!(
            tracker.lock().unwrap().on_event(ev),
            ShortcutAction::Stop,
            "hold-to-talk ends"
        );
        assert!(!probe.latched(), "backend latch released");
        assert_eq!(*probe.reconciled.lock().unwrap(), 1);
        assert_eq!(
            tracker
                .lock()
                .unwrap()
                .on_event(KeyEvent::Pressed(Instant::now())),
            ShortcutAction::Start,
            "the next press starts a take"
        );
    }
}
