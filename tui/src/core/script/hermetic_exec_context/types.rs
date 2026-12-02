// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{EnvMap, FilePermissionsError, TempDirError, TokioCommand, VarsOsExt};
use std::{env, path::PathBuf, process::Command};

/// The resolved child-process environment owned by [`HermeticExecContext::env_state`].
///
/// [`HermeticExecContext::try_new`] materializes an [`EnvState`] from the requested
/// [`EnvPolicy`] and [`PathPolicy`] after creating [`HermeticExecContext::temp_dir`].
/// Each variant stores only the fields valid for its policy, making invalid field
/// combinations unrepresentable.
///
/// [`HermeticExecContext::env_state`]: crate::HermeticExecContext::env_state
/// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug)]
pub enum EnvState {
    /// Clears the parent process's environment ([`Command::env_clear`]); owns the
    /// quarantined `home/` directory and full baseline plus override environment map.
    Hermetic {
        /// Quarantined `home/` directory inside [`HermeticExecContext::temp_dir`].
        ///
        /// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
        home_dir: PathBuf,
        /// Complete environment map applied after [`Command::env_clear`].
        env_map: EnvMap,
    },

    /// Keeps the parent process's environment; applies only `overrides` (`PATH` plus
    /// keys added via [`Self::set`]).
    Inherit {
        /// Environment overrides merged onto the inherited parent environment.
        overrides: EnvMap,
    },
}

impl EnvState {
    /// Inserts or overrides an environment variable for commands configured with this
    /// state.
    pub fn set(&mut self, key: impl Into<String>, val: impl Into<String>) {
        match self {
            Self::Hermetic { env_map, .. } => {
                env_map.insert(key.into(), val.into());
            }
            Self::Inherit { overrides } => {
                overrides.insert(key.into(), val.into());
            }
        }
    }

    /// Stamps this environment state onto `cmd` without changing its current working
    /// directory (for callers such as [`spawn_isolated_process_with`] that preserve the
    /// parent's working directory).
    ///
    /// - [`Self::Hermetic`]: Calls [`Command::env_clear`] and populates `env_map`.
    /// - [`Self::Inherit`]: Applies `overrides` onto the inherited parent environment.
    ///
    /// [`spawn_isolated_process_with`]: crate::spawn_isolated_process_with
    pub fn apply_to_std_command(&self, cmd: &mut Command) {
        match self {
            Self::Hermetic { env_map, .. } => {
                cmd.env_clear();
                cmd.envs(env_map);
            }
            Self::Inherit { overrides } => {
                cmd.envs(overrides);
            }
        }
    }

    /// Stamps this environment state onto `cmd` without changing its current working
    /// directory.
    ///
    /// - [`Self::Hermetic`]: Calls [`TokioCommand::env_clear`] and populates `env_map`.
    /// - [`Self::Inherit`]: Applies `overrides` onto the inherited parent environment.
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand) {
        match self {
            Self::Hermetic { env_map, .. } => {
                cmd.env_clear();
                cmd.envs(env_map);
            }
            Self::Inherit { overrides } => {
                cmd.envs(overrides);
            }
        }
    }

    /// Materializes a complete [`EnvMap`] snapshot for this state:
    ///
    /// - [`Self::Hermetic`]: Clones `env_map`.
    /// - [`Self::Inherit`]: Snapshots [`env::vars_os()`] merged with `overrides` so
    ///   `PATH` and [`Self::set`] entries are preserved.
    #[must_use]
    pub fn to_env_map(&self) -> EnvMap {
        match self {
            Self::Hermetic { env_map, .. } => env_map.clone(),
            Self::Inherit { overrides } => {
                let mut merged = env::vars_os().into_env_map();
                merged.extend(overrides.iter().map(|(k, v)| (k.clone(), v.clone())));
                merged
            }
        }
    }
}

/// Input policy telling [`HermeticExecContext::try_new`] whether to clear or inherit the
/// parent process's environment when constructing [`EnvState`].
///
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvPolicy {
    /// Clears inherited parent process environment variables (`env_clear()`) and seeds a
    /// deterministic OS baseline pointing into disposable `home/`
    /// ([`EnvState::Hermetic`]) and `tmp/` subfolders inside
    /// [`HermeticExecContext::temp_dir`]:
    ///
    /// - 🐧 **Linux** & 🍎 **macOS**: `HOME`, `TMPDIR`, `XDG_CONFIG_HOME`,
    ///   `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `USER="hermetic"`, `LOGNAME="hermetic"`, and
    ///   `PATH`.
    /// - 🪟 **Windows**: `USERPROFILE`, `TEMP`, `TMP`, `USERNAME="hermetic"`,
    ///   `SystemRoot`, `ComSpec`, `PATHEXT`, and `PATH`.
    ///
    /// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
    Hermetic,

    /// Keeps the parent process's environment variables ([`EnvState::Inherit`]) and
    /// overrides only `PATH` (per [`PathPolicy`]) and any keys added via
    /// [`EnvState::set`].
    Inherit,
}

/// Input policy telling [`HermeticExecContext::try_new`] how to construct `PATH` from
/// [`HermeticExecContext::bin_dir`].
///
/// # Why `PATH` Is Configured Separately from [`EnvPolicy`]
///
/// `EnvPolicy` (all other environment variables) and `PATH` (which executables a child
/// process can discover) vary independently across two orthogonal axes:
///
/// 1. **Inherit env, seal `PATH` ([`EnvPolicy::Inherit`] + [`PathPolicy::BinDirOnly`]):**
///    Isolated `cargo test` child processes need parent process test-runner variables
///    (`RUST_BACKTRACE`, `LLVM_PROFILE_FILE`), while hiding host `/usr/bin` (`sudo`,
///    `apt-get`) and `~/.cargo/bin` (`rustup`, `cargo`).
/// 2. **Wipe env, choose `PATH` ([`EnvPolicy::Hermetic`] + [`PathPolicy::BinDirAndSystem`]
///    vs. [`PathPolicy::BinDirOnly`]):** Shell scripts need core OS commands (`sh`, `env`,
///    `pwd` via [`PathPolicy::BinDirAndSystem`]), whereas standalone native binaries need
///    only [`HermeticExecContext::bin_dir`] ([`PathPolicy::BinDirOnly`]).
///
/// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPolicy {
    /// Replaces `PATH` with [`HermeticExecContext::bin_dir`] plus minimal OS system
    /// directories (`/usr/bin:/bin` on Unix; `<SystemRoot>\System32;<SystemRoot>` on
    /// Windows), excluding user toolchain directories (`~/.cargo/bin`, `~/.local/bin`,
    /// shims).
    ///
    /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
    BinDirAndSystem,

    /// Replaces `PATH` strictly with [`HermeticExecContext::bin_dir`] on Unix, or
    /// `<bin_dir>;<SystemRoot>\System32` on Windows (`System32` provides `conhost.exe`
    /// required by Windows [`ConPTY`] while excluding all user and toolchain paths).
    ///
    /// [`ConPTY`]:
    ///     https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
    /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
    BinDirOnly,
}

/// Typed errors returned while constructing a [`HermeticExecContext`] or staging
/// directories and executables inside it.
///
/// [`HermeticExecContext`]: crate::HermeticExecContext
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum HermeticExecContextError {
    /// Failed to create the disposable [`TempDir`] container folder
    /// ([`HermeticExecContext::temp_dir`]).
    ///
    /// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
    /// [`TempDir`]: crate::TempDir
    #[error("Failed to create temporary directory for hermetic execution context")]
    CreateTempDir(#[source] TempDirError),

    /// Failed to create a subdirectory inside [`HermeticExecContext::temp_dir`].
    ///
    /// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
    #[error("Failed to create directory '{}'", path.display())]
    CreateDir {
        /// Directory path that could not be created.
        path: PathBuf,
        /// Underlying OS I/O error.
        #[source]
        src_err: std::io::Error,
    },

    /// Failed to write a staged binary or script into [`HermeticExecContext::bin_dir`].
    ///
    /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
    #[error("Failed to write staged file '{}'", path.display())]
    WriteStagedFile {
        /// Destination file path inside [`HermeticExecContext::bin_dir`].
        ///
        /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
        path: PathBuf,
        /// Underlying OS I/O error.
        #[source]
        src_err: std::io::Error,
    },

    /// Failed to mark a staged binary or script executable via
    /// [`try_set_file_executable`].
    ///
    /// [`try_set_file_executable`]: crate::try_set_file_executable
    #[error("Failed to mark staged binary '{}' executable", path.display())]
    SetExecutable {
        /// Staged executable path whose permissions could not be updated.
        path: PathBuf,
        /// Underlying file permissions error.
        #[source]
        src_err: FilePermissionsError,
    },

    /// Failed to join `PATH` segments via [`std::env::join_paths`].
    #[error("Failed to join PATH entries for hermetic execution context")]
    JoinPaths(#[source] std::env::JoinPathsError),
}
