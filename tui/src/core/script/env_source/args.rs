// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! This module contains all the args that are passed into the [`try_env_source`] public
//! API entry point. These can come from CLI arguments or programmatically.
//!
//! [`try_env_source`]: super::try_env_source

use crate::{EnvVarTable, HermeticExecContext};
use std::process::Command;
use strum_macros::{Display, EnumString};

/// The initial environment specification when [`try_env_source()`] evaluates a script.
///
/// For running commands in an isolated child process with a disposable temporary
/// directory layout (`cwd/`, `bin/`, `home/`, `tmp/`), per-command current working
/// directory and `PATH` isolation, and conversion into [`BaseEnv`] via
/// `BaseEnv::from(&ctx)`, see [`HermeticExecContext`].
///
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

    /// Seeds the child shell process with a hermetic environment variable table.
    ///
    /// The child shell process starts with only the provided variables. This is useful
    /// for testing, sandboxed execution, and hermetic environment resolution.
    Hermetic(EnvVarTable),
}

impl BaseEnv {
    /// Applies this base environment to a [`std::process::Command`].
    ///
    /// - [`BaseEnv::Hermetic`]: Clears inherited variables via [`Command::env_clear`] and
    ///   populates only the hermetic table.
    /// - [`BaseEnv::Inherit`]: Leaves inherited variables untouched.
    pub fn apply_to_std_command(&self, cmd: &mut Command) {
        if let Self::Hermetic(env_vars) = self {
            cmd.env_clear();
            cmd.envs(env_vars);
        }
    }
}

/// Converts a [`HermeticExecContext`]'s resolved environment into a [`BaseEnv::Hermetic`]
/// snapshot so [`try_env_source()`] preserves both the context's `PATH` and any
/// [`HermeticExecContext::set_env_var`] overrides.
///
/// [`HermeticExecContext::set_env_var`]: crate::HermeticExecContext::set_env_var
/// [`try_env_source()`]: crate::try_env_source
impl From<&HermeticExecContext> for BaseEnv {
    fn from(ctx: &HermeticExecContext) -> Self {
        Self::Hermetic(ctx.get_env_vars().clone())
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{env_policy, try_env_source};
    use std::fs;

    #[test]
    fn test_base_env_from_hermetic_exec_context_integrates_with_try_env_source() {
        // 1. `env_policy::General::Hermetic` (baseline) +
        // `env_policy::Path::BinDirAndSystem` passes the sanitized baseline to
        // `try_env_source`.
        let hermetic_ctx =
            HermeticExecContext::try_new(env_policy::Path::BinDirAndSystem).unwrap();
        #[cfg(unix)]
        let (file_name, contents) = ("profile.sh", "export HERMETIC_EXPORTED=42\n");
        #[cfg(windows)]
        let (file_name, contents) =
            ("profile.bat", "@echo off\r\nset HERMETIC_EXPORTED=42\r\n");

        let script_path = hermetic_ctx
            .get_current_working_dir()
            .try_join(file_name)
            .unwrap();
        fs::write(&script_path, contents).unwrap();

        let dotenv_out = try_env_source(
            &script_path,
            OutputFormat::Dotenv,
            BaseEnv::from(&hermetic_ctx),
        )
        .unwrap();
        assert!(
            dotenv_out.contains("HERMETIC_EXPORTED=\"42\""),
            "Expected HERMETIC_EXPORTED in dotenv output, got:\n{dotenv_out}"
        );

        // 2. `env_policy::General::Inherit + env_policy::Path::BinDirAndSystem` preserves
        // `set_env_var` via `BaseEnv::from`.
        let mut inherit_ctx = HermeticExecContext::try_new(
            env_policy::General::Inherit + env_policy::Path::BinDirAndSystem,
        )
        .unwrap();
        inherit_ctx.set_env_var("SEEDED_FROM_CTX", "hello");
        #[cfg(unix)]
        let (inherit_file, inherit_contents) = (
            "inherit.sh",
            "export DERIVED_FROM_CTX=\"$SEEDED_FROM_CTX-world\"\n",
        );
        #[cfg(windows)]
        let (inherit_file, inherit_contents) = (
            "inherit.bat",
            "@echo off\r\nset DERIVED_FROM_CTX=%SEEDED_FROM_CTX%-world\r\n",
        );
        let inherit_script = inherit_ctx
            .get_current_working_dir()
            .try_join(inherit_file)
            .unwrap();
        fs::write(&inherit_script, inherit_contents).unwrap();

        let inherit_out = try_env_source(
            &inherit_script,
            OutputFormat::Dotenv,
            BaseEnv::from(&inherit_ctx),
        )
        .unwrap();
        assert!(
            inherit_out.contains("DERIVED_FROM_CTX=\"hello-world\""),
            "Expected override to survive BaseEnv::from() in Inherit mode, got:\n{inherit_out}"
        );
    }
}
