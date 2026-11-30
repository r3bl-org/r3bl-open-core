// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! `env-source`: Fast cross-platform environment loader CLI in native Rust.
//!
//! A high-performance CLI binary for evaluating shell scripts by running an isolated
//! shell, capturing environment mutations, and emitting formatted deltas to [`stdout`].
//! Works across Linux, macOS, and Windows.
//!
//! For architecture details, shell execution lifecycle, and the underlying library API,
//! see [`try_env_source`].
//!
//! # Usage Examples
//!
//! ## Unix (Linux and macOS)
//!
//! ```bash
//! # Source a script into Fish shell:
//! env-source --input-file ~/.profile --output-format fish | source
//!
//! # Emit JSON:
//! env-source --input-file ~/.profile --output-format json
//!
//! # Emit Dotenv:
//! env-source --input-file ~/.profile --output-format dotenv > .env
//! ```
//!
//! ## Windows
//!
//! ```powershell
//! # Source a batch file into PowerShell:
//! env-source --input-file setenv.bat --output-format powershell | Invoke-Expression
//!
//! # Emit JSON:
//! env-source --input-file setenv.bat --output-format json
//!
//! # Emit Dotenv:
//! env-source --input-file setenv.bat --output-format dotenv > .env
//! ```
//!
//! [`stdout`]: std::io::stdout
//! [`try_env_source`]: r3bl_tui::try_env_source

use clap::Parser;
use miette::IntoDiagnostic;
use r3bl_cmdr::{R3BL_OPEN_CORE_ISSUES_URL, env_source::CLIArg, report_analytics};
use r3bl_tui::{BaseEnv, OutputFormat, log::try_initialize_logging_global, ok,
               report_unrecoverable_error, run_in_main_with_safe_stack, try_env_source};
use std::{io::{Write, stdout},
          path::PathBuf,
          process::ExitCode};

fn main() -> ExitCode { run_in_main_with_safe_stack!(sync => main_impl()) }

fn main_impl() -> ExitCode {
    let cli_arg = CLIArg::parse();

    // Start logging.
    let res_log_guard = try_initialize_logging_global(
        cli_arg.logging_and_analytics_args.to_tracing_config(),
    );
    let _log_guard = match res_log_guard {
        Ok(guard) => guard,
        Err(error) => {
            return report_unrecoverable_error(
                env!("CARGO_BIN_NAME"),
                Some(R3BL_OPEN_CORE_ISSUES_URL),
                error,
            );
        }
    };
    // % is Display, ? is Debug.
    tracing::debug!(message = "Start logging...", cli_arg = ?cli_arg);

    // Check analytics reporting.
    if cli_arg.logging_and_analytics_args.no_analytics {
        report_analytics::disable();
    }

    let exit_code = match try_run(cli_arg.input_file, cli_arg.output_format) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_unrecoverable_error(
            env!("CARGO_BIN_NAME"),
            Some(R3BL_OPEN_CORE_ISSUES_URL),
            error,
        ),
    };

    tracing::debug!(message = "Stop logging...");

    exit_code
}

fn try_run(input_file: PathBuf, output_format: OutputFormat) -> miette::Result<()> {
    let output = try_env_source(input_file, output_format, BaseEnv::Inherit)?;

    stdout()
        .lock()
        .write_all(output.as_bytes())
        .into_diagnostic()?;

    ok!()
}
