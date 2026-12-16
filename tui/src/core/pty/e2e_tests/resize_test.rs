// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

//! End-to-end test verifying [`PtyInputEvent::Resize`] updates the child process's
//! terminal dimensions across Unix and Windows.
//!
//! # Why This Test Uses an Arithmetic Readiness Probe
//!
//! When a command is written to a [`PTY`] with terminal echo enabled, two lines appear on
//! the output stream:
//!
//! ```text
//! Line 1 (typed input echo):  $ echo READY
//! Line 2 (shell output):      READY
//! ```
//!
//! Line 1 appears before the shell runs anything: the terminal driver mirrors the typed
//! keystrokes immediately. The readiness loop must wait for Line 2 as proof that the
//! shell has booted, parsed the line, and executed the command (which also acts as a
//! synchronization barrier after [`PtyInputEvent::Resize`]).
//!
//! Sending `echo READY` and checking `captured_output.contains("READY")` does not work
//! reliably because Line 1 (`$ echo READY`) already contains `"READY"`. The check
//! triggers on the echoed input even if the shell has not executed the line yet (which
//! can mask line-ending or startup bugs on Windows [`ConPTY`]).
//!
//! Instead, this test asks the shell to evaluate `111111 + 222222` and waits for
//! `"333333"`:
//!
//! - **Line 1 (echoed command)**: `echo $((111111 + 222222))` (Unix) or `set /a
//!   111111+222222` (Windows). Never contains `"333333"`.
//! - **Line 2 (shell output)**: `333333`. Appears only after the shell actually executes
//!   the command, and is long enough not to collide with [`ConPTY`] escape sequences
//!   (such as `ESC [ ? 9001 h` or `ESC [ ? 1004 h`) or OS version banners.
//!
//! [`ConPTY`]: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
//! [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
//! [`PtyInputEvent::Resize`]: crate::PtyInputEvent::Resize

use super::cross_platform_commands;
use crate::{DefaultPtySessionConfig, PtyInputEvent, PtyOutputEvent,
            PtySessionConfigToken, vp_height, vp_width};
use std::time::{Duration, Instant};

#[test]
fn test_pty_resize() {
    let session = cross_platform_commands::sh()
        .with_config(
            DefaultPtySessionConfig
                + PtySessionConfigToken::Size(vp_width(80) + vp_height(24)),
        )
        .try_start()
        .expect("Failed to spawn session");

    // 1. Resize immediately.
    let new_size = vp_width(100) + vp_height(50);
    session
        .tx_input_event
        .send(PtyInputEvent::Resize(new_size))
        .expect("Failed to send resize");

    // 2. Wait for the shell to be ready by having it evaluate `111111 + 222222` and
    //    polling until "333333" appears. Using an arithmetic probe prevents PTY input
    //    echo (which mirrors the typed command before execution) from false-triggering.
    let probe_cmd = cross_platform_commands::arithmetic_probe_cmd();

    session
        .tx_input_event
        .send(PtyInputEvent::WriteLine(probe_cmd.to_string()))
        .expect("Failed to send readiness probe");

    let mut captured_output = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            !remaining.is_zero(),
            "Shell did not become ready within 5 seconds"
        );
        match session.rx_output_event.recv_timeout(remaining) {
            Ok(PtyOutputEvent::Output(bytes)) => {
                captured_output.extend_from_slice(&bytes);
                if String::from_utf8_lossy(&captured_output)
                    .contains(cross_platform_commands::ARITHMETIC_PROBE_EXPECTED)
                {
                    break;
                }
            }
            Ok(_) => {} // Ignore non-output events.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                panic!("Output channel closed before shell became ready");
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                panic!("Shell did not become ready within 5 seconds: timed out");
            }
        }
    }

    // 3. Query the resized dimensions and exit the shell. The orchestrator tears down the
    //    writer thread automatically once the child exits, so we do not send a premature
    //    `PtyInputEvent::Close` (which would inject `^Z\r\n` on Windows).
    #[cfg(unix)]
    let cmd = "stty size && exit";
    #[cfg(windows)]
    // Format a distinct marker so the assertion cannot false-match ConPTY VT escapes
    // (e.g. `ESC[?1004h` containing "100" or `ESC[50;1H` containing "50") or echo.
    let cmd = "powershell.exe -NoProfile -Command \"$s = $host.UI.RawUI.WindowSize; \
               Write-Output ('SIZE=' + $s.Width + 'x' + $s.Height)\" & exit";

    session
        .tx_input_event
        .send(PtyInputEvent::WriteLine(cmd.to_string()))
        .expect("Failed to send input");

    // 4. Wait for completion.
    let _status = session
        .orchestrator_task_handle
        .join()
        .expect("Join error")
        .expect("Session error");

    // 5. Drain remaining output from the channel.
    while let Ok(event) = session.rx_output_event.try_recv() {
        if let PtyOutputEvent::Output(bytes) = event {
            captured_output.extend_from_slice(&bytes);
        }
    }

    let output_str = String::from_utf8_lossy(&captured_output);

    #[cfg(unix)]
    assert!(
        output_str.contains("50 100"),
        "Output did not contain '50 100'. Actual output: {output_str}",
    );

    #[cfg(windows)]
    assert!(
        output_str.contains("SIZE=100x50"),
        "Output did not contain 'SIZE=100x50'. Actual output: {output_str}",
    );
}
