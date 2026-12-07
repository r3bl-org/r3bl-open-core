// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{EnvVarTable, TokioCommand, VarsOsExt};
use std::{env,
          ops::{Add, AddAssign},
          path::PathBuf,
          process::Command};

/// A configuration for [`HermeticExecContext::try_new`] that controls how child process
/// environments are isolated.
///
/// Both of the following policies build the environment variable table applied to each
/// child process command, each controlling a separate part of it:
///
/// - [`EnvPolicy`] controls all environment variables other than `PATH` (clear the parent
///   environment and seed a quarantined baseline, or inherit the parent environment).
/// - [`PathPolicy`] always replaces `PATH` itself around
///   [`HermeticExecContext::bin_dir`].
///
/// # How to Use This
///
/// 1. Pass `()` (fail-closed default: [`EnvPolicy::Hermetic`] +
///    [`PathPolicy::BinDirOnly`]), an [`EnvPolicy`], a [`PathPolicy`], or both combined
///    with `+` to [`HermeticExecContext::try_new`].
/// 2. It converts your input into this struct via the `From` / `+` / `+=` DSL.
/// 3. It then builds an [`ExecEnv`] and stores it in [`HermeticExecContext::env`].
///
/// ```text
/// ┌──────────────────────────────────────────────────────────────────────────┐
/// │ Caller passes arg_config to HermeticExecContext::try_new(arg_config):    │
/// │           () | EnvPolicy | PathPolicy | EnvPolicy + PathPolicy           │
/// └──────────────────┬───────────────────────────────────────────────────────┘
///                    │  From / + / += DSL
/// ┌──────────────────▼───────────────────────────────────────────────────────┐
/// │ HermeticExecContextConfig { env_policy, path_policy }                    │
/// └──────────────────┬───────────────────────────────────────────────────────┘
///                    │  try_new builds ExecEnv
/// ┌──────────────────▼───────────────────────────────────────────────────────┐
/// │ ExecEnv (stored on ctx.env; sealed by ExecEnvWitness)                    │
/// │   ├─ Hermetic { home_dir, env_vars, _witness }   ◄── EnvPolicy::Hermetic │
/// │   └─ Inherit  { env_vars_overrides, _witness }   ◄── EnvPolicy::Inherit  │
/// └──────────────────────────────────────────────────────────────────────────┘
/// ```
///
/// # Examples
///
/// ```
/// use r3bl_tui::{EnvPolicy, HermeticExecContextConfig, PathPolicy};
///
/// // Fail-closed default (`EnvPolicy::Hermetic` + `PathPolicy::BinDirOnly`).
/// let strict: HermeticExecContextConfig = ().into();
/// assert_eq!(strict.env_policy, EnvPolicy::Hermetic);
/// assert_eq!(strict.path_policy, PathPolicy::BinDirOnly);
///
/// // Relax one policy while keeping the other fail-closed.
/// let inherit_env: HermeticExecContextConfig = EnvPolicy::Inherit.into();
/// assert_eq!(inherit_env.env_policy, EnvPolicy::Inherit);
/// assert_eq!(inherit_env.path_policy, PathPolicy::BinDirOnly);
///
/// let with_system_path: HermeticExecContextConfig = PathPolicy::BinDirAndSystem.into();
/// assert_eq!(with_system_path.env_policy, EnvPolicy::Hermetic);
/// assert_eq!(with_system_path.path_policy, PathPolicy::BinDirAndSystem);
///
/// // Combine both policies with `+` (commutative).
/// let both = EnvPolicy::Inherit + PathPolicy::BinDirAndSystem;
/// assert_eq!(both, PathPolicy::BinDirAndSystem + EnvPolicy::Inherit);
/// ```
///
/// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
/// [`HermeticExecContext::env`]: crate::HermeticExecContext::env
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HermeticExecContextConfig {
    /// Whether child processes clear or inherit parent environment variables other than
    /// `PATH`.
    pub env_policy: EnvPolicy,

    /// How `PATH` is constructed from [`HermeticExecContext::bin_dir`].
    ///
    /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
    pub path_policy: PathPolicy,
}

/// An input policy telling [`HermeticExecContext::try_new`] whether to clear or inherit
/// the parent process's environment when deriving [`ExecEnv`].
///
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvPolicy {
    /// Clears inherited parent process environment variables (`env_clear()`) and seeds a
    /// deterministic OS baseline pointing into disposable `home/`
    /// ([`ExecEnv::Hermetic`]) and `tmp/` subfolders inside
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

    /// Keeps the parent process's environment variables ([`ExecEnv::Inherit`]) and
    /// overrides only `PATH` (per [`PathPolicy`]) and any keys added via
    /// [`ExecEnv::set`].
    Inherit,
}

/// An input policy telling [`HermeticExecContext::try_new`] how to construct `PATH` from
/// [`HermeticExecContext::bin_dir`].
///
/// # Why `PATH` Is Separate
///
/// [`EnvPolicy`] (all other environment variables) and `PATH` (which executables a child
/// process can discover) vary independently:
///
/// 1. **Inherit env, seal `PATH` ([`EnvPolicy::Inherit`] + [`PathPolicy::BinDirOnly`]):**
///    Isolated `cargo test` child processes need parent process test-runner variables
///    (`RUST_BACKTRACE`, `LLVM_PROFILE_FILE`), while hiding host `/usr/bin` (`sudo`,
///    `apt-get`) and `~/.cargo/bin` (`rustup`, `cargo`).
/// 2. **Wipe env, choose `PATH` ([`EnvPolicy::Hermetic`] +
///    [`PathPolicy::BinDirAndSystem`] vs. [`PathPolicy::BinDirOnly`]):** Shell scripts
///    need core OS commands (`sh`, `env`, `pwd` via [`PathPolicy::BinDirAndSystem`]),
///    whereas standalone native binaries need only [`HermeticExecContext::bin_dir`]
///    ([`PathPolicy::BinDirOnly`]).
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

/// The resolved child-process environment derived from [`HermeticExecContextConfig`] and
/// owned by [`HermeticExecContext::env`].
///
/// # Construction
///
/// Each [`ExecEnv`] variant carries an opaque [`ExecEnvWitness`] and cannot be
/// constructed directly outside this module. Pass a [`HermeticExecContextConfig`] (via
/// `()`, an [`EnvPolicy`], a [`PathPolicy`], or `EnvPolicy + PathPolicy`) to
/// [`HermeticExecContext::try_new`]. After creating [`HermeticExecContext::temp_dir`] and
/// [`HermeticExecContext::bin_dir`], `try_new` materializes the matching [`ExecEnv`]
/// variant on `ctx.env`. Each variant stores only the fields valid for its policy, making
/// invalid field combinations unrepresentable.
///
/// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
/// [`HermeticExecContext::env`]: crate::HermeticExecContext::env
/// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug)]
pub enum ExecEnv {
    /// Clears the parent process's environment ([`Command::env_clear`]); owns the
    /// quarantined `home/` directory and full baseline plus override variable table.
    Hermetic {
        /// Quarantined `home/` directory inside [`HermeticExecContext::temp_dir`].
        ///
        /// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
        home_dir: PathBuf,

        /// Complete environment variable table applied after [`Command::env_clear`].
        env_vars: EnvVarTable,

        /// Opaque witness enforcing construction via [`HermeticExecContext::try_new`].
        ///
        /// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
        _witness: ExecEnvWitness,
    },

    /// Keeps the parent process's environment; applies only `env_vars_overrides` (`PATH`
    /// plus keys added via [`Self::set`]).
    Inherit {
        /// Environment variable overrides merged onto the inherited parent environment.
        env_vars_overrides: EnvVarTable,

        /// Opaque witness enforcing construction via [`HermeticExecContext::try_new`].
        ///
        /// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
        _witness: ExecEnvWitness,
    },
}

impl ExecEnv {
    /// Inserts or overrides an environment variable for commands configured with this
    /// environment.
    pub fn set(&mut self, arg_key: impl Into<String>, arg_val: impl Into<String>) {
        let key = arg_key.into();
        let val = arg_val.into();
        match self {
            Self::Hermetic { env_vars, .. } => {
                env_vars.insert(key, val);
            }
            Self::Inherit {
                env_vars_overrides, ..
            } => {
                env_vars_overrides.insert(key, val);
            }
        }
    }

    /// Stamps this environment onto `cmd` without changing its current working directory
    /// (for callers such as [`spawn_isolated_process_with`] that preserve the parent's
    /// working directory).
    ///
    /// - [`Self::Hermetic`]: Calls [`Command::env_clear`] and populates `env_vars`.
    /// - [`Self::Inherit`]: Applies `env_vars_overrides` onto the inherited parent
    ///   environment.
    ///
    /// [`spawn_isolated_process_with`]: crate::spawn_isolated_process_with
    pub fn apply_to_std_command(&self, cmd: &mut Command) {
        match self {
            Self::Hermetic { env_vars, .. } => {
                cmd.env_clear();
                cmd.envs(env_vars);
            }
            Self::Inherit {
                env_vars_overrides, ..
            } => {
                cmd.envs(env_vars_overrides);
            }
        }
    }

    /// Stamps this environment onto `cmd` without changing its current working directory.
    ///
    /// - [`Self::Hermetic`]: Calls [`TokioCommand::env_clear`] and populates `env_vars`.
    /// - [`Self::Inherit`]: Applies `env_vars_overrides` onto the inherited parent
    ///   environment.
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand) {
        match self {
            Self::Hermetic { env_vars, .. } => {
                cmd.env_clear();
                cmd.envs(env_vars);
            }
            Self::Inherit {
                env_vars_overrides, ..
            } => {
                cmd.envs(env_vars_overrides);
            }
        }
    }

    /// Materializes a complete [`EnvVarTable`] snapshot for this environment.
    ///
    /// - [`Self::Hermetic`]: Clones `env_vars`.
    /// - [`Self::Inherit`]: Snapshots [`env::vars_os()`] merged with `env_vars_overrides`
    ///   so `PATH` and [`Self::set`] entries are preserved.
    #[must_use]
    pub fn to_env_var_table(&self) -> EnvVarTable {
        match self {
            Self::Hermetic { env_vars, .. } => env_vars.clone(),
            Self::Inherit {
                env_vars_overrides, ..
            } => {
                let mut merged = env::vars_os().into_env_var_table();
                merged.extend(
                    env_vars_overrides
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone())),
                );
                merged
            }
        }
    }
}

// XMARK: Witness token to prevent direct creation of enum bypassing the constructor.

/// A zero-sized opaque witness token preventing direct construction of [`ExecEnv`]
/// variants outside [`HermeticExecContext::try_new`].
///
/// Restricting construction ensures external code cannot forge an [`ExecEnv::Hermetic`]
/// whose `home_dir` was never created on disk or whose OS baseline environment variables
/// are missing. Callers obtain an [`ExecEnv`] exclusively via
/// [`HermeticExecContext::try_new`].
///
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug)]
pub struct ExecEnvWitness {
    _private_inner: (),
}

impl ExecEnvWitness {
    /// Mints a witness token for [`HermeticExecContext::try_new`].
    ///
    /// Only modules inside `hermetic_exec_context` may mint this token after creating the
    /// backing temporary directories and seeding the baseline environment table. External
    /// callers should construct a context via [`HermeticExecContext::try_new`].
    ///
    /// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
    pub(in crate::core::script::hermetic_exec_context) const fn new() -> Self {
        Self { _private_inner: () }
    }
}

// XMARK: Elegant Constructor DSL.

/// Implements the `+`-only Elegant Constructor DSL for [`HermeticExecContextConfig`].
///
/// [`From<()>`] defines the single fail-closed default (`EnvPolicy::Hermetic` +
/// `PathPolicy::BinDirOnly`), and [`From<EnvPolicy>`], [`From<PathPolicy>`], [`Add`], and
/// [`AddAssign`] compose configurations for [`HermeticExecContext::try_new`].
///
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
mod impl_elegant_constructor_dsl_pattern {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    impl From<()> for HermeticExecContextConfig {
        fn from((): ()) -> Self {
            Self {
                env_policy: EnvPolicy::Hermetic,
                path_policy: PathPolicy::BinDirOnly,
            }
        }
    }

    impl From<EnvPolicy> for HermeticExecContextConfig {
        fn from(env_policy: EnvPolicy) -> Self {
            Self {
                env_policy,
                ..Self::from(())
            }
        }
    }

    impl From<PathPolicy> for HermeticExecContextConfig {
        fn from(path_policy: PathPolicy) -> Self {
            Self {
                path_policy,
                ..Self::from(())
            }
        }
    }

    impl Add<PathPolicy> for EnvPolicy {
        type Output = HermeticExecContextConfig;

        fn add(self, path_policy: PathPolicy) -> HermeticExecContextConfig {
            HermeticExecContextConfig {
                env_policy: self,
                path_policy,
            }
        }
    }

    impl Add<EnvPolicy> for PathPolicy {
        type Output = HermeticExecContextConfig;

        fn add(self, env_policy: EnvPolicy) -> HermeticExecContextConfig {
            HermeticExecContextConfig {
                env_policy,
                path_policy: self,
            }
        }
    }

    impl Add<EnvPolicy> for HermeticExecContextConfig {
        type Output = Self;

        fn add(mut self, env_policy: EnvPolicy) -> Self {
            self.env_policy = env_policy;
            self
        }
    }

    impl Add<PathPolicy> for HermeticExecContextConfig {
        type Output = Self;

        fn add(mut self, path_policy: PathPolicy) -> Self {
            self.path_policy = path_policy;
            self
        }
    }

    impl AddAssign<EnvPolicy> for HermeticExecContextConfig {
        fn add_assign(&mut self, env_policy: EnvPolicy) { self.env_policy = env_policy; }
    }

    impl AddAssign<PathPolicy> for HermeticExecContextConfig {
        fn add_assign(&mut self, path_policy: PathPolicy) {
            self.path_policy = path_policy;
        }
    }
}

#[cfg(test)]
mod tests_config {
    use super::*;

    #[test]
    fn test_from_unit_and_single_policy_defaults_are_fail_closed() {
        let strict = HermeticExecContextConfig::from(());
        assert_eq!(strict.env_policy, EnvPolicy::Hermetic);
        assert_eq!(strict.path_policy, PathPolicy::BinDirOnly);

        let inherit_only = HermeticExecContextConfig::from(EnvPolicy::Inherit);
        assert_eq!(inherit_only.env_policy, EnvPolicy::Inherit);
        assert_eq!(inherit_only.path_policy, PathPolicy::BinDirOnly);

        let system_path_only =
            HermeticExecContextConfig::from(PathPolicy::BinDirAndSystem);
        assert_eq!(system_path_only.env_policy, EnvPolicy::Hermetic);
        assert_eq!(system_path_only.path_policy, PathPolicy::BinDirAndSystem);
    }

    #[test]
    fn test_add_and_add_assign_dsl_combinations() {
        let env_plus_path = EnvPolicy::Inherit + PathPolicy::BinDirAndSystem;
        let path_plus_env = PathPolicy::BinDirAndSystem + EnvPolicy::Inherit;
        assert_eq!(
            env_plus_path,
            HermeticExecContextConfig {
                env_policy: EnvPolicy::Inherit,
                path_policy: PathPolicy::BinDirAndSystem,
            }
        );
        assert_eq!(env_plus_path, path_plus_env);

        // Chained `+` overrides on an existing config.
        let overridden = HermeticExecContextConfig::from(())
            + EnvPolicy::Inherit
            + PathPolicy::BinDirAndSystem;
        assert_eq!(overridden, env_plus_path);

        // In-place `+=` overrides on a mutable config.
        let mut cfg = HermeticExecContextConfig::from(());
        cfg += EnvPolicy::Inherit;
        assert_eq!(cfg.env_policy, EnvPolicy::Inherit);
        assert_eq!(cfg.path_policy, PathPolicy::BinDirOnly);

        cfg += PathPolicy::BinDirAndSystem;
        assert_eq!(cfg.path_policy, PathPolicy::BinDirAndSystem);
    }

    #[test]
    fn test_exec_env_inherit_to_env_var_table_merges_overrides() {
        let parent_snapshot = env::vars_os().into_env_var_table();
        let mut parent_iter = parent_snapshot.iter();
        let maybe_overridden_parent = parent_iter.next();
        let maybe_preserved_parent = parent_iter.next();

        let mut env_vars_overrides = EnvVarTable::default();
        if let Some((key, _)) = maybe_overridden_parent {
            env_vars_overrides.insert(key.clone(), "r3bl_override_val".to_owned());
        }
        let mut exec_env = ExecEnv::Inherit {
            env_vars_overrides,
            _witness: ExecEnvWitness::new(),
        };
        exec_env.set("R3BL_TEST_ADDED_KEY", "added_val");

        let table = exec_env.to_env_var_table();
        assert_eq!(
            table.get("R3BL_TEST_ADDED_KEY").map(String::as_str),
            Some("added_val")
        );
        if let Some((key, _)) = maybe_overridden_parent {
            assert_eq!(
                table.get(key).map(String::as_str),
                Some("r3bl_override_val")
            );
        }
        if let Some((key, val)) = maybe_preserved_parent {
            assert_eq!(table.get(key), Some(val));
        }
    }
}
