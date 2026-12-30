//! Close admission *before* swapping. Observing an idle snapshot (even on
//! the listener thread) would race the next shortcut or meeting start.
use color_eyre::eyre::{Result, ensure};
use std::sync::{
    Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

#[derive(Default, PartialEq)]
enum Admission {
    #[default]
    Open,
    Installing,
    Restarting,
}

#[derive(Default)]
struct State {
    active: usize,
    admission: Admission,
}

#[derive(Default)]
struct Gate {
    requested: AtomicBool,
    state: Mutex<State>,
    changed: Condvar,
}

static GATE: std::sync::LazyLock<Gate> = std::sync::LazyLock::new(Gate::default);

pub(crate) struct Activity<'a>(&'a Gate);

pub(crate) fn enter() -> Result<Activity<'static>> {
    GATE.enter()
}

impl Gate {
    fn enter(&self) -> Result<Activity<'_>> {
        let mut state = self.state.lock().unwrap();
        ensure!(
            state.admission == Admission::Open,
            "Cantrip is restarting to update"
        );
        state.active += 1;
        Ok(Activity(self))
    }

    fn install(&self, canceled: &AtomicBool, swap: impl FnOnce() -> Result<()>) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        self.requested.store(true, Ordering::Release);
        while state.active != 0 && !canceled.load(Ordering::Acquire) {
            state = self
                .changed
                .wait_timeout(state, Duration::from_millis(100))
                .unwrap()
                .0;
        }
        self.requested.store(false, Ordering::Release);
        if canceled.load(Ordering::Acquire) {
            state.admission = Admission::Open;
            self.changed.notify_all();
            color_eyre::eyre::bail!("Update cancelled during shutdown");
        }
        state.admission = Admission::Installing;
        drop(state);
        let result = swap();
        let mut state = self.state.lock().unwrap();
        state.admission = if result.is_ok() {
            Admission::Restarting
        } else {
            Admission::Open
        };
        self.changed.notify_all();
        result
    }
}

pub(super) fn install(canceled: &AtomicBool, swap: impl FnOnce() -> Result<()>) -> Result<()> {
    GATE.install(canceled, swap)
}

impl Activity<'_> {
    /// The listener owns one permit across the whole loop, including
    /// microphone opening, tails, inference and paste. Only park between
    /// takes and when all other work has drained. No lock on an ordinary tick.
    pub(crate) fn restarting(&self, busy: impl FnOnce() -> bool) -> bool {
        let gate = self.0;
        if !gate.requested.load(Ordering::Acquire) || busy() {
            return false;
        }
        let mut state = gate.state.lock().unwrap();
        if state.active != 1 || !gate.requested.load(Ordering::Acquire) {
            return false;
        }
        state.active = 0;
        state.admission = Admission::Installing;
        gate.changed.notify_all();
        while state.admission == Admission::Installing {
            state = gate.changed.wait(state).unwrap();
        }
        state.active += 1;
        state.admission == Admission::Restarting
    }
}

impl Drop for Activity<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state.lock().unwrap();
        state.active -= 1;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_then_transcription_then_idle_failure_and_retry() {
        let gate = Gate::default();
        let listener = gate.enter().unwrap();
        for success in [false, true] {
            std::thread::scope(|s| {
                let meeting = gate.enter().unwrap();
                let worker = s.spawn(|| {
                    gate.install(&AtomicBool::new(false), || {
                        assert!(gate.enter().is_err());
                        ensure!(success, "swap failed");
                        Ok(())
                    })
                });
                while !gate.requested.load(Ordering::Acquire) {
                    std::thread::yield_now()
                }
                assert!(!listener.restarting(|| false));
                drop(meeting);
                assert!(!listener.restarting(|| true));
                assert_eq!(listener.restarting(|| false), success);
                assert_eq!(worker.join().unwrap().is_ok(), success);
                assert_eq!(gate.enter().is_err(), success);
            });
        }
    }
}
