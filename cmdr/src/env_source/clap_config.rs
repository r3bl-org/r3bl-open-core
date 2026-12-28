// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{AnalyticsCLIArgs, LoggingCLIArgs, bin_emojis, bin_names};
use clap::{Parser, ValueEnum};
use const_format::formatcp;
use r3bl_tui::OutputFormat;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = bin_names::ENV_SOURCE,
    about = constants::ABOUT,
    version
)]
pub struct CLIArg {
    /// Target shell script file to source (e.g. ~/.profile or setenv.bat).
    #[arg(long = "input-file", value_name = "SCRIPT_FILE")]
    pub input_file: PathBuf,

    /// Output format syntax.
    #[arg(long = "output-format", value_enum)]
    pub output_format: OutputFormatCLIValue,

    #[command(flatten)]
    pub logging_args: LoggingCLIArgs,

    #[command(flatten)]
    pub analytics_args: AnalyticsCLIArgs,
}

/// [`clap`] value adapter for `--output-format`. Converted into [`OutputFormat`] at the
/// CLI boundary via [`From<OutputFormatCLIValue>`].
///
/// [`clap`]: mod@clap
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormatCLIValue {
    /// Fish shell syntax (`set -gx KEY 'VAL';`).
    Fish,

    /// PowerShell syntax (`$env:KEY = 'VAL';`).
    Powershell,

    /// JSON format.
    Json,

    /// Standard `.env` file syntax (`KEY="VAL"`).
    Dotenv,
}

impl From<OutputFormatCLIValue> for OutputFormat {
    fn from(value: OutputFormatCLIValue) -> Self {
        match value {
            OutputFormatCLIValue::Fish => Self::Fish,
            OutputFormatCLIValue::Powershell => Self::Powershell,
            OutputFormatCLIValue::Json => Self::Json,
            OutputFormatCLIValue::Dotenv => Self::Dotenv,
        }
    }
}

mod constants {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    pub const ABOUT: &str = formatcp!(
        "{emoji} Fast environment loader in native Rust 🚀",
        emoji = bin_emojis::ENV_SOURCE
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert_no_custom_short_flags;
    use clap::CommandFactory;

    #[test]
    fn verify_cli_schema() {
        let mut cmd = CLIArg::command();
        assert_no_custom_short_flags(&cmd);
        assert!(
            cmd.get_long_about().is_none(),
            "env-source `long_about` must not be overwritten by flattened Args rustdoc"
        );
        let long_help = cmd.render_long_help().to_string();
        assert!(
            long_help.starts_with(constants::ABOUT),
            "env-source --help must start with its own about text, got:\n{long_help}"
        );
        assert!(
            !long_help.contains("[Fish]") && !long_help.contains("[PowerShell]"),
            "env-source --help must not leak raw rustdoc link brackets, got:\n{long_help}"
        );
        cmd.debug_assert();
    }

    #[test]
    fn test_cli_arg_parsing() {
        let args = CLIArg::parse_from([
            bin_names::ENV_SOURCE,
            "--input-file",
            "test.sh",
            "--output-format",
            "fish",
        ]);
        assert_eq!(args.input_file, PathBuf::from("test.sh"));
        assert_eq!(args.output_format, OutputFormatCLIValue::Fish);
        assert!(!args.logging_args.enable_logging);
        assert_eq!(args.logging_args.maybe_log_file, None);
        assert!(!args.analytics_args.no_analytics);
    }

    #[test]
    fn test_output_format_cli_value_to_domain() {
        assert_eq!(
            OutputFormat::from(OutputFormatCLIValue::Fish),
            OutputFormat::Fish
        );
        assert_eq!(
            OutputFormat::from(OutputFormatCLIValue::Powershell),
            OutputFormat::Powershell
        );
        assert_eq!(
            OutputFormat::from(OutputFormatCLIValue::Json),
            OutputFormat::Json
        );
        assert_eq!(
            OutputFormat::from(OutputFormatCLIValue::Dotenv),
            OutputFormat::Dotenv
        );
    }

    #[test]
    fn test_log_file_requires_enable_logging_in_env_source() {
        let res_without_enable_logging = CLIArg::try_parse_from([
            bin_names::ENV_SOURCE,
            "--input-file",
            "test.sh",
            "--output-format",
            "fish",
            "--log-file",
            "/tmp/env_source.log",
        ]);
        assert!(
            res_without_enable_logging.is_err(),
            "`--log-file` without `--enable-logging` must fail in clap"
        );

        let parsed = CLIArg::try_parse_from([
            bin_names::ENV_SOURCE,
            "--input-file",
            "test.sh",
            "--output-format",
            "fish",
            "--enable-logging",
            "--log-file",
            "/tmp/env_source.log",
        ])
        .expect("`--enable-logging --log-file` should parse in env-source");
        assert!(parsed.logging_args.enable_logging);
        assert_eq!(
            parsed.logging_args.maybe_log_file.as_deref(),
            Some("/tmp/env_source.log")
        );
    }
}
