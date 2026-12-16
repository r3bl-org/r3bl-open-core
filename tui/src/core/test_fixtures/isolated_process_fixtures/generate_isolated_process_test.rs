// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Spawns the current test executable in an isolated child process. See
//! [`generate_isolated_process_test!`] and [`spawn_isolated_process_with`] for details.
//!
//! [`generate_isolated_process_test!`]: macro@crate::generate_isolated_process_test

use std::process::{Command, Output, Stdio};

/// Generates a test that spawns itself in an isolated process to avoid global state
/// contamination (environment variables, static variables, current working directory).
///
/// Use this macro for tests that need to modify global state that cannot be easily mocked
/// or localized (e.g., environment variables, [`std::env::set_current_dir`], or static
/// variables used by third-party libraries).
///
/// For **[`PTY`]-based integration tests**, use [`generate_pty_test!`] instead.
///
/// # When to Use This Macro vs [`generate_pty_test!`]
///
/// | Feature          | `generate_isolated_process_test!` | `generate_pty_test!`          |
/// | ---------------- | --------------------------------- | ----------------------------- |
/// | Isolation Type   | Standard process (no [`PTY`])     | [`PTY`]-based process         |
/// | Primary Purpose  | Global state (env/cwd/statics)    | Terminal UI & Event handling  |
/// | Async Support    | Use async variant                 | Native async support          |
/// | Windows Support  | Yes                               | Yes (via [`ConPTY`])          |
///
/// # Architecture
///
/// ```text
/// ┌──────────────────────────────────────────────────────────────┐
/// │ Test Function (entry point)                                  │
/// │  - Macro detects role via environment variable               │
/// │  - Routes to controller or controlled function               │
/// └────────────┬────────────────────────────────┬────────────────┘
///              │                                │
///     Controller Path                  Controlled Path
///              │                                │
/// ┌────────────▼───────────┐    ┌───────────────▼────────────────┐
/// │ Macro: Child Setup     │    │ Controlled Function            │
/// │ - Sets ENV_VAR         │    │ - Modifies global state        │
/// │ - Spawns self process  ├────► - Executes test logic          │
/// │ - Captures stdio       │    │ - Prints to stdout/stderr      │
/// └────────────┬───────────┘    └────────────▲─┬─────────────────┘
///              │                             │ │
/// ┌────────────▼──────────────────┐          │ │
/// │ Controller Function           │          │ │ Process I/O
/// │ - Receives child Output       │          │ │ stdin, stdout, stderr
/// │ - Verifies child exit status  │          │ │
/// │ - Asserts on captured output  ◄────────────┘
/// └───────────────────────────────┘
/// ```
///
/// # Arguments
/// - `test_name`: The name of the test function.
/// - `controller_fn`: A function that receives the [`std::process::Output`] from the
///   spawned process.
/// - `controlled_fn`: A function that runs the actual test logic in the isolated process.
/// - [`stdin`], [`stdout`], [`stderr`]: [`std::process::Stdio`] configurations for the
///   child.
///
/// # Example
/// ```no_run
/// # use r3bl_tui::generate_isolated_process_test;
/// generate_isolated_process_test!(
///     test_my_feature,
///     controller,
///     controlled,
///     std::process::Stdio::null(),
///     std::process::Stdio::piped(),
///     std::process::Stdio::piped()
/// );
///
/// fn controller(output: std::process::Output) {
///     assert!(output.status.success());
///     let stdout = String::from_utf8_lossy(&output.stdout);
///     assert!(stdout.contains("Hello from child"));
/// }
///
/// fn controlled() {
///     println!("Hello from child");
/// }
/// ```
///
/// [`ConPTY`]:
///     https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
/// [`generate_pty_test!`]: crate::generate_pty_test
/// [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
/// [`stderr`]: std::io::stderr
/// [`stdin`]: std::io::stdin
/// [`stdout`]: std::io::stdout
#[macro_export]
macro_rules! generate_isolated_process_test {
    (
        $(#[$meta:meta])*
        $test_name:ident,
        $controller_fn:ident,
        $controlled_fn:ident,
        $stdin:expr, $stdout:expr, $stderr:expr
    ) => {
        $(#[$meta])*
        #[test]
        fn $test_name() {
            if $crate::is_isolated_process() {
                let _unused = $controlled_fn();
                std::process::exit(0);
            }

            let output = $crate::spawn_isolated_process(
                stringify!($test_name), $stdin, $stdout, $stderr,
            );
            $controller_fn(output);
        }
    };
}

/// Generates an asynchronous test that spawns itself in an isolated process to avoid
/// global state contamination (environment variables, static variables, current working
/// directory).
///
/// This is the asynchronous version (using [`tokio`]). For synchronous tests, use
/// [`generate_isolated_process_test!`] instead.
///
/// # Architecture
///
/// The architecture is identical to [`generate_isolated_process_test!`], but using
/// `async`/`.await` and `#[tokio::test]`.
///
/// # Arguments
/// - `test_name`: The name of the test function.
/// - `controller_fn`: A function that receives the [`std::process::Output`] from the
///   spawned process. This is always sync (it just inspects the child's output).
/// - `controlled_fn`: An `async` function that runs the actual test logic in the isolated
///   process.
/// - [`stdin`], [`stdout`], [`stderr`]: [`std::process::Stdio`] configurations for the
///   child.
///
/// # Example
/// ```no_run
/// # use r3bl_tui::generate_async_isolated_process_test;
/// generate_async_isolated_process_test!(
///     test_my_async_feature,
///     controller,
///     controlled,
///     std::process::Stdio::null(),
///     std::process::Stdio::piped(),
///     std::process::Stdio::piped()
/// );
///
/// fn controller(output: std::process::Output) {
///     assert!(output.status.success());
/// }
///
/// async fn controlled() {
///     // Run async logic here
/// }
/// ```
///
/// [`generate_isolated_process_test!`]: macro@crate::generate_isolated_process_test
/// [`stderr`]: std::io::stderr
/// [`stdin`]: std::io::stdin
/// [`stdout`]: std::io::stdout
/// [`tokio`]: tokio
#[macro_export]
macro_rules! generate_async_isolated_process_test {
    (
        $(#[$meta:meta])*
        $test_name:ident,
        $controller_fn:ident, $controlled_fn:ident,
        $stdin:expr, $stdout:expr, $stderr:expr
    ) => {
        $(#[$meta])*
        #[tokio::test]
        async fn $test_name() {
            if $crate::is_isolated_process() {
                let _unused = $controlled_fn().await;
                std::process::exit(0);
            }

            let output = $crate::spawn_isolated_process(
                stringify!($test_name), $stdin, $stdout, $stderr,
            );
            $controller_fn(output);
        }
    };
}

/// Environment variable used to signal that the current process is the controlled
/// (isolated) child. The controller sets this before spawning; the controlled checks it
/// on entry via [`is_isolated_process`].
pub const ENV_VAR_KEY_ISOLATED_PROCESS: &str = "R3BL_ISOLATED_PROCESS";

/// Returns `true` when the current process is the controlled (isolated) child spawned by
/// [`spawn_isolated_process`] or [`spawn_isolated_process_with`] (indicated by
/// [`ENV_VAR_KEY_ISOLATED_PROCESS`] being set).
#[must_use]
pub fn is_isolated_process() -> bool {
    std::env::var(ENV_VAR_KEY_ISOLATED_PROCESS).is_ok()
}

/// Spawns the current test executable in an isolated child process and returns its
/// [`Output`].
///
/// This is the controller-side logic shared by both [`generate_isolated_process_test!`]
/// and [`generate_async_isolated_process_test!`]. It delegates to
/// [`spawn_isolated_process_with`] to configure [`stdin`], [`stdout`], and [`stderr`].
///
/// # Panics
///
/// Panics if the child process cannot be spawned.
///
/// [`generate_async_isolated_process_test!`]: crate::generate_async_isolated_process_test
/// [`generate_isolated_process_test!`]: macro@crate::generate_isolated_process_test
/// [`Output`]: std::process::Output
/// [`stderr`]: std::io::stderr
/// [`stdin`]: std::io::stdin
/// [`stdout`]: std::io::stdout
#[must_use]
pub fn spawn_isolated_process(
    test_name: &str,
    stdin: Stdio,
    stdout: Stdio,
    stderr: Stdio,
) -> Output {
    spawn_isolated_process_with(test_name, |cmd| {
        cmd.stdin(stdin).stdout(stdout).stderr(stderr);
    })
}

/// Spawns the current test executable in an isolated child process with custom
/// [`Command`] configuration and returns its [`Output`].
///
/// Use this directly when a test needs custom flags (`--exact`), [`Stdio`], or
/// environment setup beyond [`generate_isolated_process_test!`]. This function suppresses
/// Windows crash dialogs via [`suppress_wer_dialogs()`], builds a [`Command`] targeting
/// [`std::env::current_exe()`] (with Windows `CREATE_NO_WINDOW`), runs `configure_cmd`,
/// then appends runner invariants (`--test-threads 1 --nocapture`,
/// [`ENV_VAR_KEY_ISOLATED_PROCESS`]`=1`, `RUST_BACKTRACE=1`, and `test_filter`) before
/// returning the captured [`Output`].
///
/// # Fork-Bomb Prevention
///
/// Isolated tests re-run the same test binary (`Controller -> Controlled`), so this
/// helper enforces two failsafes:
///
/// - **Sentinel stamped last:** Sets [`ENV_VAR_KEY_ISOLATED_PROCESS`]`=1` and
///   `RUST_BACKTRACE=1` **after** `configure_cmd`, so callers using
///   [`Command::env_clear`] (e.g., [`HermeticExecContext::apply_env_to_std_command`])
///   cannot wipe them.
/// - **No nested spawns:** Panics immediately if [`is_isolated_process()`] is already
///   `true`, catching callers that forget `return` inside `if is_isolated_process()`.
///
/// # Panics
///
/// Panics if called from inside an isolated child ([`is_isolated_process()`] is `true`),
/// or if the child process cannot be spawned.
///
/// [`Command::env_clear`]: std::process::Command::env_clear
/// [`Command`]: std::process::Command
/// [`generate_isolated_process_test!`]: macro@crate::generate_isolated_process_test
/// [`HermeticExecContext::apply_env_to_std_command`]:
///     crate::HermeticExecContext::apply_env_to_std_command
/// [`is_isolated_process()`]: crate::is_isolated_process
/// [`Output`]: std::process::Output
/// [`Stdio`]: std::process::Stdio
/// [`suppress_wer_dialogs()`]: crate::suppress_wer_dialogs
#[must_use]
pub fn spawn_isolated_process_with(
    test_filter: &str,
    configure_cmd: impl FnOnce(&mut Command),
) -> Output {
    // Failsafe against fork-bombs if a caller test forgets `if is_isolated_process()`
    // or forgets to `return` after running its controlled child logic.
    assert!(
        !is_isolated_process(),
        "Cannot spawn an isolated test process from inside an isolated child \
         ({ENV_VAR_KEY_ISOLATED_PROCESS} is already set). Did the test forget \
         an early `return` after `if is_isolated_process()`?"
    );

    suppress_wer_dialogs();

    let mut cmd = new_isolated_test_command();

    // Let the caller customize CLI flags (e.g., `--exact`), stdio, cwd, or environment
    // (including `Command::env_clear`) first.
    configure_cmd(&mut cmd);

    // Apply all runner invariants AFTER `configure_cmd` so callers cannot override
    // `libtest` flags or wipe the recursion sentinel / backtrace env vars via
    // `Command::env_clear` (e.g., `HermeticExecContext::apply_env_to_std_command`).
    cmd.args(["--test-threads", "1", "--nocapture"])
        .env(ENV_VAR_KEY_ISOLATED_PROCESS, "1")
        .env("RUST_BACKTRACE", "1")
        .arg(test_filter);

    cmd.output().expect("Failed to spawn child process")
}

/// Creates a [`Command`] targeting the current test executable for
/// [`spawn_isolated_process_with`].
///
/// On Windows, this function sets [`CREATE_NO_WINDOW`] to prevent console window
/// flashing during child process spawns. This helper is kept private so external callers
/// always go through [`spawn_isolated_process_with`] and inherit its fork-bomb
/// failsafes.
///
/// # Panics
///
/// Panics if [`std::env::current_exe()`] fails to determine the test binary path.
///
/// [`CREATE_NO_WINDOW`]:
///     https://learn.microsoft.com/en-us/windows/win32/procthread/process-creation-flags
#[must_use]
fn new_isolated_test_command() -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(std::env::current_exe().expect("current_exe"));

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Suppresses creation of a new visible console window on the desktop
        // when running isolated test subprocesses.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    cmd
}

/// Suppresses Windows Error Reporting (WER) dialog boxes in the current process.
///
/// Call this at the top of any test function that spawns child processes to prevent WER
/// crash/error dialogs from blocking test execution. Child processes inherit the error
/// mode, so calling this once in the parent covers all descendants.
///
/// This is a no-op on non-Windows platforms.
///
/// # Known limitation
///
/// When running `cargo test` over [`SSH`] on Windows, one `cmd.exe` "application error"
/// dialog may still appear per test run. This is caused by the test harness process
/// itself (which is spawned by the [`SSH`] shell, not by our code) and cannot be
/// suppressed from within test code. It is cosmetic and does not affect test results.
/// To suppress it system-wide, set this registry key:
///
/// ```text
/// reg add "HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting" /v DontShowUI /t REG_DWORD /d 1 /f
/// ```
///
/// [`SSH`]: https://en.wikipedia.org/wiki/Secure_Shell
pub fn suppress_wer_dialogs() {
    #[cfg(windows)]
    {
        // SEM_FAILCRITICALERRORS (0x0001): Don't show critical error message boxes.
        // SEM_NOGPFAULTERRORBOX (0x0002): Don't show GP fault error box (WER).
        const SEM_FAILCRITICALERRORS: u32 = 0x0001;
        const SEM_NOGPFAULTERRORBOX: u32 = 0x0002;
        unsafe extern "system" {
            fn SetErrorMode(mode: u32) -> u32;
        }
        unsafe {
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENV_CLEAR_FILTER: &str = "core::test_fixtures::isolated_process_fixtures::generate_isolated_process_test::tests::test_spawn_isolated_process_with_survives_env_clear";
    const NESTED_SPAWN_FILTER: &str = "core::test_fixtures::isolated_process_fixtures::generate_isolated_process_test::tests::test_spawn_isolated_process_with_panics_on_nested_spawn";

    #[test]
    fn test_spawn_isolated_process_with_survives_env_clear() {
        if is_isolated_process() {
            assert_eq!(
                std::env::var(ENV_VAR_KEY_ISOLATED_PROCESS).as_deref(),
                Ok("1")
            );
            assert_eq!(std::env::var("RUST_BACKTRACE").as_deref(), Ok("1"));
            return;
        }

        let output = spawn_isolated_process_with(ENV_CLEAR_FILTER, |cmd| {
            cmd.arg("--exact").env_clear();
        });

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "Controlled process after env_clear() failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
            output.status,
        );
    }

    #[test]
    fn test_spawn_isolated_process_with_panics_on_nested_spawn() {
        if is_isolated_process() {
            let res = std::panic::catch_unwind(|| {
                let _unused = spawn_isolated_process_with(NESTED_SPAWN_FILTER, |_| {});
            });
            assert!(
                res.is_err(),
                "Expected recursion guard panic when calling spawn_isolated_process_with inside an isolated child"
            );
            return;
        }

        let output = spawn_isolated_process_with(NESTED_SPAWN_FILTER, |cmd| {
            cmd.arg("--exact");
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
