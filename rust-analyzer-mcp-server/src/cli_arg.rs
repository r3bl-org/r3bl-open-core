// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Command-line argument parsing and configuration for the [`rust-analyzer`] MCP server.
//!
//! Provides the [`CLIArg`] structure for configuring the server workspace alongside the
//! shared [`LoggingCLIArgs`] and [`AnalyticsCLIArgs`] flags.
//!
//! [`rust-analyzer`]: https://rust-analyzer.github.io/

use clap::Parser;
use r3bl_cmdr::{AnalyticsCLIArgs, LoggingCLIArgs};
use std::path::{Component, PathBuf};

/// Model Context Protocol (MCP) server for [`rust-analyzer`].
///
/// Exposes semantic code navigation, AST symbol search, hover information, diagnostics,
/// formatting, and code actions over JSON-RPC [`stdio`] transport.
///
/// [`rust-analyzer`]: https://rust-analyzer.github.io/
/// [`stdio`]: std::io
#[derive(Parser, Debug, Clone, PartialEq, Eq)]
#[command(
    name = "rust-analyzer-mcp-server",
    version,
    about = "Model Context Protocol (MCP) server for rust-analyzer",
    long_about = None
)]
pub struct CLIArg {
    /// Workspace root directory path. Defaults to current directory if omitted.
    #[arg(value_name = "WORKSPACE_PATH", index = 1)]
    pub positional_workspace: Option<PathBuf>,

    /// Explicit workspace root directory path.
    #[arg(long = "workspace", value_name = "PATH")]
    pub workspace: Option<PathBuf>,

    #[command(flatten)]
    pub logging_args: LoggingCLIArgs,

    #[command(flatten)]
    pub analytics_args: AnalyticsCLIArgs,
}

impl CLIArg {
    /// Resolves the effective workspace root path.
    ///
    /// Priority order:
    /// 1. Explicit `--workspace` flag.
    /// 2. Positional `[WORKSPACE_PATH]` argument.
    /// 3. Current working directory fallback (`.`).
    #[must_use]
    pub fn resolve_workspace_path(&self) -> PathBuf {
        if let Some(ref path) = self.workspace {
            return path.clone();
        }
        if let Some(ref path) = self.positional_workspace {
            return path.clone();
        }
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from(Component::CurDir.as_os_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use r3bl_cmdr::assert_no_custom_short_flags;
    use r3bl_tui::log::WriterConfig;
    use tracing::level_filters::LevelFilter;

    #[test]
    fn verify_cli_schema() {
        let cmd = CLIArg::command();
        assert_no_custom_short_flags(&cmd);
        cmd.debug_assert();
    }

    #[test]
    fn test_default_cli_args() {
        let cli_arg = CLIArg::parse_from(["rust-analyzer-mcp-server"]);
        assert_eq!(cli_arg.positional_workspace, None);
        assert_eq!(cli_arg.workspace, None);
        assert!(!cli_arg.logging_args.enable_logging);
        assert_eq!(cli_arg.logging_args.maybe_log_file, None);
        assert!(!cli_arg.analytics_args.no_analytics);

        let config = cli_arg.logging_args.to_tracing_config();
        assert_eq!(config.get_level_filter(), LevelFilter::OFF);
        assert_eq!(config.get_writer_config(), WriterConfig::None);
    }

    #[test]
    fn test_positional_workspace() {
        let cli_arg =
            CLIArg::parse_from(["rust-analyzer-mcp-server", "/path/to/my/project"]);
        assert_eq!(
            cli_arg.positional_workspace,
            Some(PathBuf::from("/path/to/my/project"))
        );
        assert_eq!(
            cli_arg.resolve_workspace_path(),
            PathBuf::from("/path/to/my/project")
        );
    }

    #[test]
    fn test_named_workspace_flag() {
        let cli_arg = CLIArg::parse_from([
            "rust-analyzer-mcp-server",
            "--workspace",
            "/explicit/workspace",
        ]);
        assert_eq!(
            cli_arg.workspace,
            Some(PathBuf::from("/explicit/workspace"))
        );
        assert_eq!(
            cli_arg.resolve_workspace_path(),
            PathBuf::from("/explicit/workspace")
        );
    }

    #[test]
    fn test_logging_and_analytics_flags() {
        let res_without_enable_logging = CLIArg::try_parse_from([
            "rust-analyzer-mcp-server",
            "--log-file",
            "/tmp/custom_mcp_log",
        ]);
        assert!(
            res_without_enable_logging.is_err(),
            "`--log-file` without `--enable-logging` must fail in clap"
        );

        let cli_arg = CLIArg::parse_from([
            "rust-analyzer-mcp-server",
            "--enable-logging",
            "--log-file",
            "/tmp/custom_mcp_log",
            "--no-analytics",
        ]);
        assert!(cli_arg.logging_args.enable_logging);
        assert_eq!(
            cli_arg.logging_args.maybe_log_file.as_deref(),
            Some("/tmp/custom_mcp_log")
        );
        assert!(cli_arg.analytics_args.no_analytics);

        let config = cli_arg.logging_args.to_tracing_config();
        assert_eq!(config.get_level_filter(), LevelFilter::DEBUG);
        assert_eq!(
            config.get_writer_config(),
            WriterConfig::File("/tmp/custom_mcp_log".to_string())
        );
    }
}
