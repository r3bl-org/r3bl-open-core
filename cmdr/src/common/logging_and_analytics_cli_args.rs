// Copyright (c) 2025-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use clap::Args;
use const_format::formatcp;
use r3bl_tui::log::{DEFAULT_LOG_FILE_NAME, TracingConfig, WriterConfig};
use tracing_core::LevelFilter;

/// Global logging and analytics CLI flags shared across `r3bl` CLI/TUI binaries
/// (`edi`, `giti`, `env-source`, `cargo-rustdoc-fmt`).
#[derive(Debug, Default, Args)]
pub struct LoggingAndAnalyticsCLIArgs {
    #[arg(
        global = true,
        long,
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

/// Recursively asserts (via `debug_assert!`) that no argument in `cmd` or its subcommands
/// defines a custom single-letter short flag or short alias (keeping only [`clap`]'s
/// built-in `-h`/`--help` and `-V`/`--version`).
///
/// Call this from every binary's `verify_cli_schema()` test alongside
/// [`clap::Command::debug_assert`].
///
/// # Why Both Short Flags and Short Aliases Are Checked
///
/// [`clap`] stores primary short flags and short aliases in separate fields on
/// [`clap::Arg`]:
///
/// - Primary short flag (`short = 'x'`):
///   - At most one per argument; displayed in `--help` and error messages.
///   - Checked via [`Arg::get_short`].
/// - Short alias (`short_alias = 'x'`, `short_aliases`, `visible_short_alias`):
///   - Secondary single-letter spelling (hidden from `--help` by default; multiple
///     allowed).
///   - Checked via [`Arg::get_all_short_aliases`].
///
/// Checking only [`Arg::get_short`] would allow silent backward-compatibility shims
/// (`#[arg(long = "input-file", short_alias = 'i')]`) to slip through while still
/// reserving `-i` and risking collisions across flattened [`Args`] structs.
///
/// # Panics
///
/// Panics in debug builds if any non-`help`, non-`version` argument in `cmd` or any
/// nested subcommand defines a custom short flag or short alias.
///
/// [`Arg::get_all_short_aliases`]: clap::Arg::get_all_short_aliases
/// [`Arg::get_short`]: clap::Arg::get_short
/// [`Args`]: clap::Args
/// [`clap`]: mod@clap
pub fn assert_no_custom_short_flags(cmd: &clap::Command) {
    // Inspect all direct and flattened arguments on this command.
    for arg in cmd.get_arguments() {
        // Allow clap's built-in -h/--help and -V/--version flags.
        let id = arg.get_id().as_str();
        if id == "help" || id == "version" {
            continue;
        }

        // Reject custom primary short flags (e.g., `short = 'x'`).
        debug_assert!(
            arg.get_short().is_none(),
            "Command `{}` arg `{id}` must not define a custom short flag (found `-{}`)",
            cmd.get_name(),
            arg.get_short().unwrap_or('?'),
        );

        // Reject custom short aliases (e.g., `short_alias = 'x'`).
        let maybe_first_short_alias = match arg.get_all_short_aliases() {
            Some(aliases) => aliases.first().copied(),
            None => None,
        };
        debug_assert!(
            maybe_first_short_alias.is_none(),
            "Command `{}` arg `{id}` must not define a custom short alias (found `-{}`)",
            cmd.get_name(),
            maybe_first_short_alias.unwrap_or('?'),
        );
    }

    // Recurse into nested subcommands to validate the entire command tree.
    for subcmd in cmd.get_subcommands() {
        assert_no_custom_short_flags(subcmd);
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
        let res_without_enable_logging =
            EdiCLIArg::try_parse_from(["edi", "--log-file", "/tmp/a.log"]);
        assert!(
            res_without_enable_logging.is_err(),
            "`--log-file` without `--enable-logging` must fail in clap"
        );

        let parsed = EdiCLIArg::try_parse_from([
            "edi",
            "--enable-logging",
            "--log-file",
            "/tmp/a.log",
            "README.md",
        ])
        .expect("`--enable-logging --log-file` should parse in edi");
        assert!(parsed.logging_and_analytics_args.enable_logging);
        assert_eq!(
            parsed.logging_and_analytics_args.maybe_log_file.as_deref(),
            Some("/tmp/a.log")
        );
        assert_eq!(parsed.file_paths, vec!["README.md"]);
    }

    #[test]
    fn test_log_file_global_and_requires_enable_logging_in_giti() {
        let res_without_enable_logging =
            GitiCLIArg::try_parse_from(["giti", "branch", "--log-file", "/tmp/a.log"]);
        assert!(
            res_without_enable_logging.is_err(),
            "`--log-file` without `--enable-logging` must fail in giti"
        );

        let parsed_before = GitiCLIArg::try_parse_from([
            "giti",
            "--enable-logging",
            "--log-file",
            "/tmp/a.log",
            "branch",
        ])
        .expect("global `--enable-logging --log-file` before subcommand should parse");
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
            "--enable-logging",
            "--log-file",
            "/tmp/b.log",
        ])
        .expect("global `--enable-logging --log-file` after subcommand should parse");
        assert!(parsed_after.logging_and_analytics_args.enable_logging);
        assert_eq!(
            parsed_after
                .logging_and_analytics_args
                .maybe_log_file
                .as_deref(),
            Some("/tmp/b.log")
        );
    }

    #[test]
    fn test_assert_no_custom_short_flags_allows_long_only_and_builtins() {
        let mut cmd = clap::Command::new("sample")
            .version("1.0.0")
            .arg(clap::Arg::new("verbose").long("verbose"))
            .subcommand(
                clap::Command::new("child")
                    .arg(clap::Arg::new("dry-run").long("dry-run")),
            );
        cmd.build();
        assert_no_custom_short_flags(&cmd);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "must not define a custom short flag (found `-v`)")]
    fn test_assert_no_custom_short_flags_rejects_short_flag() {
        let cmd = clap::Command::new("sample")
            .arg(clap::Arg::new("verbose").short('v').long("verbose"));
        assert_no_custom_short_flags(&cmd);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "must not define a custom short alias (found `-x`)")]
    fn test_assert_no_custom_short_flags_rejects_short_alias() {
        let cmd = clap::Command::new("sample")
            .arg(clap::Arg::new("verbose").long("verbose").short_alias('x'));
        assert_no_custom_short_flags(&cmd);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(
        expected = "Command `child` arg `force` must not define a custom short flag (found `-f`)"
    )]
    fn test_assert_no_custom_short_flags_rejects_nested_subcommand_short_flag() {
        let cmd = clap::Command::new("sample").subcommand(
            clap::Command::new("child")
                .arg(clap::Arg::new("force").short('f').long("force")),
        );
        assert_no_custom_short_flags(&cmd);
    }
}
