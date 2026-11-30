// Copyright (c) 2025-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use clap::Args;
use r3bl_tui::log::TracingConfig;

/// Global logging and analytics CLI flags shared across interactive `r3bl-cmdr` binaries
/// (`edi`, `giti`).
#[derive(Debug, Args)]
pub struct LoggingAndAnalyticsCLIArgs {
    #[arg(
        global = true,
        long,
        short = 'l',
        help = "Log app output to a file named `/tmp/r3bl_tui/log.txt` for debugging."
    )]
    pub enable_logging: bool,

    #[arg(
        global = true,
        long,
        short = 'n',
        help = "Disable anonymous data collection for analytics to improve the product; this data does not include IP addresses, or any other private user data, like user, branch, or repo names"
    )]
    pub no_analytics: bool,
}

impl LoggingAndAnalyticsCLIArgs {
    /// Converts `--enable-logging` into a [`TracingConfig`] (`DEBUG` to file, or `OFF`).
    #[must_use]
    pub fn to_tracing_config(&self) -> TracingConfig {
        if self.enable_logging {
            tracing_core::LevelFilter::DEBUG.into()
        } else {
            tracing_core::LevelFilter::OFF.into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_to_tracing_config_enabled_and_disabled() {
        let enabled = LoggingAndAnalyticsCLIArgs {
            enable_logging: true,
            no_analytics: false,
        };
        assert_eq!(
            enabled.to_tracing_config().get_level_filter(),
            tracing_core::LevelFilter::DEBUG
        );

        let disabled = LoggingAndAnalyticsCLIArgs {
            enable_logging: false,
            no_analytics: false,
        };
        assert_eq!(
            disabled.to_tracing_config().get_level_filter(),
            tracing_core::LevelFilter::OFF
        );
    }
}
