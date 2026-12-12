// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use std::ops::{Add, AddAssign};

/// A configuration for [`HermeticExecContext::try_new`] that controls how child process
/// environments are isolated.
///
/// Both of the following policies (scoped under [`env_policy`]) build the environment
/// variable table applied to each child process command, each controlling a separate part
/// of it:
///
/// - [`env_policy::General`] controls all environment variables other than `PATH` (clear
///   the parent environment and seed a quarantined baseline, or inherit the parent
///   environment).
/// - [`env_policy::Path`] always replaces `PATH` itself around
///   [`HermeticExecContext::bin_dir`].
///
/// # How to Use This
///
/// 1. Pass `()` (strictest baseline: [`env_policy::General::Hermetic`] +
///    [`env_policy::Path::BinDirOnly`]), an [`env_policy::General`], an
///    [`env_policy::Path`], or both combined with `+` to
///    [`HermeticExecContext::try_new`].
/// 2. It converts your input into this struct via the `From` / `+` / `+=` DSL.
/// 3. `try_new` resolves it directly into [`HermeticExecContext::env_vars`].
///
/// ```text
/// ┌────────────────────────────────────────────────────────────────────────────┐
/// │ Caller passes arg_config to HermeticExecContext::try_new(arg_config):      │
/// │   () | env_policy::General | env_policy::Path | General + Path             │
/// └──────────────────┬─────────────────────────────────────────────────────────┘
///                    │  From / + / += DSL
/// ┌──────────────────▼─────────────────────────────────────────────────────────┐
/// │ HermeticExecContextEnvConfig { general, path }                             │
/// └──────────────────┬─────────────────────────────────────────────────────────┘
///                    │  try_new resolves directly into env_vars
/// ┌──────────────────▼─────────────────────────────────────────────────────────┐
/// │ HermeticExecContext::env_vars (EnvVarTable)                                │
/// │   ├─ General::Hermetic ──► minimal OS baseline + PATH (creates home/, tmp/)│
/// │   └─ General::Inherit  ──► snapshot of parent env + overridden PATH        │
/// └────────────────────────────────────────────────────────────────────────────┘
/// ```
///
/// # Examples
///
/// ```
/// use r3bl_tui::{HermeticExecContextEnvConfig, env_policy};
///
/// // Strictest baseline (`env_policy::General::Hermetic` + `env_policy::Path::BinDirOnly`).
/// let strict: HermeticExecContextEnvConfig = ().into();
/// assert_eq!(strict.general, env_policy::General::Hermetic);
/// assert_eq!(strict.path, env_policy::Path::BinDirOnly);
///
/// // Relax one policy while keeping the other at the strictest baseline.
/// let inherit_env: HermeticExecContextEnvConfig = env_policy::General::Inherit.into();
/// assert_eq!(inherit_env.general, env_policy::General::Inherit);
/// assert_eq!(inherit_env.path, env_policy::Path::BinDirOnly);
///
/// let with_system_path: HermeticExecContextEnvConfig =
///     env_policy::Path::BinDirAndSystem.into();
/// assert_eq!(with_system_path.general, env_policy::General::Hermetic);
/// assert_eq!(with_system_path.path, env_policy::Path::BinDirAndSystem);
///
/// // Combine both policies with `+` (commutative).
/// let both = env_policy::General::Inherit + env_policy::Path::BinDirAndSystem;
/// assert_eq!(
///     both,
///     env_policy::Path::BinDirAndSystem + env_policy::General::Inherit
/// );
/// ```
///
/// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
/// [`HermeticExecContext::env_vars`]: crate::HermeticExecContext::env_vars
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HermeticExecContextEnvConfig {
    /// Whether child processes clear or inherit parent environment variables other than
    /// `PATH`.
    pub general: env_policy::General,

    /// How `PATH` is constructed from [`HermeticExecContext::bin_dir`].
    ///
    /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
    pub path: env_policy::Path,
}

/// Environment variable isolation policies for [`HermeticExecContextEnvConfig`].
///
/// Groups two independent policy enums under one namespace: [`env_policy::General`] (all
/// env vars other than `PATH`) and [`env_policy::Path`] (`PATH` itself).
pub mod env_policy {
    /// An input policy telling [`HermeticExecContext::try_new`] whether to clear or
    /// inherit the parent process's environment (other than `PATH`) when building
    /// [`HermeticExecContext::env_vars`].
    ///
    /// [`HermeticExecContext::env_vars`]: crate::HermeticExecContext::env_vars
    /// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum General {
        /// Clears inherited parent process environment variables and seeds a
        /// deterministic OS baseline pointing into disposable `home/` and `tmp/`
        /// subfolders inside [`HermeticExecContext::temp_dir`]:
        ///
        /// - 🐧 **Linux** & 🍎 **macOS**: `HOME`, `TMPDIR`, `XDG_CONFIG_HOME`,
        ///   `XDG_DATA_HOME`, `XDG_CACHE_HOME`, `USER="hermetic"`, `LOGNAME="hermetic"`,
        ///   and `PATH`.
        /// - 🪟 **Windows**: `USERPROFILE`, `TEMP`, `TMP`, `USERNAME="hermetic"`,
        ///   `SystemRoot`, `ComSpec`, `PATHEXT`, and `PATH`.
        ///
        /// [`HermeticExecContext::temp_dir`]: crate::HermeticExecContext::temp_dir
        Hermetic,

        /// Snapshots the parent process's environment variables at construction time and
        /// overrides `PATH` (per [`Path`]) plus any keys subsequently changed via
        /// [`HermeticExecContext::set_env_var`] or
        /// [`HermeticExecContext::remove_env_var`].
        ///
        /// [`HermeticExecContext::remove_env_var`]:
        ///     crate::HermeticExecContext::remove_env_var
        /// [`HermeticExecContext::set_env_var`]: crate::HermeticExecContext::set_env_var
        Inherit,
    }

    /// An input policy telling [`HermeticExecContext::try_new`] how to construct `PATH`
    /// from [`HermeticExecContext::bin_dir`].
    ///
    /// # Why `PATH` Is Separate
    ///
    /// [`General`] (all other environment variables) and `PATH` (which executables a
    /// child process can discover) vary independently:
    ///
    /// 1. **Inherit env, seal `PATH` ([`General::Inherit`] + [`Path::BinDirOnly`]):**
    ///    Isolated `cargo test` child processes need parent process test-runner variables
    ///    (`RUST_BACKTRACE`, `LLVM_PROFILE_FILE`), while hiding host `/usr/bin` (`sudo`,
    ///    `apt-get`) and `~/.cargo/bin` (`rustup`, `cargo`).
    /// 2. **Wipe env, choose `PATH` ([`General::Hermetic`] + [`Path::BinDirAndSystem`]
    ///    vs. [`Path::BinDirOnly`]):** Shell scripts need core OS commands (`sh`, `env`,
    ///    `pwd` via [`Path::BinDirAndSystem`]), whereas standalone native binaries need
    ///    only [`HermeticExecContext::bin_dir`] ([`Path::BinDirOnly`]).
    ///
    /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
    /// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Path {
        /// Replaces `PATH` with [`HermeticExecContext::bin_dir`] plus minimal OS system
        /// directories (`/usr/bin:/bin` on Unix; `<SystemRoot>\System32;<SystemRoot>` on
        /// Windows), excluding user toolchain directories (`~/.cargo/bin`,
        /// `~/.local/bin`, shims).
        ///
        /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
        BinDirAndSystem,

        /// Replaces `PATH` strictly with [`HermeticExecContext::bin_dir`] on Unix, or
        /// `<bin_dir>;<SystemRoot>\System32` on Windows (`System32` provides
        /// `conhost.exe` required by Windows [`ConPTY`] while excluding all user and
        /// toolchain paths).
        ///
        /// [`ConPTY`]:
        ///     https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
        /// [`HermeticExecContext::bin_dir`]: crate::HermeticExecContext::bin_dir
        BinDirOnly,
    }
}

// XMARK: Elegant Constructor DSL.

/// Implements the `+`-only Elegant Constructor DSL for [`HermeticExecContextEnvConfig`].
///
/// [`From<()>`] defines the single strictest baseline (`env_policy::General::Hermetic` +
/// `env_policy::Path::BinDirOnly`), and [`From<env_policy::General>`],
/// [`From<env_policy::Path>`], [`Add`], and [`AddAssign`] compose configurations for
/// [`HermeticExecContext::try_new`].
///
/// [`HermeticExecContext::try_new`]: crate::HermeticExecContext::try_new
mod impl_elegant_constructor_dsl_pattern {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    impl From<()> for HermeticExecContextEnvConfig {
        fn from((): ()) -> Self {
            Self {
                general: env_policy::General::Hermetic,
                path: env_policy::Path::BinDirOnly,
            }
        }
    }

    impl From<env_policy::General> for HermeticExecContextEnvConfig {
        fn from(general: env_policy::General) -> Self {
            Self {
                general,
                ..Self::from(())
            }
        }
    }

    impl From<env_policy::Path> for HermeticExecContextEnvConfig {
        fn from(path: env_policy::Path) -> Self {
            Self {
                path,
                ..Self::from(())
            }
        }
    }

    impl Add<env_policy::Path> for env_policy::General {
        type Output = HermeticExecContextEnvConfig;

        fn add(self, path: env_policy::Path) -> HermeticExecContextEnvConfig {
            HermeticExecContextEnvConfig {
                general: self,
                path,
            }
        }
    }

    impl Add<env_policy::General> for env_policy::Path {
        type Output = HermeticExecContextEnvConfig;

        fn add(self, general: env_policy::General) -> HermeticExecContextEnvConfig {
            HermeticExecContextEnvConfig {
                general,
                path: self,
            }
        }
    }

    impl Add<env_policy::General> for HermeticExecContextEnvConfig {
        type Output = Self;

        fn add(mut self, general: env_policy::General) -> Self {
            self.general = general;
            self
        }
    }

    impl Add<env_policy::Path> for HermeticExecContextEnvConfig {
        type Output = Self;

        fn add(mut self, path: env_policy::Path) -> Self {
            self.path = path;
            self
        }
    }

    impl AddAssign<env_policy::General> for HermeticExecContextEnvConfig {
        fn add_assign(&mut self, general: env_policy::General) { self.general = general; }
    }

    impl AddAssign<env_policy::Path> for HermeticExecContextEnvConfig {
        fn add_assign(&mut self, path: env_policy::Path) { self.path = path; }
    }
}

#[cfg(test)]
mod tests_config {
    use super::*;

    #[test]
    fn test_from_unit_and_single_policy_defaults_are_fail_closed() {
        let strict = HermeticExecContextEnvConfig::from(());
        assert_eq!(strict.general, env_policy::General::Hermetic);
        assert_eq!(strict.path, env_policy::Path::BinDirOnly);

        let inherit_only =
            HermeticExecContextEnvConfig::from(env_policy::General::Inherit);
        assert_eq!(inherit_only.general, env_policy::General::Inherit);
        assert_eq!(inherit_only.path, env_policy::Path::BinDirOnly);

        let system_path_only =
            HermeticExecContextEnvConfig::from(env_policy::Path::BinDirAndSystem);
        assert_eq!(system_path_only.general, env_policy::General::Hermetic);
        assert_eq!(system_path_only.path, env_policy::Path::BinDirAndSystem);
    }

    #[test]
    fn test_add_and_add_assign_dsl_combinations() {
        let env_plus_path =
            env_policy::General::Inherit + env_policy::Path::BinDirAndSystem;
        let path_plus_env =
            env_policy::Path::BinDirAndSystem + env_policy::General::Inherit;
        assert_eq!(
            env_plus_path,
            HermeticExecContextEnvConfig {
                general: env_policy::General::Inherit,
                path: env_policy::Path::BinDirAndSystem,
            }
        );
        assert_eq!(env_plus_path, path_plus_env);

        // Chained `+` overrides on an existing config.
        let overridden = HermeticExecContextEnvConfig::from(())
            + env_policy::General::Inherit
            + env_policy::Path::BinDirAndSystem;
        assert_eq!(overridden, env_plus_path);

        // In-place `+=` overrides on a mutable config.
        let mut cfg = HermeticExecContextEnvConfig::from(());
        cfg += env_policy::General::Inherit;
        assert_eq!(cfg.general, env_policy::General::Inherit);
        assert_eq!(cfg.path, env_policy::Path::BinDirOnly);

        cfg += env_policy::Path::BinDirAndSystem;
        assert_eq!(cfg.path, env_policy::Path::BinDirAndSystem);
    }
}
