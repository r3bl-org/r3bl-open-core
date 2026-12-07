// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::ControlledChildTerminationHandle;
use std::{sync::{Arc,
                 atomic::{AtomicBool, Ordering}},
          thread,
          time::Duration};

/// Default timeout before the watchdog kills a hung [`PTY`] test child.
///
/// [`PTY`]: crate::core::pty
pub const PTY_TEST_WATCHDOG_TIMEOUT: Duration = Duration::from_secs(30);

/// Safety-net timer that terminates the child process if a [`PTY`] test controller hangs.
///
/// Spawns a background thread that sleeps for [`timeout`], then checks a cancellation
/// flag. If the flag is still `false` (controller did not finish), the watchdog calls
/// [`kill()`] on the `termination_handle` passed to [`new()`], to terminate the child
/// process - unblocking any blocked reads and converting an infinite hang into a bounded
/// test failure.
///
/// When the watchdog is dropped (controller finished normally), the [`Drop`] impl sets
/// the [`cancelled`] flag to `true`. The sleeping thread wakes at timeout, sees the flag,
/// and exits without terminating the child process.
///
/// [`cancelled`]: Self::cancelled
/// [`Drop`]: Self#method.drop
/// [`kill()`]: portable_pty::ChildKiller::kill
/// [`new()`]: Self::new
/// [`PTY`]: crate::core::pty
/// [`timeout`]: crate::PTY_TEST_WATCHDOG_TIMEOUT
#[allow(missing_debug_implementations)]
pub struct PtyTestWatchdog {
    /// See the [struct docs] for details.
    ///
    /// [struct docs]: Self
    pub cancelled: Arc<AtomicBool>,

    /// Zero-sized witness enforcing construction via [`Self::new`].
    _witness: Witness,
}

// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.

/// Zero-sized private token preventing struct-literal construction of
/// [`PtyTestWatchdog`] outside [`PtyTestWatchdog::new`].
struct Witness;

impl PtyTestWatchdog {
    /// Spawns the 30s timeout killer thread and returns a [`PtyTestWatchdog`] guard.
    ///
    /// Dropping a [`PtyTestWatchdog`] cancels the timer by setting `cancelled` to `true`
    /// so the background thread exits without killing the child process. Requiring
    /// construction through [`Self::new`] prevents callers from creating an inert guard
    /// without starting the watchdog thread. See the [struct docs] for details.
    ///
    /// [struct docs]: PtyTestWatchdog
    #[must_use]
    pub fn new(mut termination_handle: ControlledChildTerminationHandle) -> Self {
        let timeout = PTY_TEST_WATCHDOG_TIMEOUT;
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancelled);

        thread::spawn(move || {
            thread::sleep(timeout);
            if !flag.load(Ordering::SeqCst) {
                eprintln!(
                    "⏱️  PtyTestWatchdog: timeout ({timeout:?}) expired, killing child"
                );
                drop(termination_handle.kill());
            }
        });

        Self {
            cancelled,
            _witness: Witness,
        }
    }
}

impl Drop for PtyTestWatchdog {
    /// See the [struct docs] for details.
    ///
    /// [struct docs]: Self
    fn drop(&mut self) { self.cancelled.store(true, Ordering::SeqCst); }
}
