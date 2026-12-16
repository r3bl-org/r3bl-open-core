// Copyright (c) 2025-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{AsyncDebouncedDeadline, CONTROL_C, DebouncedState, EIO, GLYPH_CONTROLLED,
            GLYPH_CONTROLLER_CLEANUP, GLYPH_SUCCESS, InputDevice, KeyState, LineState,
            MSG_CONTROLLED_READY, MSG_LINE_PREFIX, PtyTestContext, SegIndex, StdMutex,
            StdoutMock, vp_height, vp_width};
use std::{io::{self, ErrorKind, Write, stdout},
          sync::Arc,
          time::Duration};

/// Helper for the `controlled` process in [`readline_async`] [`PTY`] tests. This sets up
/// the standard event loop with:
/// 1. An [inactivity watchdog] (5s).
/// 2. Debounced state reporting.
/// 3. Immediate exit on [`CONTROL_C`] signal from the controller or on
///    [`ReadlineEvent::Eof`].
///
/// # Test Protocol (Request-Response Pattern)
///
/// This loop implements the "controlled" side of a **request-response protocol** used by
/// all [`readline_async`] [`PTY`] integration tests:
///
/// 1. **Controller sends input**: The `controller` sends bytes (text or control
///    sequences) via the [`PTY`] writer.
/// 2. **Controller blocks**: The `controller` blocks reading the `controlled` [`stdout`]
///    until it sees a state output prefixed with [`MSG_LINE_PREFIX`].
/// 3. **Controlled processes**: This loop reads the input, applies it to the
///    [`LineState`], and debounces the state reporting.
/// 4. **Controlled responds**: This loop outputs the final debounced line state, allowing
///    the `controller` to unblock.
/// 5. **Controller asserts**: The `controller` verifies the final state.
///
/// **Critical requirement**: The `controlled` process must output line state **only
/// once** after processing all available rapid input, not after every character.
/// Otherwise, the `controller` will read intermediate states (e.g., "Line: h, Cursor: 1"
/// instead of "Line: hello world, Cursor: 11") and fail its assertions. This is achieved
/// via [`DebouncedState`].
///
/// # Panics
/// Panics if it fails to flush [`stdout`].
///
/// [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
/// [`readline_async`]: crate::readline_async
/// [`ReadlineEvent::Eof`]: crate::ReadlineEvent::Eof
/// [`stdout`]: std::io::stdout
/// [inactivity watchdog]: crate::AsyncDebouncedDeadline
pub fn readline_async_controlled_loop(initial_text: &str, initial_cursor: SegIndex) {
    let mut line_state =
        LineState::new(initial_text.to_string(), vp_width(100) + vp_height(100));
    line_state.cursor_position = initial_cursor;

    let mut input_device = InputDevice::new();

    // Signal readiness
    println!("{MSG_CONTROLLED_READY}");
    stdout().flush().expect("Failed to flush");

    let mut inactivity_watchdog = AsyncDebouncedDeadline::new(Duration::from_secs(5));
    let mut debounced_state = DebouncedState::new(Duration::from_millis(10));
    let safe_output_terminal = Arc::new(StdMutex::new(StdoutMock::default()));
    let history = crate::History::new();
    let safe_history = Arc::new(StdMutex::new(history));

    let runtime = tokio::runtime::Runtime::new().expect("Failed to create Tokio runtime");
    runtime.block_on(async {
        loop {
            tokio::select! {
                // Inactivity watchdog
                () = inactivity_watchdog.sleep_until() => {
                    break;
                }

                // Debounced state reporting
                () = debounced_state.sleep_until(), if debounced_state.should_poll() => {
                    if let Some(result) = debounced_state.take() {
                        println!("{MSG_LINE_PREFIX}{result}");
                        stdout().flush().expect("Failed to flush stdout");
                    }
                }

                // Input event handling
                event_result = input_device.next() => {
                    match event_result {
                        Some(event) => {
                            // Reset inactivity watchdog on each event
                            inactivity_watchdog.reset();
                            println!("{GLYPH_CONTROLLED} PTY Controlled: Event: {event:?}");

                            // Exit on Ctrl+C signal from controller
                            if matches!(
                                &event,
                                crate::InputEvent::Keyboard(crate::KeyPress::WithModifiers {
                                    key: crate::Key::Character('c'),
                                    mask,
                                }) if mask.ctrl_key_state == KeyState::Pressed
                            ) {
                                println!(
                                    "{GLYPH_CONTROLLED} PTY Controlled: Ctrl+C received, exiting"
                                );
                                break;
                            }

                            // Apply event
                            let result = safe_output_terminal.write(|term| {
                                line_state.try_apply_event_and_render(&event, term, &safe_history)
                            });

                            match result {
                                Ok(None) => {
                                    debounced_state.set(format!(
                                        " {}, Cursor: {}",
                                        line_state.line,
                                        line_state.cursor_position
                                    ));
                                }
                                Ok(Some(readline_event)) => {
                                    println!("{GLYPH_CONTROLLED} PTY Controlled: ReadlineEvent: {readline_event:?}");
                                    // For EOF, print it and exit
                                    if matches!(readline_event, crate::ReadlineEvent::Eof) {
                                        println!("EOF");
                                        stdout().flush().expect("Failed to flush");
                                        break;
                                    }
                                }
                                Err(e) => {
                                    println!("{GLYPH_CONTROLLED} PTY Controlled: Error: {e:?}");
                                }
                            }
                        }
                        None => {
                            break;
                        }
                    }
                }
            }
        }
    });
}

/// How [`readline_async_controller_exit()`] should shut down the controlled process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlledExitMode {
    /// The controlled loop is still waiting for input. Send [`CONTROL_C`] to make it
    /// break out immediately instead of waiting for the inactivity watchdog, then drain
    /// and wait.
    SendCtrlC,

    /// The controlled process already exited (or is exiting) on its own — for example,
    /// after [`ReadlineEvent::Eof`]. Skip sending [`CONTROL_C`] (which would race with
    /// [`PTY`] closure and can return [`EIO`] on macOS) and directly drain and wait.
    ///
    /// [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
    /// [`ReadlineEvent::Eof`]: crate::ReadlineEvent::Eof
    AlreadyExiting,
}

/// Helper for the `controller` process cleanup in [`readline_async`] [`PTY`] tests.
///
/// Depending on `exit_mode`, this either sends [`CONTROL_C`] first
/// ([`ControlledExitMode::SendCtrlC`]) or skips straight to draining
/// ([`ControlledExitMode::AlreadyExiting`]), then drops the writer, drains the [`PTY`],
/// and asserts that the controlled process exited with an expected status code:
/// - [`ControlledExitMode::SendCtrlC`]: accepts `0` on all platforms, and additionally
///   accepts Windows `STATUS_CONTROL_C_EXIT` (`0xC000_013A`) on Windows [`ConPTY`] where
///   `conhost` may terminate the controlled process directly on [`CONTROL_C`].
/// - [`ControlledExitMode::AlreadyExiting`]: strictly requires `0` on all platforms.
///
/// In [`ControlledExitMode::SendCtrlC`], [`EIO`] / [`ErrorKind::BrokenPipe`] errors on
/// the [`CONTROL_C`] write or flush are treated as benign (the controlled process already
/// closed its [`PTY`] side), allowing [`drain_and_wait()`] and the exit-code assertion to
/// surface the real termination status instead of masking it behind a write error.
///
/// # Panics
/// Panics if sending or flushing [`CONTROL_C`] fails with an unexpected I/O error, or if
/// the controlled process exits with an unexpected status code for `exit_mode`.
///
/// [`ConPTY`]: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
/// [`drain_and_wait()`]: crate::PtyTestChild::drain_and_wait
/// [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
/// [`readline_async`]: crate::readline_async
pub fn readline_async_controller_exit(
    mut context: PtyTestContext,
    exit_mode: ControlledExitMode,
) {
    eprintln!("{GLYPH_CONTROLLER_CLEANUP} PTY Controller: Cleaning up...");
    match exit_mode {
        ControlledExitMode::SendCtrlC => {
            // Signal controlled process to exit immediately. Tolerate EIO/BrokenPipe
            // if the controlled process already exited so drain_and_wait() can surface
            // its actual exit status.
            match context.writer.write_all(&[CONTROL_C]) {
                Ok(()) => {
                    if let Err(e) = context.writer.flush()
                        && !is_pty_closed_error(&e)
                    {
                        panic!("Failed to flush Ctrl+C: {e}");
                    }
                }
                Err(e) if is_pty_closed_error(&e) => {
                    eprintln!(
                        "{GLYPH_CONTROLLER_CLEANUP} PTY Controller: Controlled process already closed PTY"
                    );
                }
                Err(e) => {
                    panic!("Failed to send Ctrl+C: {e}");
                }
            }
        }
        ControlledExitMode::AlreadyExiting => {
            eprintln!(
                "{GLYPH_CONTROLLER_CLEANUP} PTY Controller: Controlled process already exiting, skipping Ctrl+C"
            );
        }
    }
    drop(context.writer);
    let exit_code = context
        .child
        .drain_and_wait(context.buf_reader, context.pty_pair);
    assert!(
        is_expected_exit_code(exit_code, exit_mode),
        "Controlled process exited with unexpected status: {exit_code} (0x{exit_code:08X}) for mode {exit_mode:?}"
    );
    eprintln!("{GLYPH_SUCCESS} PTY Controller: Test passed!");
}

/// Returns `true` when `exit_code` is an expected termination status for `exit_mode`.
///
/// - [`ControlledExitMode::AlreadyExiting`]: strictly requires `0` on all platforms.
/// - [`ControlledExitMode::SendCtrlC`]: accepts `0` on all platforms, and additionally
///   accepts Windows `STATUS_CONTROL_C_EXIT` (`0xC000_013A`) on Windows [`ConPTY`] where
///   `conhost` may terminate the controlled process directly on [`CONTROL_C`].
///
/// [`ConPTY`]: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
fn is_expected_exit_code(exit_code: u32, exit_mode: ControlledExitMode) -> bool {
    #[cfg(target_os = "windows")]
    {
        match exit_mode {
            ControlledExitMode::AlreadyExiting => exit_code == 0,
            ControlledExitMode::SendCtrlC => {
                exit_code == 0 || exit_code == WINDOWS_STATUS_CONTROL_C_EXIT
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = exit_mode;
        exit_code == 0
    }
}

/// Returns `true` when an I/O error indicates the controlled side of the [`PTY`] has
/// already closed (`EIO` on Unix/macOS or `BrokenPipe` on Windows/Unix).
///
/// [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
fn is_pty_closed_error(err: &io::Error) -> bool {
    err.raw_os_error() == Some(EIO) || err.kind() == ErrorKind::BrokenPipe
}

/// Windows `STATUS_CONTROL_C_EXIT` (`0xC000_013A` = `3221225786`).
///
/// On Windows [`ConPTY`], writing [`CONTROL_C`] (`0x03`) to the controller pipe can cause
/// `conhost` to terminate the controlled process with `STATUS_CONTROL_C_EXIT` instead of
/// letting the controlled loop break and call [`std::process::exit(0)`].
///
/// [`ConPTY`]: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
/// [`std::process::exit(0)`]: std::process::exit
#[cfg(target_os = "windows")]
const WINDOWS_STATUS_CONTROL_C_EXIT: u32 = 0xC000_013A;
