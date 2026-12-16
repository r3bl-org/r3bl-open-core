// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use std::fmt::{Formatter, Result};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnalyticsAction {
    /// Session start (GA4 `session_start` equivalent): `"{bin_name} app start"`.
    AppStart(&'static str),

    /// Clean session exit (enables crash-free session rate): `"{bin_name} app exit"`.
    AppExit(&'static str),

    /// Unrecoverable startup or runtime failure (Crashlytics fatal equivalent):
    /// `"{bin_name} failed to run"`.
    AppFailedToRun(&'static str),

    /// Privacy-safe categorized error code (e.g., static `miette` diagnostic code,
    /// never raw file paths or user input): `"{bin_name} error {code}"`.
    AppError {
        bin_name: &'static str,
        code: &'static str,
    },

    /// Generic command or feature usage (VS Code command-id style):
    /// `"{bin_name} {command}"`.
    AppCommand {
        bin_name: &'static str,
        command: &'static str,
    },

    /// Deleted one or more branches in `giti`: `"giti branch delete"`.
    GitiBranchDelete,

    /// Opened a new empty buffer in `edi`: `"edi file new"`.
    EdiFileNew,

    /// Opened a single file in `edi`: `"edi file open one file"`.
    EdiFileOpenSingle,

    /// Selected a file from multiple CLI arguments in `edi`:
    /// `"edi file open many files"`.
    EdiFileOpenMultiple,

    /// Saved a file in `edi`: `"edi file save"`.
    EdiFileSave,

    /// Generated and persisted a new anonymous proxy machine ID (GA4 `first_open`
    /// equivalent): `"proxy machine id create"`.
    MachineIdProxyCreate,
}

impl std::fmt::Display for AnalyticsAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> Result {
        match self {
            AnalyticsAction::AppStart(bin_name) => write!(f, "{bin_name} app start"),
            AnalyticsAction::AppExit(bin_name) => write!(f, "{bin_name} app exit"),
            AnalyticsAction::AppFailedToRun(bin_name) => {
                write!(f, "{bin_name} failed to run")
            }
            AnalyticsAction::AppError { bin_name, code } => {
                write!(f, "{bin_name} error {code}")
            }
            AnalyticsAction::AppCommand { bin_name, command } => {
                write!(f, "{bin_name} {command}")
            }
            AnalyticsAction::GitiBranchDelete => f.write_str("giti branch delete"),
            AnalyticsAction::EdiFileNew => f.write_str("edi file new"),
            AnalyticsAction::EdiFileOpenSingle => f.write_str("edi file open one file"),
            AnalyticsAction::EdiFileOpenMultiple => {
                f.write_str("edi file open many files")
            }
            AnalyticsAction::EdiFileSave => f.write_str("edi file save"),
            AnalyticsAction::MachineIdProxyCreate => {
                f.write_str("proxy machine id create")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_lifecycle_action_display() {
        assert_eq!(
            AnalyticsAction::AppStart("giti").to_string(),
            "giti app start"
        );
        assert_eq!(
            AnalyticsAction::AppExit("giti").to_string(),
            "giti app exit"
        );
        assert_eq!(
            AnalyticsAction::AppFailedToRun("edi").to_string(),
            "edi failed to run"
        );
        assert_eq!(
            AnalyticsAction::AppError {
                bin_name: "edi",
                code: "r3bl_tui::terminal_raw_mode::get_fd_failed",
            }
            .to_string(),
            "edi error r3bl_tui::terminal_raw_mode::get_fd_failed"
        );
        assert_eq!(
            AnalyticsAction::AppCommand {
                bin_name: "cargo-rustdoc-fmt",
                command: "format workspace",
            }
            .to_string(),
            "cargo-rustdoc-fmt format workspace"
        );
    }
}
