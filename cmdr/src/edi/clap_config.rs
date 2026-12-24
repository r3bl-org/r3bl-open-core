// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{AnalyticsCLIArgs, LoggingCLIArgs, bin_emojis, bin_names};
use clap::Parser;
use const_format::formatcp;

/// More info: <https://docs.rs/clap/latest/clap/_derive/_tutorial/index.html>
#[derive(Debug, Parser)]
#[command(bin_name = bin_names::EDI)]
#[command(
    about = formatcp!(
        "{emoji} Edit Markdown with style 💖\n\x1b[38;5;206mEarly access preview \x1b[0m🐣",
        emoji = bin_emojis::EDI
    )
)]
#[command(version)]
#[command(next_line_help = true)]
#[command(arg_required_else_help(false))]
/// More info: <https://docs.rs/clap/latest/clap/struct.Command.html#method.help_template>
#[command(
    help_template = "{about}\nVersion: {bin} {version} 💻\n\nProvide file paths, separated by spaces, to edit in edi. Or no arguments to edit a new file.\nUSAGE 📓:\n  edi [\x1b[32mfile paths\x1b[0m] [\x1b[34moptions\x1b[0m]\n\n[options]\n{options}",
    subcommand_help_heading("Command")
)]
pub struct CLIArg {
    #[arg(name = "file paths")]
    pub file_paths: Vec<String>,

    #[command(flatten)]
    pub logging_args: LoggingCLIArgs,

    #[command(flatten)]
    pub analytics_args: AnalyticsCLIArgs,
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
}
