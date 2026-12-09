// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::PtySessionBuilder;

/// Expected output of [`arithmetic_probe_cmd()`] (`111111 + 222222`).
///
/// Using an evaluated expression ensures [`PTY`] input echo (which mirrors typed
/// keystrokes verbatim before execution) cannot false-trigger assertions, and 6 digits
/// avoid colliding with [`ConPTY`] escape sequences (such as `ESC [ ? 9001 h` or
/// `ESC [ ? 1004 h`) or OS version banners.
///
/// [`ConPTY`]: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
/// [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
pub const ARITHMETIC_PROBE_EXPECTED: &str = "333333";

/// Returns a shell command for [`sh()`] that evaluates `111111 + 222222` and prints
/// [`ARITHMETIC_PROBE_EXPECTED`].
pub const fn arithmetic_probe_cmd() -> &'static str {
    #[cfg(unix)]
    {
        "echo $((111111 + 222222))"
    }
    #[cfg(windows)]
    {
        "set /a 111111+222222"
    }
}

/// Returns [`arithmetic_probe_cmd()`] with the platform line ending (`\n` on Unix,
/// `\r\n` on Windows [`ConPTY`]), for tests exercising raw [`PtyInputEvent::Write`] where
/// the shell should remain running afterwards.
///
/// [`ConPTY`]: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
/// [`PtyInputEvent::Write`]: crate::PtyInputEvent::Write
pub fn arithmetic_probe_bytes() -> Vec<u8> {
    #[cfg(unix)]
    {
        format!("{}\n", arithmetic_probe_cmd()).into_bytes()
    }
    #[cfg(windows)]
    {
        format!("{}\r\n", arithmetic_probe_cmd()).into_bytes()
    }
}

/// Returns [`arithmetic_probe_cmd()`] chained with `exit` and the platform line ending
/// (`&& exit\n` on Unix, `& exit\r\n` on Windows [`ConPTY`]).
///
/// Interactive shells (`cmd.exe` on Windows, `dash` on Linux) do not reliably exit on
/// [`PtyInputEvent::Close`] alone, so tests expecting a clean exit chain `exit` after
/// the probe and let the orchestrator tear down the writer thread automatically.
///
/// [`ConPTY`]: https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
/// [`PtyInputEvent::Close`]: crate::PtyInputEvent::Close
pub fn arithmetic_probe_and_exit_bytes() -> Vec<u8> {
    #[cfg(unix)]
    {
        format!("{} && exit\n", arithmetic_probe_cmd()).into_bytes()
    }
    #[cfg(windows)]
    {
        format!("{} & exit\r\n", arithmetic_probe_cmd()).into_bytes()
    }
}

/// Returns a [`PtySessionBuilder`] configured for a cross-platform [`sleep`] command
/// that sleeps for the specified number of seconds.
///
/// [`sleep`]: https://en.wikipedia.org/wiki/Sleep_(Unix)
pub fn sleep(seconds: u64) -> PtySessionBuilder {
    #[cfg(unix)]
    {
        PtySessionBuilder::new("sleep").cli_arg(seconds.to_string())
    }
    #[cfg(windows)]
    {
        // `timeout.exe` fails in non-interactive or redirected console environments
        // ("ERROR: Input redirection is not supported, exiting the process
        // immediately."). Using PowerShell with `Start-Sleep` avoids this
        // restriction.
        let ps_cmd = format!("Start-Sleep -Seconds {seconds}");
        PtySessionBuilder::new("powershell.exe").cli_args([
            "-NoProfile",
            "-Command",
            &ps_cmd,
        ])
    }
}

/// Returns a [`PtySessionBuilder`] configured for a cross-platform shell ([`sh`] or
/// [`cmd`]).
///
/// [`cmd`]: https://en.wikipedia.org/wiki/Command_Prompt
/// [`sh`]: https://en.wikipedia.org/wiki/Bourne_shell
pub fn sh() -> PtySessionBuilder {
    #[cfg(unix)]
    {
        PtySessionBuilder::new("sh")
    }
    #[cfg(windows)]
    {
        PtySessionBuilder::new("cmd.exe")
    }
}

/// Returns a [`PtySessionBuilder`] configured to emit the given [`OSC`] sequence to
/// [`stdout`].
///
/// [`OSC`]: crate::OscSequence
/// [`stdout`]: std::io::stdout
pub fn printf(osc_sequence: &str) -> PtySessionBuilder {
    #[cfg(unix)]
    {
        PtySessionBuilder::new("printf").cli_arg(osc_sequence)
    }
    #[cfg(windows)]
    {
        // On Windows, use PowerShell to emit ESC sequences.
        use crate::ESC_STR;
        let ps_cmd = format!(
            "Write-Host -NoNewline \"{}\"",
            osc_sequence.replace(ESC_STR, "$([char]27)")
        );
        PtySessionBuilder::new("powershell.exe").cli_args([
            "-NoProfile",
            "-Command",
            &ps_cmd,
        ])
    }
}
