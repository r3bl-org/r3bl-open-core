// Copyright (c) 2025-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use clap::Args;
use const_format::formatcp;
use r3bl_tui::log::{DEFAULT_LOG_FILE_NAME, TracingConfig, WriterConfig};
use tracing_core::LevelFilter;

/// Global logging and analytics CLI flags shared across interactive `r3bl-cmdr` binaries
/// (`edi`, `giti`).
#[derive(Debug, Args)]
pub struct LoggingAndAnalyticsCLIArgs {
    #[arg(
        global = true,
        long,
        short = 'l',
        help = formatcp!(
            "Log app output to a file (defaults to `{DEFAULT_LOG_FILE_NAME}`) for debugging."
        )
    )]
    pub enable_logging: bool,

    #[arg(
        global = true,
        long = "log-file",
        value_name = "PATH",
        requires = "enable_logging",
        help = formatcp!(
            "Override the log file path (requires `--enable-logging`; defaults to `{DEFAULT_LOG_FILE_NAME}`)."
        )
    )]
    pub maybe_log_file: Option<String>,

    #[arg(
        global = true,
        long,
        short = 'n',
        help = "Disable anonymous data collection for analytics to improve the product; this data does not include IP addresses, or any other private user data, like user, branch, or repo names"
    )]
    pub no_analytics: bool,
}

impl LoggingAndAnalyticsCLIArgs {
    /// Converts `--enable-logging` and `--log-file` into a [`TracingConfig`].
    ///
    /// Returns [`LevelFilter::OFF`] with [`WriterConfig::None`] when `--enable-logging`
    /// is not set. When `--enable-logging` is set, returns [`LevelFilter::DEBUG`]
    /// targeting `--log-file` if provided, or [`DEFAULT_LOG_FILE_NAME`] otherwise.
    #[must_use]
    pub fn to_tracing_config(&self) -> TracingConfig {
        if !self.enable_logging {
            return TracingConfig {
                level_filter: LevelFilter::OFF,
                writer_config: WriterConfig::None,
            };
        }

        let log_file_path = self
            .maybe_log_file
            .clone()
            .unwrap_or_else(|| DEFAULT_LOG_FILE_NAME.to_string());

        TracingConfig {
            level_filter: LevelFilter::DEBUG,
            writer_config: WriterConfig::File(log_file_path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{edi::clap_config::CLIArg as EdiCLIArg, giti::CLIArg as GitiCLIArg};
    use clap::Parser;

    #[test]
    fn test_to_tracing_config_all_combinations() {
        let disabled = LoggingAndAnalyticsCLIArgs {
            enable_logging: false,
            maybe_log_file: None,
            no_analytics: false,
        };
        let config = disabled.to_tracing_config();
        assert_eq!(config.get_level_filter(), LevelFilter::OFF);
        assert_eq!(config.get_writer_config(), WriterConfig::None);

        let disabled_with_path = LoggingAndAnalyticsCLIArgs {
            enable_logging: false,
            maybe_log_file: Some("/tmp/ignored.log".to_string()),
            no_analytics: false,
        };
        let config = disabled_with_path.to_tracing_config();
        assert_eq!(config.get_level_filter(), LevelFilter::OFF);
        assert_eq!(config.get_writer_config(), WriterConfig::None);

        let enabled_default = LoggingAndAnalyticsCLIArgs {
            enable_logging: true,
            maybe_log_file: None,
            no_analytics: false,
        };
        let config = enabled_default.to_tracing_config();
        assert_eq!(config.get_level_filter(), LevelFilter::DEBUG);
        assert_eq!(
            config.get_writer_config(),
            WriterConfig::File(DEFAULT_LOG_FILE_NAME.to_string())
        );

        let enabled_custom = LoggingAndAnalyticsCLIArgs {
            enable_logging: true,
            maybe_log_file: Some("/tmp/custom.log".to_string()),
            no_analytics: false,
        };
        let config = enabled_custom.to_tracing_config();
        assert_eq!(config.get_level_filter(), LevelFilter::DEBUG);
        assert_eq!(
            config.get_writer_config(),
            WriterConfig::File("/tmp/custom.log".to_string())
        );
    }

    #[test]
    fn test_log_file_requires_enable_logging_in_edi() {
        let res_without_l =
            EdiCLIArg::try_parse_from(["edi", "--log-file", "/tmp/a.log"]);
        assert!(
            res_without_l.is_err(),
            "`--log-file` without `-l` must fail in clap"
        );

        let parsed = EdiCLIArg::try_parse_from([
            "edi",
            "-l",
            "--log-file",
            "/tmp/a.log",
            "README.md",
        ])
        .expect("`-l --log-file` should parse in edi");
        assert!(parsed.logging_and_analytics_args.enable_logging);
        assert_eq!(
            parsed.logging_and_analytics_args.maybe_log_file.as_deref(),
            Some("/tmp/a.log")
        );
        assert_eq!(parsed.file_paths, vec!["README.md"]);
    }

    #[test]
    fn test_log_file_global_and_requires_enable_logging_in_giti() {
        let res_without_l =
            GitiCLIArg::try_parse_from(["giti", "branch", "--log-file", "/tmp/a.log"]);
        assert!(
            res_without_l.is_err(),
            "`--log-file` without `-l` must fail in giti"
        );

        let parsed_before = GitiCLIArg::try_parse_from([
            "giti",
            "-l",
            "--log-file",
            "/tmp/a.log",
            "branch",
        ])
        .expect("global `-l --log-file` before subcommand should parse");
        assert!(parsed_before.logging_and_analytics_args.enable_logging);
        assert_eq!(
            parsed_before
                .logging_and_analytics_args
                .maybe_log_file
                .as_deref(),
            Some("/tmp/a.log")
        );

        let parsed_after = GitiCLIArg::try_parse_from([
            "giti",
            "branch",
            "-l",
            "--log-file",
            "/tmp/b.log",
        ])
        .expect("global `-l --log-file` after subcommand should parse");
        assert!(parsed_after.logging_and_analytics_args.enable_logging);
        assert_eq!(
            parsed_after
                .logging_and_analytics_args
                .maybe_log_file
                .as_deref(),
            Some("/tmp/b.log")
        );
    }
}
