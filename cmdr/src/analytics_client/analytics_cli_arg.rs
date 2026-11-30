// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use clap::Args;

/// Global analytics CLI flags shared across all published `r3bl` binaries (`edi`, `giti`,
/// `env-source`, `cargo-rustdoc-fmt`, `rust-analyzer-mcp-server`).
///
/// Flatten this struct into a binary's top-level [`clap::Parser`] via
/// `#[command(flatten)]` and call [`report_analytics::disable`] when `no_analytics` is
/// set.
///
/// [`report_analytics::disable`]: crate::report_analytics::disable
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Args)]
// Prevent struct rustdoc from clobbering the host binary's `--help` output.
#[command(about = None, long_about = None)]
pub struct AnalyticsCLIArgs {
    #[arg(
        global = true,
        long,
        help = "Disable anonymous data collection for analytics to improve the product; this data does not include IP addresses, or any other private user data, like user, branch, or repo names"
    )]
    pub no_analytics: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Args;

    #[test]
    fn test_flattened_args_do_not_set_about_or_long_about() {
        let cmd = AnalyticsCLIArgs::augment_args(clap::Command::new("test"));
        assert!(
            cmd.get_about().is_none(),
            "flattened AnalyticsCLIArgs must not set host command `about`"
        );
        assert!(
            cmd.get_long_about().is_none(),
            "flattened AnalyticsCLIArgs must not set host command `long_about`"
        );
    }
}
