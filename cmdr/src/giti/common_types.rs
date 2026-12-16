// Copyright (c) 2024-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use r3bl_tui::ItemsOwned;
use std::fmt::{Debug, Display, Formatter, Result as FmtResult};

/// Information about command and subcommand that has run successfully. Eg: `giti branch
/// delete` or `giti branch checkout` or `giti branch new`.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum CommandRunDetails {
    /// Detailed information about `giti branch delete`.
    BranchDelete {
        maybe_deleted_branches: Option<ItemsOwned>,
    },
    /// Detailed information about `giti branch new`.
    BranchNew {
        maybe_created_branch: Option<String>,
    },
    /// Detailed information about `giti branch checkout`.
    BranchCheckout {
        maybe_checked_out_branch: Option<String>,
    },
    Commit,
    Remote,
    Noop,
}

impl Display for CommandRunDetails {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::BranchDelete {
                maybe_deleted_branches,
            } => {
                write!(f, " BranchDelete: {maybe_deleted_branches:?}")
            }
            Self::BranchNew {
                maybe_created_branch,
            } => {
                write!(f, " BranchNew: {maybe_created_branch:?}")
            }
            Self::BranchCheckout {
                maybe_checked_out_branch,
            } => {
                write!(f, " BranchCheckout: {maybe_checked_out_branch:?}")
            }
            Self::Commit => write!(f, " Commit"),
            Self::Remote => write!(f, " Remote"),
            Self::Noop => write!(f, " Noop"),
        }
    }
}
