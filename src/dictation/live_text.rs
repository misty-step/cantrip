//! Explicit demand for streaming partials. Only first-run practice reads the
//! board. A recording owns its publisher, so every ending clears the board;
//! typing and client requests consume partials directly, not via this board.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::transcription::engine::Partial;

struct Board {
    /// The publisher whose text is current, or 0 when none is.
    owner: u64,
    /// The current publisher's latest text.
    text: Option<Partial>,
}

static BOARD: Mutex<Board> = Mutex::new(Board {
    owner: 0,
    text: None,
});
static NEXT_PUBLISHER: AtomicU64 = AtomicU64::new(1);
static DEMANDS: AtomicUsize = AtomicUsize::new(0);
#[cfg(target_os = "linux")]
static TYPING: AtomicUsize = AtomicUsize::new(0);
static CLIENTS: AtomicUsize = AtomicUsize::new(0);

fn board() -> MutexGuard<'static, Board> {
    BOARD.lock().unwrap_or_else(|error| error.into_inner())
}

/// The text the recording in progress has shown, if any.
pub(crate) fn current() -> Option<Partial> {
    board().text.clone()
}

/// Requests provisional text in the first run's practice field.
pub(crate) struct Demand(());

pub(crate) fn demand() -> Demand {
    DEMANDS.fetch_add(1, Ordering::AcqRel);
    Demand(())
}

impl Drop for Demand {
    fn drop(&mut self) {
        DEMANDS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Asks dictation streams to publish their text for Live typing's
/// input-method preedit.
#[cfg(target_os = "linux")]
pub(crate) struct TypingDemand(());

#[cfg(target_os = "linux")]
pub(crate) fn typing_demand() -> TypingDemand {
    TYPING.fetch_add(1, Ordering::AcqRel);
    TypingDemand(())
}

#[cfg(target_os = "linux")]
impl Drop for TypingDemand {
    fn drop(&mut self) {
        TYPING.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Asks dictation streams to publish their text for a `/dictations` client
/// that asked for partials.
#[cfg(any(test, target_os = "linux", target_os = "windows"))]
pub(crate) struct ClientDemand(());

#[cfg(any(test, target_os = "linux", target_os = "windows"))]
pub(crate) fn client_demand() -> ClientDemand {
    CLIENTS.fetch_add(1, Ordering::AcqRel);
    ClientDemand(())
}

#[cfg(any(test, target_os = "linux", target_os = "windows"))]
impl Drop for ClientDemand {
    fn drop(&mut self) {
        CLIENTS.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Whether anything holds a [`Demand`], a `ClientDemand`, or a
/// `TypingDemand` on Linux.
pub(crate) fn demanded() -> bool {
    DEMANDS.load(Ordering::Acquire) > 0 || CLIENTS.load(Ordering::Acquire) > 0 || typing_demanded()
}

/// Whether a `TypingDemand` is held: Live typing is Linux only.
#[cfg(target_os = "linux")]
fn typing_demanded() -> bool {
    TYPING.load(Ordering::Acquire) > 0
}

#[cfg(not(target_os = "linux"))]
fn typing_demanded() -> bool {
    false
}

/// Whether practice requested the recording's text.
pub(crate) fn board_demanded() -> bool {
    DEMANDS.load(Ordering::Acquire) > 0
}

/// One recording's hold on the live text.
pub(crate) struct Publisher {
    id: u64,
}

impl Publisher {
    pub(crate) fn new() -> Self {
        Self {
            id: NEXT_PUBLISHER.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Shows `partial`, replacing any other recording's text.
    pub(crate) fn show(&self, partial: &Partial) {
        let mut board = board();
        board.owner = self.id;
        board.text = Some(partial.clone());
    }
}

impl Drop for Publisher {
    /// Clears the text if it is still this recording's.
    fn drop(&mut self) {
        let mut board = board();
        if board.owner == self.id {
            board.owner = 0;
            board.text = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The board is process-wide; these tests take turns with it.
    static TURN: Mutex<()> = Mutex::new(());

    fn turn() -> MutexGuard<'static, ()> {
        TURN.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn said(stable: &str) -> Partial {
        Partial {
            stable: stable.into(),
            tentative: String::new(),
        }
    }

    #[test]
    fn a_recording_shows_its_text_and_clears_it_when_it_ends() {
        let _turn = turn();
        let recording = Publisher::new();
        recording.show(&said("so the plan"));
        recording.show(&said("so the plan for today"));
        assert_eq!(current().unwrap().stable, "so the plan for today");
        drop(recording);
        assert_eq!(current(), None);
    }

    #[test]
    fn an_older_recording_ending_never_clears_a_newer_ones_text() {
        let _turn = turn();
        let older = Publisher::new();
        older.show(&said("old"));
        let newer = Publisher::new();
        newer.show(&said("new"));
        drop(older);
        assert_eq!(current(), Some(said("new")));
        drop(newer);
        assert!(current().is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_typing_demand_feeds_the_engine_without_wanting_practice_text() {
        let _turn = turn();
        let before = board_demanded();
        let demand = typing_demand();
        assert!(demanded(), "the engine publishes for a typing demand");
        assert_eq!(
            board_demanded(),
            before,
            "typing alone never asks for practice text"
        );
        drop(demand);
    }

    #[test]
    fn a_recording_that_never_showed_text_clears_nothing() {
        let _turn = turn();
        let owner = Publisher::new();
        owner.show(&said("still recording"));
        drop(Publisher::new());
        assert_eq!(current(), Some(said("still recording")));
    }
}
