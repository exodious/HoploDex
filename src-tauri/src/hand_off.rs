//! A second start's hand-off (#231) can arrive before the main window can be
//! brought forward (#410): it is held until the window can.

use std::sync::{Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub struct HandOff(Mutex<State>);

#[derive(Default)]
struct State {
    ready: bool,
    waiting: bool,
}

impl HandOff {
    /// A second start handed off: whether to bring the window forward now.
    pub fn arrived(&self) -> bool {
        let mut state = self.state();
        state.waiting = !state.ready;
        state.ready
    }

    /// The window can be brought forward from now on: whether a hand-off was
    /// waiting for it.
    pub fn ready(&self) -> bool {
        let mut state = self.state();
        state.ready = true;
        std::mem::take(&mut state.waiting)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Two flags: nothing a panic could leave half done.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
