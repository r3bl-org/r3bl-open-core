// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Binary entry point for the [`rust-analyzer`] Model Context Protocol (MCP) server.
//!
//! Exposes semantic code analysis, symbol navigation, diagnostics, and code actions from
//! [`rust-analyzer`] over the standard Model Context Protocol (MCP).
//!
//! [`rust-analyzer`]: https://rust-analyzer.github.io/

use clap::Parser;
use r3bl_cmdr::{R3BL_OPEN_CORE_ISSUES_URL, report_analytics};
use r3bl_rust_analyzer_mcp_server::{CLIArg, RustAnalyzerMCPServer};
use r3bl_tui::{log::try_initialize_logging_global, report_unrecoverable_error};
use std::process::ExitCode;

fn main() -> ExitCode {
    // Parse command line arguments.
    let cli_arg = CLIArg::parse();

    // Start logging. Note: stdout and stdin are exclusively reserved for JSON-RPC MCP
    // transport; file-only tracing keeps stdio uncorrupted.
    let res_log_guard =
        try_initialize_logging_global(cli_arg.logging_args.to_tracing_config());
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
    if cli_arg.analytics_args.no_analytics {
        report_analytics::disable();
    }

    // Resolve workspace directory path.
    let workspace_path = cli_arg.resolve_workspace_path();

    // Create and run the MCP server over stdio.
    let exit_code = match RustAnalyzerMCPServer::try_start(workspace_path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_unrecoverable_error(
            env!("CARGO_BIN_NAME"),
            Some(R3BL_OPEN_CORE_ISSUES_URL),
            error,
        ),
    };

    // % is Display, ? is Debug.
    tracing::debug!(message = "Stop logging...");

    exit_code
}
