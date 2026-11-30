// Copyright (c) 2023-2025 R3BL LLC. Licensed under Apache License, Version 2.0.
use clap::Parser;
use r3bl_cmdr::{AnalyticsAction, R3BL_OPEN_CORE_ISSUES_URL,
                edi::{clap_config::CLIArg, launcher, ui_templates},
                report_analytics, upgrade_check};
use r3bl_tui::{log::try_initialize_logging_global, report_unrecoverable_error,
               run_in_main_with_safe_stack};
use std::process::ExitCode;

fn main() -> ExitCode { run_in_main_with_safe_stack!(async => main_impl()) }

async fn main_impl() -> ExitCode {
    // Parse CLI args.
    let cli_arg: CLIArg = CLIArg::parse();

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
    tracing::debug!(
        message = "Start logging...",
        cli_arg = ?cli_arg
    );

    // Check analytics reporting.
    if cli_arg.logging_and_analytics_args.no_analytics {
        report_analytics::disable();
    }

    upgrade_check::start_task_to_check_if_upgrade_is_needed();
    report_analytics::start_task_to_generate_event(
        String::new(),
        AnalyticsAction::AppStart(env!("CARGO_BIN_NAME")),
    );

    // Open the editor.
    let res = match cli_arg.file_paths.as_slice() {
        // No file argument: open a new buffer.
        [] => {
            report_analytics::start_task_to_generate_event(
                String::new(),
                AnalyticsAction::EdiFileNew,
            );
            launcher::try_run_app(None).await
        }

        // Single file argument: open it directly.
        [file_path] => {
            report_analytics::start_task_to_generate_event(
                String::new(),
                AnalyticsAction::EdiFileOpenSingle,
            );
            launcher::try_run_app(Some(file_path)).await
        }

        // Multiple file arguments: prompt the user to pick one file.
        [_, _, ..] => {
            match ui_templates::handle_multiple_files_not_supported_yet(cli_arg).await {
                Some(file_path) => {
                    report_analytics::start_task_to_generate_event(
                        String::new(),
                        AnalyticsAction::EdiFileOpenMultiple,
                    );
                    launcher::try_run_app(Some(&file_path)).await
                }
                None => Ok(()),
            }
        }
    };

    let exit_code = match res {
        Ok(()) => {
            // Exit message.
            upgrade_check::show_exit_message().await;
            ExitCode::SUCCESS
        }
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
    };

    // Stop logging.
    tracing::debug!(message = "Stop logging...");

    exit_code
}
