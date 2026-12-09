// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{HermeticExecContextEnvConfig, constants, env_helpers, env_policy};
use crate::{EnvVarTable, FilePermissionsError, TempDir, TempDirChildPath,
            TempDirChildPathError, TempDirError, TempDirSubdirError, TokioCommand,
            VarsOsExt, try_create_temp_dir, try_set_file_executable,
            try_write_exec_file_using_flock2};
use std::{env, ffi::OsStr, path::PathBuf, process::Command};

/// An [RAII] execution context for [`std::process::Command`] and [`TokioCommand`] that
/// owns a temporary directory layout and resolved [`EnvVarTable`].
///
/// # Why use this?
///
/// - Avoids parent-process [`std::env::set_current_dir`] races (unlike
///   [`try_create_temp_dir_and_cd!`]) by isolating each command's working directory to a
///   temporary directory across concurrent Tokio tasks or parallel test threads.
/// - Isolates `PATH`, `HOME`, `TMPDIR`, and XDG paths based on [`env_policy::General`]
///   and [`env_policy::Path`] configured at creation time.
///
/// # What it can't do
///
/// It does not spawn, await, or terminate child processes, bind command lifetimes to
/// `&self`, or enforce OS or kernel sandboxing on direct host path or network access.
/// This is not a sandbox in the same vein as [`bubblewrap`] or [`systemd-nspawn`].
///
/// # How to use it
///
/// 1. Construct an instance using [`Self::try_new`].
///     - You can pass the following arguments to the constructor:
///         - `()` for the strictest config which is [`env_policy::General::Hermetic`] `+`
///           [`env_policy::Path::BinDirOnly`]. This is the baseline.
///         - A single policy. The omitted one falls back to the baseline.
///         - A combo of policies with `+` operator.
///         - See [`HermeticExecContextEnvConfig`] for details and examples.
///     - The constructor does the following:
///         - Creates [`Self::temp_dir`], which contains [`Self::current_working_dir`] and
///           [`Self::bin_dir`]. For [`env_policy::General::Hermetic`] it also creates
///           [`constants::HOME_DIR_NAME`], [`constants::TMP_DIR_NAME`], and (on Unix)
///           `xdg_*`.
///         - Resolves [`Self::env_vars`] immediately (either the hermetic OS baseline or
///           a snapshot of the parent environment, with `PATH` overridden per
///           [`env_policy::Path`]).
///
/// 2. Optionally write executables or create subdirectories inside [`Self::temp_dir`]:
///     - [`Self::try_write_exec_file`] writes an executable file into [`Self::bin_dir`].
///     - [`TempDir::try_create_subdir`] creates subdirectories inside [`Self::temp_dir`].
///
/// 3. Inspect or tweak [`Self::env_vars`] via [`Self::get_env_var`],
///    [`Self::set_env_var`], and [`Self::remove_env_var`].
///
/// 4. Create or configure a command (process builder):
///     - Call [`Self::tokio_command`] or [`Self::std_command`] to create a new command
///       pre-populated with [`Self::get_current_working_dir`] and [`Self::env_vars`].
///     - Or call [`Self::apply_env_to_tokio_command`] /
///       [`Self::apply_env_to_std_command`] to apply only the environment to an existing
///       command.
///
/// 5. Execute the command (for example via [`Run::run`] or [`Command::output`]), and
///    **keep this context in scope until the child process exits**. When it goes out of
///    scope it automatically deletes [`Self::get_temp_dir`].
///
/// # Construction & Encapsulation
///
/// All fields are private so callers must construct this struct via [`Self::try_new`]
/// (direct construction outside this module is rejected by the compiler) and cannot swap
/// `temp_dir`, `current_working_dir`, `bin_dir`, `maybe_home_dir`, or `env_vars` out from
/// under each other after `PATH` and quarantined subdirectories have been created.
///
/// # Windows Case-Insensitive Environment Keys
///
/// On Windows, environment variable names are case-insensitive (`Path`, `PATH`, and
/// `path` all refer to the same OS variable), and different shells return different
/// casings from [`std::env::vars_os`] (for example, PowerShell typically yields `"Path"`
/// while Git Bash or CI runners often yield `"PATH"`). Because [`EnvVarTable`] is a
/// case-sensitive hash map, inserting `"PATH"` alongside an inherited `"Path"` would
/// leave both spellings in the map and let arbitrary hash iteration order decide which
/// value wins when [`Command::envs`] runs.
///
/// To prevent duplicate case variants while preserving Windows's native key casing
/// (matching Rust's [`std::process::Command`] behavior on Windows):
///
/// - [`Self::set_env_var`] matches existing keys case-insensitively on Windows and
///   updates the value in place (keeping the original casing), or inserts the new key if
///   absent.
/// - [`Self::get_env_var`] and [`Self::remove_env_var`] match keys case-insensitively on
///   Windows.
/// - On Unix (`#[cfg(not(windows))]`), all three compile to direct case-sensitive
///   [`EnvVarTable`] operations with zero overhead.
///
/// # Examples
///
/// Create a new command with a cleared env and staged script.
///
/// ```no_run
/// use r3bl_tui::{HermeticExecContext, Run, env_policy};
///
/// async fn example() -> miette::Result<()> {
///     // Clears parent env (baseline) and sets PATH to `bin_dir` + OS system dirs.
///     let mut ctx = HermeticExecContext::try_new(env_policy::Path::BinDirAndSystem)?;
///     ctx.try_write_exec_file("greet", "#!/bin/sh\necho \"hello $TARGET\"\n")?;
///     ctx.set_env_var("TARGET", "world");
///
///     // Resolves `greet` from `bin_dir` and runs it in `current_working_dir`.
///     let stdout = ctx.tokio_command("greet").run().await?;
///     assert_eq!(stdout, b"hello world\n");
///     Ok(())
/// }
/// ```
///
/// Apply the context's environment to an existing [`Command`].
///
/// ```no_run
/// use r3bl_tui::{
///     HermeticExecContext, env_policy, is_isolated_process, spawn_isolated_process_with,
/// };
///
/// // #[test]
/// fn test_with_isolated_path() {
///     // Self-re-exec path.
///     if is_isolated_process() {
///         // Child inherits parent test-runner env, receives overrides, and sees only
///         // `bin_dir` on `PATH` (hiding host toolchains).
///         assert_eq!(std::env::var("MY_IPC_KEY").as_deref(), Ok("1"));
///         return;
///     }
///
///     // Self-exec path.
///     let mut ctx = HermeticExecContext::try_new(env_policy::General::Inherit).unwrap();
///     ctx.set_env_var("MY_IPC_KEY", "1");
///
///     // `spawn_isolated_process_with` creates the `Command`; apply `ctx`'s env to it.
///     let output = spawn_isolated_process_with("test_with_isolated_path", |cmd| {
///         ctx.apply_env_to_std_command(cmd);
///     });
///     assert!(output.status.success());
/// }
/// ```
///
/// [`bubblewrap`]: https://github.com/containers/bubblewrap
/// [`Command::envs`]: std::process::Command::envs
/// [`Command::output`]: std::process::Command::output
/// [`Run::run`]: crate::Run::run
/// [`systemd-nspawn`]:
///     https://www.freedesktop.org/software/systemd/man/systemd-nspawn.html
/// [`try_create_temp_dir_and_cd!`]: macro@crate::try_create_temp_dir_and_cd
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
#[derive(Debug)]
pub struct HermeticExecContext {
    /// Root temporary directory owned by this context and deleted on [`Drop`].
    temp_dir: TempDir,

    /// Subdirectory ([`constants::CURRENT_WORKING_DIR_NAME`]) inside [`Self::temp_dir`],
    /// set as the working directory on commands created by [`Self::tokio_command`] and
    /// [`Self::std_command`].
    current_working_dir: TempDirChildPath,

    /// Subdirectory ([`constants::BIN_DIR_NAME`]) inside [`Self::temp_dir`] where staged
    /// scripts and binaries are installed.
    bin_dir: TempDirChildPath,

    /// Quarantined `home/` subdirectory inside [`Self::temp_dir`] when constructed with
    /// [`env_policy::General::Hermetic`], or [`None`] for
    /// [`env_policy::General::Inherit`].
    maybe_home_dir: Option<TempDirChildPath>,

    /// Final resolved child-process environment variable table built by
    /// [`Self::try_new`] from [`HermeticExecContextEnvConfig`].
    env_vars: EnvVarTable,
}

/// Construction
impl HermeticExecContext {
    /// Creates a disposable temporary directory layout and constructs an execution
    /// context from `arg_config`.
    ///
    /// Accepts `()` (strictest baseline: [`env_policy::General::Hermetic`] +
    /// [`env_policy::Path::BinDirOnly`]), a single [`env_policy::General`] or
    /// [`env_policy::Path`], or both combined with `+` (see
    /// [`HermeticExecContextEnvConfig`]).
    ///
    /// # Errors
    ///
    /// Returns [`HermeticExecContextError`] if creating the container [`TempDir`], any
    /// subdirectory, or the `PATH` string fails.
    pub fn try_new(
        arg_config: impl Into<HermeticExecContextEnvConfig>,
    ) -> Result<Self, HermeticExecContextError> {
        let HermeticExecContextEnvConfig { general, path } = arg_config.into();

        let temp_dir =
            try_create_temp_dir().map_err(HermeticExecContextError::CreateTempDir)?;

        let current_working_dir = temp_dir
            .try_create_subdir(constants::CURRENT_WORKING_DIR_NAME)
            .map_err(HermeticExecContextError::CreateSubdir)?;

        let bin_dir = temp_dir
            .try_create_subdir(constants::BIN_DIR_NAME)
            .map_err(HermeticExecContextError::CreateSubdir)?;

        let path_value = env_helpers::try_build_path_value(path, bin_dir.as_path())?;

        let (maybe_home_dir, env_vars) = match general {
            env_policy::General::Hermetic => {
                let (home_dir, env_vars) =
                    env_helpers::try_build_hermetic_baseline(&temp_dir)?;
                (Some(home_dir), env_vars)
            }

            env_policy::General::Inherit => (None, env::vars_os().into_env_var_table()),
        };

        let mut ctx = Self {
            temp_dir,
            current_working_dir,
            bin_dir,
            maybe_home_dir,
            env_vars,
        };
        ctx.set_env_var(constants::ENV_KEY_PATH, path_value);

        Ok(ctx)
    }
}

/// Accessors & Environment Variables
impl HermeticExecContext {
    /// Returns a read-only reference to the root [`TempDir`] owned by this context.
    #[must_use]
    pub fn get_temp_dir(&self) -> &TempDir { &self.temp_dir }

    /// Returns a read-only reference to the `cwd/` subdirectory inside
    /// [`Self::get_temp_dir`].
    #[must_use]
    pub fn get_current_working_dir(&self) -> &TempDirChildPath {
        &self.current_working_dir
    }

    /// Returns a read-only reference to the `bin/` subdirectory inside
    /// [`Self::get_temp_dir`].
    #[must_use]
    pub fn get_bin_dir(&self) -> &TempDirChildPath { &self.bin_dir }

    /// Returns the quarantined `home/` subdirectory inside [`Self::get_temp_dir`] when
    /// constructed with [`env_policy::General::Hermetic`], or [`None`] for
    /// [`env_policy::General::Inherit`].
    #[must_use]
    pub fn get_home_dir(&self) -> Option<&TempDirChildPath> {
        self.maybe_home_dir.as_ref()
    }

    /// Returns a read-only reference to the resolved [`EnvVarTable`] owned by this
    /// context.
    #[must_use]
    pub fn get_env_vars(&self) -> &EnvVarTable { &self.env_vars }

    /// Looks up `key` in [`Self::env_vars`].
    ///
    /// See [Windows Case-Insensitive Environment Keys] for platform key-matching
    /// semantics.
    ///
    /// [Windows Case-Insensitive Environment Keys]:
    ///     Self#windows-case-insensitive-environment-keys
    #[must_use]
    pub fn get_env_var(&self, key: &str) -> Option<&str> {
        env_helpers::get_env_var(&self.env_vars, key)
    }

    /// Inserts or overrides an environment variable in [`Self::env_vars`].
    ///
    /// See [Windows Case-Insensitive Environment Keys] for platform key-matching
    /// semantics.
    ///
    /// [Windows Case-Insensitive Environment Keys]:
    ///     Self#windows-case-insensitive-environment-keys
    pub fn set_env_var(
        &mut self,
        arg_key: impl Into<String>,
        arg_val: impl Into<String>,
    ) {
        env_helpers::set_env_var(&mut self.env_vars, arg_key.into(), arg_val.into());
    }

    /// Removes `key` from [`Self::env_vars`] and returns its previous value, if present.
    ///
    /// See [Windows Case-Insensitive Environment Keys] for platform key-matching
    /// semantics.
    ///
    /// [Windows Case-Insensitive Environment Keys]:
    ///     Self#windows-case-insensitive-environment-keys
    pub fn remove_env_var(&mut self, key: &str) -> Option<String> {
        env_helpers::remove_env_var(&mut self.env_vars, key)
    }
}

/// Staging Executables
impl HermeticExecContext {
    /// Writes `bytes` (either [`UTF-8`] script text or raw binary bytes) to `file_name`
    /// inside [`Self::bin_dir`] and marks the file executable via
    /// [`try_set_file_executable`].
    ///
    /// Pass a relative filename contained inside [`Self::bin_dir`] (no `..`, absolute, or
    /// drive-prefixed paths), using the exact name expected by the host OS (for example,
    /// append [`std::env::consts::EXE_SUFFIX`] for native binaries on Windows).
    ///
    /// # Errors
    ///
    /// Returns [`HermeticExecContextError::InvalidChildPath`] if `file_name` escapes
    /// [`Self::bin_dir`], [`HermeticExecContextError::WriteStagedFile`] if writing fails,
    /// or [`HermeticExecContextError::SetExecutable`] if setting executable permissions
    /// fails.
    ///
    /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
    pub fn try_write_exec_file(
        &self,
        file_name: impl AsRef<str>,
        bytes: impl AsRef<[u8]>,
    ) -> Result<TempDirChildPath, HermeticExecContextError> {
        let canonical_file_path = self
            .bin_dir
            .try_join(file_name.as_ref())
            .map_err(HermeticExecContextError::InvalidChildPath)?;

        try_write_exec_file_using_flock2(&canonical_file_path, bytes.as_ref()).map_err(
            |src_err| HermeticExecContextError::WriteStagedFile {
                path: canonical_file_path.as_path_buf(),
                src_err,
            },
        )?;

        try_set_file_executable(&canonical_file_path).map_err(|src_err| {
            HermeticExecContextError::SetExecutable {
                path: canonical_file_path.as_path_buf(),
                src_err,
            }
        })?;

        Ok(canonical_file_path)
    }
}

/// Creating & Configuring Commands
impl HermeticExecContext {
    /// Replaces `cmd`'s entire environment with [`Self::env_vars`] via
    /// [`Command::env_clear`] + [`Command::envs`] without changing its current working
    /// directory (for callers such as [`spawn_isolated_process_with`] that preserve the
    /// parent's working directory).
    ///
    /// Because this calls [`Command::env_clear`], any environment variables previously
    /// staged on `cmd` are discarded. Apply this before layering command-specific
    /// [`Command::env`] overrides.
    ///
    /// [`spawn_isolated_process_with`]: crate::spawn_isolated_process_with
    pub fn apply_env_to_std_command(&self, cmd: &mut Command) {
        cmd.env_clear();
        cmd.envs(&self.env_vars);
    }

    /// Replaces `cmd`'s entire environment with [`Self::env_vars`] via
    /// [`TokioCommand::env_clear`] + [`TokioCommand::envs`] without changing its current
    /// working directory.
    ///
    /// Because this calls [`TokioCommand::env_clear`], any environment variables
    /// previously staged on `cmd` are discarded. Apply this before layering
    /// command-specific [`TokioCommand::env`] overrides.
    pub fn apply_env_to_tokio_command(&self, cmd: &mut TokioCommand) {
        cmd.env_clear();
        cmd.envs(&self.env_vars);
    }

    /// Creates a [`TokioCommand`] configured with
    /// `current_dir(&self.current_working_dir)` and [`Self::env_vars`] (ready for
    /// [`Run::run`]).
    ///
    /// [`Run::run`]: crate::Run::run
    #[must_use]
    pub fn tokio_command(&self, program: impl AsRef<OsStr>) -> TokioCommand {
        let mut cmd = TokioCommand::new(program);
        cmd.current_dir(&self.current_working_dir);
        self.apply_env_to_tokio_command(&mut cmd);
        cmd
    }

    /// Creates a [`std::process::Command`] configured with
    /// `current_dir(&self.current_working_dir)` and [`Self::env_vars`].
    #[must_use]
    pub fn std_command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(&self.current_working_dir);
        self.apply_env_to_std_command(&mut cmd);
        cmd
    }
}

/// Typed errors returned while constructing a [`HermeticExecContext`] or staging
/// directories and executables inside it.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum HermeticExecContextError {
    /// Failed to create the disposable [`TempDir`] container folder
    /// ([`HermeticExecContext::temp_dir`]).
    ///
    /// [`TempDir`]: crate::TempDir
    #[error("Failed to create temporary directory for hermetic execution context")]
    CreateTempDir(#[source] TempDirError),

    /// Failed to create a subdirectory inside [`HermeticExecContext::temp_dir`].
    #[error(transparent)]
    #[diagnostic(transparent)]
    CreateSubdir(TempDirSubdirError),

    /// Rejected a path that escapes [`HermeticExecContext::temp_dir`].
    #[error(transparent)]
    #[diagnostic(transparent)]
    InvalidChildPath(TempDirChildPathError),

    /// Failed to write a staged binary or script into [`HermeticExecContext::bin_dir`].
    #[error("Failed to write staged file '{}'", path.display())]
    WriteStagedFile {
        /// Destination file path inside [`HermeticExecContext::bin_dir`].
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

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::Run;
    use std::{fs, path::Path};

    fn collect_cmd_envs(cmd: &Command) -> Vec<(String, Option<String>)> {
        cmd.get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|val| val.to_string_lossy().into_owned()),
                )
            })
            .collect()
    }

    #[test]
    fn test_hermetic_bin_dir_and_system_isolates_dirs_and_clears_ambient_env() {
        let temp_path: PathBuf;
        {
            let mut ctx =
                HermeticExecContext::try_new(env_policy::Path::BinDirAndSystem).unwrap();
            ctx.set_env_var("TEST_INIT_KEY", "init_val");

            temp_path = ctx.temp_dir.to_path_buf();
            assert!(ctx.current_working_dir.is_dir());
            assert!(ctx.bin_dir.is_dir());
            assert!(ctx.get_home_dir().is_some_and(TempDirChildPath::is_dir));

            ctx.set_env_var("TEST_POST_KEY", "post_val");
            assert_eq!(ctx.get_env_var("TEST_INIT_KEY"), Some("init_val"));
            assert_eq!(ctx.get_env_var("TEST_POST_KEY"), Some("post_val"));
            assert_eq!(
                ctx.remove_env_var("TEST_POST_KEY").as_deref(),
                Some("post_val")
            );
            assert_eq!(ctx.get_env_var("TEST_POST_KEY"), None);

            let path_val = ctx
                .get_env_var(constants::ENV_KEY_PATH)
                .unwrap_or_else(|| panic!("Expected PATH in hermetic baseline"));
            let path_entries: Vec<PathBuf> = env::split_paths(path_val).collect();

            #[cfg(unix)]
            {
                assert_eq!(
                    path_entries,
                    vec![
                        ctx.bin_dir.as_path_buf(),
                        PathBuf::from("/usr/bin"),
                        PathBuf::from("/bin"),
                    ]
                );
                assert_eq!(
                    ctx.get_env_var(constants::ENV_KEY_USER),
                    Some(constants::HERMETIC_USER_VALUE)
                );
                assert_eq!(
                    ctx.get_env_var(constants::ENV_KEY_LOGNAME),
                    Some(constants::HERMETIC_USER_VALUE)
                );
                for key in [
                    constants::ENV_KEY_HOME,
                    constants::ENV_KEY_TMPDIR,
                    constants::ENV_KEY_XDG_CONFIG_HOME,
                    constants::ENV_KEY_XDG_DATA_HOME,
                    constants::ENV_KEY_XDG_CACHE_HOME,
                ] {
                    assert!(
                        ctx.get_env_var(key)
                            .is_some_and(|dir| Path::new(dir).is_dir()),
                        "Expected existing quarantined directory for {key}"
                    );
                }
            }

            #[cfg(windows)]
            {
                let system_root = env_helpers::resolve_windows_system_root();
                let system32 = system_root.join(constants::WINDOWS_SYSTEM32_SUBDIR);
                assert_eq!(
                    path_entries,
                    vec![ctx.bin_dir.as_path_buf(), system32, system_root]
                );
                assert_eq!(
                    ctx.get_env_var(constants::ENV_KEY_USERNAME),
                    Some(constants::HERMETIC_USER_VALUE)
                );
                for key in [
                    constants::ENV_KEY_USERPROFILE,
                    constants::ENV_KEY_TEMP,
                    constants::ENV_KEY_TMP,
                ] {
                    assert!(
                        ctx.get_env_var(key)
                            .is_some_and(|dir| Path::new(dir).is_dir()),
                        "Expected existing quarantined directory for {key}"
                    );
                }
                for key in [
                    constants::ENV_KEY_SYSTEM_ROOT,
                    constants::ENV_KEY_COMSPEC,
                    constants::ENV_KEY_PATHEXT,
                ] {
                    assert!(
                        ctx.get_env_var(key).is_some_and(|val| !val.is_empty()),
                        "Expected non-empty baseline env var {key}"
                    );
                }
            }
        }

        // Dropping `HermeticExecContext` removes its temporary directory.
        assert!(!temp_path.exists());
    }

    #[test]
    fn test_hermetic_command_builders_populate_env_on_all_platforms() {
        let mut ctx = HermeticExecContext::try_new(()).unwrap();
        ctx.set_env_var("TEST_INIT_KEY", "init_val");
        ctx.set_env_var("TEST_POST_KEY", "post_val");

        let hermetic_std_cmd = ctx.std_command("dummy");
        let hermetic_tokio_cmd = ctx.tokio_command("dummy");
        for cmd_envs in [
            collect_cmd_envs(&hermetic_std_cmd),
            collect_cmd_envs(hermetic_tokio_cmd.as_std()),
        ] {
            assert!(
                cmd_envs
                    .contains(&("TEST_INIT_KEY".to_owned(), Some("init_val".to_owned())))
            );
            assert!(
                cmd_envs
                    .contains(&("TEST_POST_KEY".to_owned(), Some("post_val".to_owned())))
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_staged_script_executes_in_current_working_dir_without_mutating_process_cwd()
     {
        let parent_cwd_before = env::current_dir().unwrap();
        let ctx =
            HermeticExecContext::try_new(env_policy::Path::BinDirAndSystem).unwrap();

        ctx.try_write_exec_file(
            "my-tool",
            "#!/bin/sh\necho \"cwd=$(pwd)\"\necho \"user=$USER\"\necho \"home=$HOME\"\n",
        )
        .unwrap();

        let stdout_bytes = ctx.tokio_command("my-tool").run().await.unwrap();
        let stdout = String::from_utf8(stdout_bytes).unwrap();
        let expected_cwd = fs::canonicalize(&ctx.current_working_dir).unwrap();
        let expected_home = ctx
            .get_home_dir()
            .expect("Expected quarantined home_dir in Hermetic mode");

        assert!(
            stdout.contains(&format!("cwd={}", expected_cwd.display())),
            "Expected child process cwd in current_working_dir, got:\n{stdout}"
        );
        assert!(
            stdout.contains("user=hermetic"),
            "Expected synthetic USER=hermetic, got:\n{stdout}"
        );
        assert!(
            stdout.contains(&format!("home={}", expected_home.display())),
            "Expected quarantined HOME, got:\n{stdout}"
        );

        // Parent process current working directory must remain completely untouched.
        assert_eq!(env::current_dir().unwrap(), parent_cwd_before);
    }

    #[test]
    fn test_inherit_policy_with_bin_dir_only_path_and_command_builders() {
        let parent_snapshot = env::vars_os().into_env_var_table();
        let maybe_non_path_parent = parent_snapshot
            .iter()
            .find(|(k, _)| !k.eq_ignore_ascii_case(constants::ENV_KEY_PATH));

        let mut ctx = HermeticExecContext::try_new(env_policy::General::Inherit).unwrap();
        ctx.set_env_var("CUSTOM_KEY", "val");

        assert!(ctx.get_home_dir().is_none());
        if let Some((parent_key, parent_val)) = maybe_non_path_parent {
            assert_eq!(ctx.get_env_var(parent_key), Some(parent_val.as_str()));
        }

        ctx.set_env_var("EXTRA_KEY", "extra");

        // Verify both `std_command` and `tokio_command` set `current_working_dir` and
        // overrides.
        let std_cmd = ctx.std_command("dummy");
        assert_eq!(
            std_cmd.get_current_dir(),
            Some(ctx.current_working_dir.as_path())
        );

        let tokio_cmd = ctx.tokio_command("dummy");
        assert_eq!(
            tokio_cmd.as_std().get_current_dir(),
            Some(ctx.current_working_dir.as_path())
        );

        // Verify `apply_env_to_*` methods preserve an unset current working directory.
        let mut env_only_std_cmd = Command::new("dummy");
        ctx.apply_env_to_std_command(&mut env_only_std_cmd);
        assert_eq!(env_only_std_cmd.get_current_dir(), None);

        let mut env_only_tokio_cmd = TokioCommand::new("dummy");
        ctx.apply_env_to_tokio_command(&mut env_only_tokio_cmd);
        assert_eq!(env_only_tokio_cmd.as_std().get_current_dir(), None);

        for envs in [
            collect_cmd_envs(&std_cmd),
            collect_cmd_envs(tokio_cmd.as_std()),
            collect_cmd_envs(&env_only_std_cmd),
            collect_cmd_envs(env_only_tokio_cmd.as_std()),
        ] {
            assert!(envs.contains(&("CUSTOM_KEY".to_owned(), Some("val".to_owned()))));
            assert!(envs.contains(&("EXTRA_KEY".to_owned(), Some("extra".to_owned()))));

            let path_matches: Vec<&String> = envs
                .iter()
                .filter_map(|(k, v)| {
                    #[cfg(windows)]
                    let is_path = k.eq_ignore_ascii_case(constants::ENV_KEY_PATH);
                    #[cfg(not(windows))]
                    let is_path = k == constants::ENV_KEY_PATH;
                    is_path.then_some(v.as_ref()).flatten()
                })
                .collect();
            assert_eq!(
                path_matches.len(),
                1,
                "Expected exactly one PATH entry (no duplicate case variants)"
            );
            let path_entries: Vec<PathBuf> = env::split_paths(path_matches[0]).collect();

            #[cfg(unix)]
            assert_eq!(path_entries, vec![ctx.bin_dir.as_path_buf()]);

            #[cfg(windows)]
            {
                let system32 = env_helpers::resolve_windows_system_root()
                    .join(constants::WINDOWS_SYSTEM32_SUBDIR);
                assert_eq!(path_entries, vec![ctx.bin_dir.as_path_buf(), system32]);
            }
        }
    }

    #[test]
    fn test_write_exec_file_and_error_branch() {
        let ctx = HermeticExecContext::try_new(()).unwrap();

        // `try_write_exec_file` writes the exact filename and raw bytes.
        let payload = b"fake-binary-bytes";
        let file_name = format!("fake-bin{}", env::consts::EXE_SUFFIX);
        let staged_path = ctx.try_write_exec_file(&file_name, payload).unwrap();
        assert_eq!(staged_path, ctx.bin_dir.try_join(&file_name).unwrap());
        assert_eq!(fs::read(&staged_path).unwrap(), payload);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&staged_path).unwrap().permissions().mode();
            assert_ne!(mode & 0o111, 0, "Expected staged binary to be executable");
        }

        // `try_write_exec_file` returns `WriteStagedFile` when target is a directory.
        let dir_in_bin = ctx.bin_dir.try_join("existing_dir").unwrap();
        fs::create_dir(&dir_in_bin).unwrap();
        let res_write = ctx.try_write_exec_file("existing_dir", "#!/bin/sh\n");
        assert!(matches!(
            res_write,
            Err(HermeticExecContextError::WriteStagedFile { .. })
        ));

        // `try_write_exec_file` rejects paths that escape `bin_dir`.
        for bad_name in ["..", "../escape", "sub/../../escape"] {
            let res_bad = ctx.try_write_exec_file(bad_name, b"bytes");
            assert!(
                matches!(res_bad, Err(HermeticExecContextError::InvalidChildPath(_))),
                "Expected InvalidChildPath for escaping file_name '{bad_name}', got {res_bad:?}"
            );
        }
    }
}
