// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{PtyCommand, PtyPair, PtyTestChild, vp_height, vp_width};

/// Creates a [`PTY`] pair and spawns the current test binary as a controlled process.
///
/// Use this function for **multi-backend comparison tests** that need to run the same
/// controlled code with different backends and compare results. For **single-feature
/// [`PTY`] tests** that test one specific behavior, use [`generate_pty_test!`] instead.
///
/// # When to Use This Function vs [`generate_pty_test!`]
///
/// | Scenario                                          | Use                         |
/// | ------------------------------------------------- | --------------------------- |
/// | Testing a single feature in a [`PTY`] environment | [`generate_pty_test!`]      |
/// | Comparing two backends produce identical results  | [`spawn_controlled_in_pty`] |
/// | One test function, one controlled process         | [`generate_pty_test!`]      |
/// | One test function, multiple controlled processes  | [`spawn_controlled_in_pty`] |
///
/// # Use Case
///
/// Backend compatibility tests need to:
/// 1. Run a test with backend A, capture results
/// 2. Run the same test with backend B, capture results
/// 3. Compare the results
///
/// This helper handles steps 1 and 2's [`PTY`] setup, returning the `PtyPair` so you can
/// call it multiple times (once per backend) within a single test function.
///
/// # Relationship to [`generate_pty_test!`]
///
/// | Aspect   | [`generate_pty_test!`]       | [`spawn_controlled_in_pty`]    |
/// | -------- | ---------------------------- | ------------------------------ |
/// | Purpose  | Single-feature [`PTY`] tests | Multi-backend comparison tests |
/// | Creates  | Full test function           | Just [`PTY`] + spawns process  |
/// | Returns  | Nothing (test passes/fails)  | `PtyPair` for controller use   |
///
/// # Arguments
///
/// * `backend` - Backend identifier (e.g., `"direct_to_ansi"`, `"crossterm"`), set as the
///   env var value
/// * `env_var` - Environment variable name used to signal controlled mode and backend
///   selection
/// * `test_name` - Name of the test function to invoke in the subprocess
/// * `rows` - [`PTY`] height in rows
/// * `cols` - [`PTY`] width in columns
///
/// # Returns
///
/// A tuple containing `backend` name, the owned [`PtyPair`], and the owned
/// [`PtyTestChild`]. Ownership of the child handle is returned so that the caller can
/// ensure the process remains alive for the duration of the test.
///
/// # Fork-Bomb Prevention
///
/// Controlled [`PTY`] tests re-run the same test binary (`Controller -> Controlled`).
/// This helper panics immediately if `env_var` is already set in the current process
/// environment, catching callers that forget `if std::env::var(env_var).is_ok()` or
/// forget an early `return` / [`std::process::exit`] after running their controlled
/// branch (which would otherwise fork-bomb and exhaust OS [`PTY`]s such as `/dev/ptmx`).
///
/// # Panics
///
/// Panics if called from inside a controlled process (`env_var` is already set), or if
/// [`PTY`] creation or process spawning fails.
///
/// # Note on Child Process
///
/// The spawned child process handle MUST be held by the caller for the duration of the
/// test. If dropped, the OS may terminate the child process prematurely, leading to
/// unexpected [`EOF`] or [`EIO`] errors.
///
/// For complete implementations using this helper, see:
/// - [`backend_compat_output_test`] - Output backend comparison using **snapshot
///   testing** (captures rendered terminal state via [`OfsBuf`]).
/// - [`backend_compat_input_test`] - Input backend comparison (compares parsed
///   [`InputEvent`]s).
///
/// [`backend_compat_input_test`]:
///     mod@crate::core::terminal_io::backend_compat_tests::backend_compat_input_test
/// [`backend_compat_output_test`]:
///     mod@crate::core::terminal_io::backend_compat_tests::backend_compat_output_test
/// [`EIO`]: https://manpages.debian.org/errno.3
/// [`EOF`]: https://en.wikipedia.org/wiki/End-of-file
/// [`generate_pty_test!`]: crate::generate_pty_test
/// [`InputEvent`]: crate::InputEvent
/// [`OfsBuf`]: crate::tui::OfsBuf
/// [`PTY`]: crate::PtyPair#pty-primer
#[must_use]
pub fn spawn_controlled_in_pty<'a>(
    backend: &'a str,
    env_var: &'a str,
    test_name: &'a str,
    rows: u16,
    cols: u16,
) -> (
    /* backend */ &'a str,
    /* return ownership of */ PtyPair,
    /* return ownership of */ PtyTestChild,
) {
    // Failsafe against fork-bombs (which would also exhaust OS PTYs such as `/dev/ptmx`)
    // if a caller test forgets `if std::env::var(env_var).is_ok()` or forgets an early
    // `return` / `std::process::exit(0)` after running its controlled child logic.
    assert!(
        std::env::var(env_var).is_err(),
        "Cannot spawn a controlled PTY test process from inside a controlled child \
         ({env_var} is already set). Did the test forget an early `return` or \
         `std::process::exit(0)` after checking `{env_var}`?"
    );

    // Spawn controlled process and close the controlled side automatically, preventing
    // deadlocks from a leaked parent fd.
    let test_binary = std::env::current_exe().expect("Failed to get current executable");
    let mut cmd = PtyCommand::new(&test_binary);
    cmd.env(env_var, backend);
    cmd.args(["--test-threads", "1", "--nocapture", test_name]);

    let (pty_pair, child) =
        PtyPair::try_open_and_spawn(vp_width(cols) + vp_height(rows), cmd)
            .expect("Failed to spawn controlled process");

    (backend, pty_pair, PtyTestChild::new(child))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{is_isolated_process, spawn_isolated_process_with};

    const NESTED_PTY_ENV_VAR: &str = "R3BL_PTY_NESTED_SPAWN_TEST_CONTROLLED";
    const NESTED_SPAWN_FILTER: &str = "core::test_fixtures::pty_test_fixtures::spawn_controlled_in_pty::tests::test_spawn_controlled_in_pty_panics_on_nested_spawn";

    #[test]
    fn test_spawn_controlled_in_pty_panics_on_nested_spawn() {
        if is_isolated_process() {
            let res = std::panic::catch_unwind(|| {
                let _unused = spawn_controlled_in_pty(
                    "test_backend",
                    NESTED_PTY_ENV_VAR,
                    NESTED_SPAWN_FILTER,
                    24,
                    80,
                );
            });
            assert!(
                res.is_err(),
                "Expected recursion guard panic when calling spawn_controlled_in_pty inside a controlled child"
            );
            return;
        }

        let output = spawn_isolated_process_with(NESTED_SPAWN_FILTER, |cmd| {
            cmd.arg("--exact").env(NESTED_PTY_ENV_VAR, "test_backend");
        });

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "Nested-spawn recursion guard test failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
            output.status,
        );
    }
}
