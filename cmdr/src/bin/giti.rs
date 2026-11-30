// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use clap::Parser;
use r3bl_cmdr::{AnalyticsAction, R3BL_OPEN_CORE_ISSUES_URL,
                giti::{CLIArg, CLICommand, CommandRunDetails, branch},
                report_analytics, upgrade_check};
use r3bl_tui::{CommandRunReport, log::try_initialize_logging_global,
               report_unrecoverable_error, run_in_main_with_safe_stack};
use std::process::ExitCode;

fn main() -> ExitCode { run_in_main_with_safe_stack!(async => main_impl()) }

async fn main_impl() -> ExitCode {
    // If no args are passed, the following line will fail, and help will be printed
    // thanks to `arg_required_else_help(true)` in the `CliArgs` struct.
    let cli_arg = CLIArg::parse();

    // Start logging.
    let res_log_guard = try_initialize_logging_global(
        cli_arg.logging_and_analytics_args.to_tracing_config(),
    );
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
    if cli_arg.logging_and_analytics_args.no_analytics {
        report_analytics::disable();
    }

    upgrade_check::start_task_to_check_if_upgrade_is_needed();
    report_analytics::start_task_to_generate_event(
        String::new(),
        AnalyticsAction::AppStart(env!("CARGO_BIN_NAME")),
    );

    let exit_code = launch_giti(cli_arg).await;

    tracing::debug!(message = "Stop logging...");

    exit_code
}

pub async fn launch_giti(cli_arg: CLIArg) -> ExitCode {
    // Figure out which control path to take. Then execute the command for that path.
    let res = match cli_arg.command {
        CLICommand::Branch {
            sub_cmd,
            maybe_branch_name,
        } => branch::try_handle_branch_command(sub_cmd, maybe_branch_name).await,
        CLICommand::Commit {} => unimplemented!(),
        CLICommand::Remote {} => unimplemented!(),
    };

    // Handle the result of the command execution.
    match res {
        // This branch is for both successful and unsuccessful command executions. Even
        // though the `res` is not `Err` it does not mean that the command ran
        // successfully, it may have failed gracefully.
        Ok(report) => {
            display_command_run_report(report).await;
            ExitCode::SUCCESS
        }
        // This branch is for strange errors like terminal not interactive.
        Err(error) => {
            report_analytics::start_task_to_generate_event(
                String::new(),
                AnalyticsAction::AppFailedToRun(env!("CARGO_BIN_NAME")),
            );
            report_unrecoverable_error(
                env!("CARGO_BIN_NAME"),
                Some(R3BL_OPEN_CORE_ISSUES_URL),
                error,
            )
        }
    }
}

/// Command ran and produced report: success, not success, fail, no-op.
pub async fn display_command_run_report(report: CommandRunReport<CommandRunDetails>) {
    println!("{report}");
    upgrade_check::show_exit_message().await;
}
