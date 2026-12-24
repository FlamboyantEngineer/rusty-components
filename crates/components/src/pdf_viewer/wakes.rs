//! Waits on the requests to repaint a context, as the engine's worker makes one when it finishes
//! a job, so that a test waits on the worker rather than guessing how long it takes. The viewer's
//! behaviour tests (`tests/it/pdf_viewer.rs`) include this file too.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::{Duration, Instant},
};

use egui::Context;

/// The requests to repaint one context, from when it was watched: each says how long the
/// repaint may wait.
pub(super) struct Wakes(pub(super) Receiver<Duration>, Instant);

impl Wakes {
    /// Watches `ctx`, in place of any earlier watcher.
    pub(super) fn of(ctx: &Context) -> Self {
        let (wake, wakes) = channel();
        ctx.set_repaint_observer(move |info| {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the test that waited may have finished: its wakes then go nowhere"
            )]
            let _: Result<(), _> = wake.send(info.delay);
        });
        Self(wakes, Instant::now())
    }

    /// Waits for the next request to repaint, and for as long as it asks to wait unless another
    /// comes first; fails with `what` once 30 s have passed since watching.
    #[track_caller]
    pub(super) fn next(&self, what: &str) {
        let left = || Duration::from_secs(30).saturating_sub(self.1.elapsed());
        // A request that is already waiting is received however late it is.
        assert!(!left().is_zero(), "{what}");
        let delay = self.0.recv_timeout(left());
        assert!(delay.is_ok(), "{what}");
        if let Ok(delay) = delay
            && !delay.is_zero()
        {
            let woken = self.0.recv_timeout(delay.min(left()));
            assert!(woken != Err(RecvTimeoutError::Disconnected), "{what}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A viewer that never comes to rest fails its test at the limit.
    #[test]
    #[should_panic(expected = "it comes to rest")]
    fn a_context_that_keeps_repainting_runs_out_of_time() {
        let ctx = Context::default();
        let mut wakes = Wakes::of(&ctx);
        wakes.1 = Instant::now()
            .checked_sub(Duration::from_mins(1))
            .expect("a minute ago");
        for _ in 0..10 {
            ctx.request_repaint();
            wakes.next("it comes to rest");
        }
    }
}
