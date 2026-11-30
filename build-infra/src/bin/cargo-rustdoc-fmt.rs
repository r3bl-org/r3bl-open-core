// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use clap::Parser;
use r3bl_build_infra::{cargo_rustdoc_fmt::{CLIArg, FileProcessor, FormatStatus,
                                           PassPolicy, ProcessingResult,
                                           RUST_FILE_EXTENSION,
                                           TechnicalTermDictionary, ui_str},
                       common::{run_cargo_fmt, workspace_utils}};
use r3bl_cmdr::{R3BL_OPEN_CORE_ISSUES_URL, report_analytics};
use r3bl_tui::{core::script::{try_get_changed_files_by_ext, try_is_git_repo},
               log::try_initialize_logging_global,
               report_unrecoverable_error};
use std::{path::PathBuf, process::ExitCode};

#[tokio::main]
async fn main() -> ExitCode {
    let args = cli_args::strip_cargo_subcommand_injection();
    let cli_arg = CLIArg::parse_from(&args);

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

    let exit_code = match try_run(cli_arg).await {
        Ok(exit_code) => exit_code,
        Err(error) => report_unrecoverable_error(
            env!("CARGO_BIN_NAME"),
            Some(R3BL_OPEN_CORE_ISSUES_URL),
            error,
        ),
    };

    // % is Display, ? is Debug.
    tracing::debug!(message = "Stop logging...");

    exit_code
}

async fn try_run(cli_arg: CLIArg) -> miette::Result<ExitCode> {
    cli_arg.try_validate()?;
    let options = cli_arg.to_format_options();

    // Discover and filter candidate Rust files.
    let files = file_discovery::try_discover_files(&cli_arg).await?;
    if files.is_empty() {
        println!("No Rust files found to format.");
        return Ok(ExitCode::SUCCESS);
    }

    // Dry-run mode: show files and exit.
    if cli_arg.dry_run {
        println!("Dry-run mode: {} files would be processed:", files.len());
        for file in &files {
            println!("  - {}", file.display());
        }
        return Ok(ExitCode::SUCCESS);
    }

    // % is Display, ? is Debug.
    tracing::debug!(
        message = "try_run: processing Rust files",
        file_count = files.len(),
    );

    // Build the known-terms dictionary (once, shared across all files).
    // Uses the embedded seed file by default, or a custom file via --terms-file.
    let term_dict = match options.link_terms {
        PassPolicy::Enabled => {
            let terms_file = cli_arg.terms_file.as_deref();
            let dict = TechnicalTermDictionary::try_from_seed_file(terms_file)?;
            Some(dict)
        }
        PassPolicy::Skipped => None,
    };

    // Process files and report per-file results and summary.
    let processor = FileProcessor::new(options, term_dict.as_ref());
    let results = processor.process_files(&files);
    let summary = result_reporting::report_processing_results(&results, &cli_arg);

    let has_modified_files = !summary.modified_files.is_empty();
    let has_errors = summary.total_errors > 0;

    // Check mode: never run cargo fmt; fail if any files need formatting or errored.
    if cli_arg.check {
        if has_modified_files {
            eprintln!("\n{}", ui_str::CHECK_MODE_NEEDS_FORMATTING);
            return Ok(ExitCode::FAILURE);
        }
        return Ok(if has_errors {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        });
    }

    // Write mode: run cargo fmt on modified files (unless --skip-cargo-fmt).
    if has_modified_files && !cli_arg.skip_cargo_fmt {
        // % is Display, ? is Debug.
        tracing::debug!(
            message = "try_run: running cargo fmt on modified files",
            modified_count = summary.modified_files.len(),
        );
        run_cargo_fmt::try_run_cargo_fmt(&summary.modified_files)?;
    }

    if has_errors {
        return Ok(ExitCode::FAILURE);
    }

    Ok(ExitCode::SUCCESS)
}

/// CLI argument preprocessing helpers for Cargo plugin invocation.
mod cli_args {
    /// Prepares command-line arguments, accounting for Cargo's plugin invocation
    /// convention.
    ///
    /// Here are the two ways in which this program can be invoked from the command line:
    ///
    /// | Command                                 | `args[0]` | `args[1]`     | `args[2..]`              |
    /// | --------------------------------------- | --------- | ------------- | ------------------------ |
    /// | `cargo-rustdoc-fmt --check --workspace` | `٭`       | `--check`     | `[--workspace]`          |
    /// | `cargo rustdoc-fmt --check --workspace` | `٭`       | `rustdoc-fmt` | `[--check, --workspace]` |
    ///
    /// Where `٭` is `cargo-rustdoc-fmt`
    ///
    /// When run via Cargo, notice the extra `rustdoc-fmt` string at `args[1]`! Cargo
    /// automatically injects the "subcommand name" there.
    ///
    /// # Cargo Plugin Convention
    ///
    /// When a Cargo plugin is invoked via the `cargo` binary, Cargo spawns the plugin
    /// binary (`args[0]`, e.g., `cargo-rustdoc-fmt`) and injects the subcommand name
    /// (`rustdoc-fmt`) as `args[1]`. This is a Cargo convention to help plugins identify
    /// how they were invoked.
    ///
    /// ## Why We Skip `args[1]` When Invoked Via Cargo
    ///
    /// `clap` doesn't know about Cargo's plugin convention, so it would interpret
    /// "rustdoc-fmt" as a command line argument passed in by the user. We manually remove
    /// it when detected so `clap` only sees the actual user-provided arguments.
    pub(super) fn strip_cargo_subcommand_injection() -> Vec<String> {
        // Dynamically extract subcommand name from binary name, so we don't have to
        // hardcode the binary name here.
        // - "cargo-rustdoc-fmt" -> "rustdoc-fmt"
        // - `CARGO_BIN_NAME` is set by Cargo at compile time.
        let injected_subcommand_name = env!("CARGO_BIN_NAME")
            .strip_prefix("cargo-")
            .expect("This binary name must start with 'cargo-'");

        // Skip the injected subcommand name if invoked via Cargo.
        let mut args: Vec<_> = std::env::args().collect();
        let is_cargo_invocation = args.len() >= 2 && args[1] == injected_subcommand_name;
        if is_cargo_invocation {
            args.remove(1);
        }
        args
    }
}

/// Candidate Rust file discovery and filtering helpers.
mod file_discovery {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Discovers and filters Rust files to format based on CLI flags, falling back to
    /// git-changed files and then the entire workspace.
    pub(super) async fn try_discover_files(
        cli_arg: &CLIArg,
    ) -> miette::Result<Vec<PathBuf>> {
        let candidates = try_discover_candidate_files(cli_arg).await?;

        // Silently filter out files that no longer exist on disk (safety net in case git
        // reports deleted files despite --diff-filter=d) and paths matching
        // --skip-folder-matches (unless --lines-force is explicitly targeting a file).
        let files = candidates
            .into_iter()
            .filter(|path| {
                if !path.exists() {
                    return false;
                }
                if cli_arg.lines_force.is_some() {
                    return true;
                }
                !workspace_utils::is_path_in_skip_folder_matches(
                    path,
                    &cli_arg.skip_folder_matches,
                )
            })
            .collect();

        Ok(files)
    }

    /// Discovers unfiltered candidate Rust files according to CLI priority rules.
    async fn try_discover_candidate_files(
        cli_arg: &CLIArg,
    ) -> miette::Result<Vec<PathBuf>> {
        // 1. Fast path for range formatting: single explicit file path.
        if cli_arg.lines_force.is_some() {
            return Ok(vec![cli_arg.paths[0].clone()]);
        }

        // 2. Explicit paths provided on the command line.
        if !cli_arg.paths.is_empty() {
            // % is Display, ? is Debug.
            tracing::debug!(
                message = "file_discovery: using explicit path arguments",
                path_count = cli_arg.paths.len(),
                paths = ?cli_arg.paths,
            );
            return Ok(workspace_utils::find_rust_files_in_paths(
                &cli_arg.paths,
                &cli_arg.skip_folder_matches,
            ));
        }

        // 3. Explicit --workspace flag: format the entire workspace.
        if cli_arg.workspace {
            return try_discover_workspace_files(
                cli_arg,
                "Using --workspace flag (entire workspace)",
            );
        }

        // 4. Default: format git-changed Rust files, falling back to the entire
        // workspace.
        if !try_is_git_repo().await.result? {
            return try_discover_workspace_files(
                cli_arg,
                "Not a git repository, using entire workspace",
            );
        }

        let git_files = try_get_changed_files_by_ext(&[RUST_FILE_EXTENSION])
            .await
            .result?;
        if git_files.is_empty() {
            return try_discover_workspace_files(
                cli_arg,
                "No git changes found, using entire workspace",
            );
        }

        // % is Display, ? is Debug.
        tracing::debug!(
            message = "file_discovery: found changed files from git",
            file_count = git_files.len(),
        );
        Ok(git_files)
    }

    /// Discovers all Rust files across the workspace root, logging `reason`.
    fn try_discover_workspace_files(
        cli_arg: &CLIArg,
        reason: &str,
    ) -> miette::Result<Vec<PathBuf>> {
        let workspace_root = workspace_utils::try_get_workspace_root()?;
        // % is Display, ? is Debug.
        tracing::debug!(
            message = "file_discovery: scanning workspace root",
            reason = %reason,
            workspace_root = %workspace_root.display(),
        );
        Ok(workspace_utils::find_rust_files(
            &workspace_root,
            &cli_arg.skip_folder_matches,
        ))
    }
}

/// Per-file result reporting and summary aggregation helpers.
mod result_reporting {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Summary produced after reporting all per-file formatting results.
    pub(super) struct ProcessingSummary {
        pub modified_files: Vec<PathBuf>,
        pub total_errors: usize,
    }

    /// Prints per-file modifications, errors, and the overall summary, returning the
    /// collected modified file paths and total error count.
    pub(super) fn report_processing_results(
        results: &[ProcessingResult],
        cli_arg: &CLIArg,
    ) -> ProcessingSummary {
        let mut modified_files = Vec::new();
        let mut total_errors = 0;

        for result in results {
            if result.status == FormatStatus::Modified {
                // % is Display, ? is Debug.
                tracing::debug!(
                    message = "result_reporting: file modified",
                    path = %result.file_path.display(),
                );
                if cli_arg.check {
                    println!("{}", ui_str::format_modified(result.file_path.display()));
                }
                modified_files.push(result.file_path.clone());
            }

            let error_count = result.errors.len();
            if error_count > 0 {
                total_errors += error_count;
                eprintln!("Errors in {}:", result.file_path.display());
                for error in &result.errors {
                    eprintln!("  - {error}");
                }
            }
        }

        println!(
            "\n{}",
            ui_str::format_summary(results.len(), modified_files.len(), total_errors)
        );

        ProcessingSummary {
            modified_files,
            total_errors,
        }
    }
}
