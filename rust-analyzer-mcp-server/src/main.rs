// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Binary entry point for the [`rust-analyzer`] Model Context Protocol (MCP) server.
//!
//! Exposes semantic code analysis, symbol navigation, diagnostics, and code actions from
//! [`rust-analyzer`] over the standard Model Context Protocol (MCP).
//!
//! [`rust-analyzer`]: https://rust-analyzer.github.io/

use clap::Parser;
use r3bl_cmdr::R3BL_OPEN_CORE_ISSUES_URL;
use r3bl_rust_analyzer_mcp_server::{CLIArg, RustAnalyzerMCPServer};
use r3bl_tui::{log::try_initialize_logging_global, report_unrecoverable_error};
use std::process::ExitCode;

fn main() -> ExitCode {
    // Parse command line arguments.
    let cli_arg = CLIArg::parse();

    // Initialize structured tracing writing to stderr or file based on CLI args.
    // Note: stdout is exclusively reserved for JSON-RPC MCP message transport.
    let tracing_config = cli_arg.to_tracing_config();
    let res_log_guard = try_initialize_logging_global(tracing_config);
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

    // Resolve workspace directory path.
    let workspace_path = cli_arg.resolve_workspace_path();

    // Create and run the MCP server over stdio.
    match RustAnalyzerMCPServer::try_start(workspace_path) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => report_unrecoverable_error(
            env!("CARGO_BIN_NAME"),
            Some(R3BL_OPEN_CORE_ISSUES_URL),
            error,
        ),
    }
}
