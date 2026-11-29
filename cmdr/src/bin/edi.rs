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
    let enable_logging = cli_arg.global_options.enable_logging;

    let _log_guard = enable_logging.then(|| {
        let guard = try_initialize_logging_global(tracing_core::LevelFilter::DEBUG).ok();
        // % is Display, ? is Debug.
        tracing::debug!(
            message = "Start logging...",
            cli_arg = ?cli_arg
        );
        guard
    });

    // Check analytics reporting.
    if cli_arg.global_options.no_analytics {
        report_analytics::disable();
    }

    upgrade_check::start_task_to_check_if_upgrade_is_needed();
    report_analytics::start_task_to_generate_event(
        String::new(),
        AnalyticsAction::EdiAppStart,
    );

    // Open the editor.
    let res = match cli_arg.file_paths.len() {
        0 => {
            report_analytics::start_task_to_generate_event(
                String::new(),
                AnalyticsAction::EdiFileNew,
            );
            launcher::try_run_app(None).await
        }
        1 => {
            report_analytics::start_task_to_generate_event(
                String::new(),
                AnalyticsAction::EdiFileOpenSingle,
            );
            let maybe_file_path = Some(cli_arg.file_paths[0].as_str());
            launcher::try_run_app(maybe_file_path).await
        }
        _ => {
            if let Some(ref file_path) =
                ui_templates::handle_multiple_files_not_supported_yet(cli_arg).await
            {
                report_analytics::start_task_to_generate_event(
                    String::new(),
                    AnalyticsAction::EdiFileOpenMultiple,
                );
                launcher::try_run_app(Some(file_path)).await
            } else {
                Ok(())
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
                AnalyticsAction::EdiFailedToRun,
            );
            report_unrecoverable_error(
                env!("CARGO_BIN_NAME"),
                Some(R3BL_OPEN_CORE_ISSUES_URL),
                error,
            )
        }
    };

    // Stop logging.
    enable_logging.then(|| {
        tracing::debug!(message = "Stop logging...");
    });

    exit_code
}
