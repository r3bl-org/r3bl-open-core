// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Configuration policies, internal state, and error types for [`HermeticExecContext`].
//!
//! [`HermeticExecContext`]: super::HermeticExecContext

use crate::{EnvMap, FilePermissionsError, TempDirError};
use std::path::PathBuf;

/// Internal environment state owned by [`HermeticExecContext`], making illegal field
/// combinations unrepresentable across [`EnvScope`] modes.
///
/// [`HermeticExecContext`]: super::HermeticExecContext
#[derive(Debug)]
pub(super) enum EnvState {
    /// Clears parent env (`env_clear()`); owns quarantined `home/` and full env table.
    Hermetic { home_dir: PathBuf, env_map: EnvMap },

    /// Keeps parent env; applies only `overrides` (`PATH` +
    /// [`HermeticExecContext::set_env_var`]).
    ///
    /// [`HermeticExecContext::set_env_var`]: super::HermeticExecContext::set_env_var
    Inherit { overrides: EnvMap },
}

/// Controls whether [`HermeticExecContext::try_new`] wipes the parent process's
/// environment table or inherits it.
///
/// [`HermeticExecContext::try_new`]: super::HermeticExecContext::try_new
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvScope {
    /// Clears ambient host environment variables (`env_clear()`) and seeds a
    /// deterministic OS baseline pointing into disposable `home/`
    /// ([`HermeticExecContext::maybe_home_dir`]) and `tmp/` subfolders inside
    /// [`HermeticExecContext::temp_dir`]:
    ///
    /// - 🐧 **Linux** & 🍎 **macOS**: `HOME`, `TMPDIR`, `XDG_CONFIG_HOME`,
    ///   `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `USER="hermetic"`, `LOGNAME="hermetic"`, and
    ///   `PATH`.
    /// - 🪟 **Windows**: `USERPROFILE`, `TEMP`, `TMP`, `USERNAME="hermetic"`,
    ///   `SystemRoot`, `ComSpec`, `PATHEXT`, and `PATH`.
    ///
    /// [`HermeticExecContext::maybe_home_dir`]:
    ///     super::HermeticExecContext::maybe_home_dir
    /// [`HermeticExecContext::temp_dir`]: super::HermeticExecContext::temp_dir
    Hermetic,

    /// Keeps the parent process's environment variables and overrides only `PATH` (per
    /// [`PathScope`]) and any keys added via [`HermeticExecContext::set_env_var`].
    ///
    /// [`HermeticExecContext::set_env_var`]: super::HermeticExecContext::set_env_var
    Inherit,
}

/// Controls how `PATH` is constructed from [`HermeticExecContext::bin_dir`] for commands
/// spawned inside a [`HermeticExecContext`].
///
/// # Why `PATH` Is Configured Separately from [`EnvScope`]
///
/// `EnvScope` (all other environment variables) and `PATH` (which executables child
/// commands can discover) vary independently across two orthogonal axes:
///
/// 1. **Inherit env, seal `PATH` ([`EnvScope::Inherit`] + [`PathScope::BinDirOnly`]):**
///    Isolated `cargo test` child processes need parent test-runner variables
///    (`RUST_BACKTRACE`, `LLVM_PROFILE_FILE`), while hiding host `/usr/bin` (`sudo`,
///    `apt-get`) and `~/.cargo/bin` (`rustup`, `cargo`).
/// 2. **Wipe env, choose `PATH` ([`EnvScope::Hermetic`] + [`PathScope::BinDirAndSystem`]
///    vs. [`PathScope::BinDirOnly`]):** Shell scripts need core OS commands (`sh`, `env`,
///    `pwd` via [`PathScope::BinDirAndSystem`]), whereas standalone native binaries need
///    only [`HermeticExecContext::bin_dir`] ([`PathScope::BinDirOnly`]).
///
/// [`HermeticExecContext::bin_dir`]: super::HermeticExecContext::bin_dir
/// [`HermeticExecContext`]: super::HermeticExecContext
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathScope {
    /// Replaces `PATH` with [`HermeticExecContext::bin_dir`] plus minimal OS system
    /// directories (`/usr/bin:/bin` on Unix; `<SystemRoot>\System32;<SystemRoot>` on
    /// Windows), excluding user toolchain directories (`~/.cargo/bin`, `~/.local/bin`,
    /// shims).
    ///
    /// [`HermeticExecContext::bin_dir`]: super::HermeticExecContext::bin_dir
    BinDirAndSystem,

    /// Replaces `PATH` strictly with [`HermeticExecContext::bin_dir`] on Unix, or
    /// `<bin_dir>;<SystemRoot>\System32` on Windows (`System32` provides `conhost.exe`
    /// required by Windows [`ConPTY`] while excluding all user and toolchain paths).
    ///
    /// [`ConPTY`]:
    ///     https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
    /// [`HermeticExecContext::bin_dir`]: super::HermeticExecContext::bin_dir
    BinDirOnly,
}

/// Typed errors returned while constructing a [`HermeticExecContext`] or staging
/// directories and executables inside it.
///
/// [`HermeticExecContext`]: super::HermeticExecContext
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum HermeticExecContextError {
    /// Failed to create the disposable [`TempDir`] container folder
    /// ([`HermeticExecContext::temp_dir`]).
    ///
    /// [`HermeticExecContext::temp_dir`]: super::HermeticExecContext::temp_dir
    /// [`TempDir`]: crate::TempDir
    #[error("Failed to create temporary directory for hermetic execution context")]
    CreateTempDir(#[source] TempDirError),

    /// Failed to create a subdirectory inside [`HermeticExecContext::temp_dir`].
    ///
    /// [`HermeticExecContext::temp_dir`]: super::HermeticExecContext::temp_dir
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
    /// [`HermeticExecContext::bin_dir`]: super::HermeticExecContext::bin_dir
    #[error("Failed to write staged file '{}'", path.display())]
    WriteStagedFile {
        /// Destination file path inside [`HermeticExecContext::bin_dir`].
        ///
        /// [`HermeticExecContext::bin_dir`]: super::HermeticExecContext::bin_dir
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
