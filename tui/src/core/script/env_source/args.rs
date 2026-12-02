// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! This module contains all the args that are passed into the [`try_env_source`] public
//! API entry point. These can come from CLI arguments or programmatically.
//!
//! [`try_env_source`]: super::try_env_source

use crate::EnvMap;
use std::process::Command;
use strum_macros::{Display, EnumString};

/// The initial environment specification when [`try_env_source()`] evaluates a script.
///
/// For running commands in an isolated child process with a disposable temporary
/// directory layout (`cwd/`, `bin/`, `home/`, `tmp/`), per-command working-directory and
/// `PATH` isolation, and conversion into [`BaseEnv`] via
/// [`HermeticExecContext::to_base_env`], see [`HermeticExecContext`].
///
/// [`HermeticExecContext::to_base_env`]: crate::HermeticExecContext::to_base_env
/// [`HermeticExecContext`]: crate::HermeticExecContext
/// [`try_env_source()`]: super::try_env_source
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum BaseEnv {
    /// Inherits the parent process's environment ([`std::env::vars_os()`]).
    ///
    /// This is the standard mode for shell startup hooks where user scripts expect
    /// existing environment variables (such as `PATH`, `HOME`, or `USER`) to be present.
    #[default]
    Inherit,

    /// Seeds the child shell process with a hermetic environment mapping.
    ///
    /// The child shell process starts with only the provided variables. This is useful
    /// for testing, sandboxed execution, and hermetic environment resolution.
    Hermetic(EnvMap),
}

impl BaseEnv {
    /// Applies this base environment to a [`std::process::Command`].
    ///
    /// - [`BaseEnv::Hermetic`]: Clears inherited variables via [`Command::env_clear`] and
    ///   populates only the hermetic map.
    /// - [`BaseEnv::Inherit`]: Leaves inherited variables untouched.
    pub fn apply_to_std_command(&self, cmd: &mut Command) {
        if let Self::Hermetic(env_map) = self {
            cmd.env_clear();
            cmd.envs(env_map);
        }
    }
}

/// The output format (shell syntax or structured data) for emitting environment
/// mutations.
///
/// This determines how [`diff::format_env_diff()`] serializes added, modified, and
/// removed environment variables.
///
/// [`diff::format_env_diff()`]: super::diff::format_env_diff
#[derive(Debug, Clone, Copy, PartialEq, Eq, Display, EnumString)]
#[strum(serialize_all = "lowercase")]
pub enum OutputFormat {
    /// [Fish] shell syntax (`set -gx KEY 'VAL';`).
    ///
    /// [Fish]: https://fishshell.com/
    Fish,

    /// [PowerShell] syntax (`$env:KEY = 'VAL';`).
    ///
    /// [PowerShell]: https://learn.microsoft.com/en-us/powershell/
    Powershell,

    /// JSON format.
    Json,

    /// Standard `.env` file syntax (`KEY="VAL"`).
    Dotenv,
}
