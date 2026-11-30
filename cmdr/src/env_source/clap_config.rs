// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::LoggingAndAnalyticsCLIArgs;
use clap::Parser;
use r3bl_tui::OutputFormat;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "env-source",
    about = "📜 Fast environment loader in native Rust 🚀",
    version
)]
pub struct CLIArg {
    /// Target shell script file to source (e.g. ~/.profile or setenv.bat).
    #[arg(long = "input-file", value_name = "SCRIPT_FILE")]
    pub input_file: PathBuf,

    /// Output format syntax.
    #[arg(long = "output-format", value_enum)]
    pub output_format: OutputFormat,

    #[command(flatten)]
    pub logging_and_analytics_args: LoggingAndAnalyticsCLIArgs,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert_no_custom_short_flags;
    use clap::CommandFactory;

    #[test]
    fn verify_cli_schema() {
        let cmd = CLIArg::command();
        assert_no_custom_short_flags(&cmd);
        cmd.debug_assert();
    }

    #[test]
    fn test_cli_arg_parsing() {
        let args = CLIArg::parse_from([
            "env-source",
            "--input-file",
            "test.sh",
            "--output-format",
            "fish",
        ]);
        assert_eq!(args.input_file, PathBuf::from("test.sh"));
        assert_eq!(args.output_format, OutputFormat::Fish);
        assert!(!args.logging_and_analytics_args.enable_logging);
        assert_eq!(args.logging_and_analytics_args.maybe_log_file, None);
    }

    #[test]
    fn test_log_file_requires_enable_logging_in_env_source() {
        let res_without_enable_logging = CLIArg::try_parse_from([
            "env-source",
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
            "env-source",
            "--input-file",
            "test.sh",
            "--output-format",
            "fish",
            "--enable-logging",
            "--log-file",
            "/tmp/env_source.log",
        ])
        .expect("`--enable-logging --log-file` should parse in env-source");
        assert!(parsed.logging_and_analytics_args.enable_logging);
        assert_eq!(
            parsed.logging_and_analytics_args.maybe_log_file.as_deref(),
            Some("/tmp/env_source.log")
        );
    }
}
