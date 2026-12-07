// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{EnvPolicy, ExecEnv, ExecEnvWitness, HermeticExecContextConfig, PathPolicy,
            constants};
use crate::{EnvVarTable, FilePermissionsError, TempDir, TempDirError, TokioCommand,
            try_create_temp_dir, try_set_file_executable};
use std::{env,
          ffi::OsStr,
          fs,
          path::{Path, PathBuf},
          process::Command};

/// A temporary directory layout and environment configuration for
/// [`std::process::Command`] and [`TokioCommand`] builders.
///
/// # Lifecycle
///
/// 1. [`Self::try_new`] takes `impl Into<HermeticExecContextConfig>` (defaulting via `()`
///    to fail-closed [`EnvPolicy::Hermetic`] + [`PathPolicy::BinDirOnly`]), creates
///    [`Self::temp_dir`] ([`Self::current_working_dir`], [`Self::bin_dir`], plus `home/`,
///    `tmp/`, and Unix `xdg_*` under [`EnvPolicy::Hermetic`]), and initializes
///    [`Self::env`].
/// 2. Staging methods ([`Self::try_install_script`], [`Self::try_install_native_binary`],
///    and [`Self::try_create_subdir`]) populate files and directories inside
///    [`Self::temp_dir`]. [`ExecEnv::set`] adds or overrides environment variables on
///    [`Self::env`].
/// 3. [`Self::tokio_command`] and [`Self::std_command`] copy
///    [`Self::current_working_dir`] and [`Self::env`] onto a new command builder without
///    borrowing `self`. Call [`ExecEnv::apply_to_std_command`] or
///    [`ExecEnv::apply_to_tokio_command`] on `ctx.env` to stamp only the environment onto
///    an existing command builder.
/// 4. **Caller and OS:** This struct never spawns, awaits, or supervises processes. The
///    caller executes the configured command (for example via [`Run::run`] or
///    [`Command::output`]) and **must keep `ctx` in scope until the child process
///    exits**, after which [`Drop`] ([RAII]) deletes [`Self::temp_dir`].
///
/// # Scope
///
/// - **Does:** Avoid parent-process [`std::env::set_current_dir`] races (unlike
///   [`try_create_temp_dir_and_cd!`]) across concurrent Tokio tasks or parallel test
///   threads, and isolate `PATH`, `HOME`, `TMPDIR`, and XDG paths per [`EnvPolicy`] and
///   [`PathPolicy`].
/// - **Does not:** Spawn, await, or terminate child processes, bind command lifetimes to
///   `&self`, or enforce OS or kernel sandboxing on direct host path or network access.
///
/// # Examples
///
/// **Direct command execution (fail-closed `EnvPolicy::Hermetic` + system `PATH`):**
///
/// ```no_run
/// use r3bl_tui::{HermeticExecContext, PathPolicy, Run};
///
/// # async fn example() -> miette::Result<()> {
/// let mut ctx = HermeticExecContext::try_new(PathPolicy::BinDirAndSystem)?;
/// ctx.try_install_script("greet", "#!/bin/sh\necho \"hello $TARGET\"\n")?;
/// ctx.env.set("TARGET", "world");
///
/// // Runs in `ctx.current_working_dir` with quarantined `HOME`, `TMPDIR`, and `PATH`.
/// let stdout = ctx.tokio_command("greet").run().await?;
/// assert_eq!(stdout, b"hello world\n");
/// // Keep `ctx` alive until the child exits; dropping `ctx` deletes `ctx.temp_dir`.
/// # Ok(())
/// # }
/// ```
///
/// **Isolated `cargo test` child process (inherited env + fail-closed `BinDirOnly`
/// `PATH`):**
///
/// ```no_run
/// use r3bl_tui::{
///     EnvPolicy, HermeticExecContext, is_isolated_process, spawn_isolated_process_with,
/// };
///
/// fn test_with_hermetic_path() {
///     if is_isolated_process() {
///         // Controlled child runs with `PATH` restricted to `ctx.bin_dir`.
///         return;
///     }
///
///     let mut ctx = HermeticExecContext::try_new(EnvPolicy::Inherit).unwrap();
///     ctx.env.set("MY_IPC_KEY", "1");
///
///     let output = spawn_isolated_process_with("test_with_hermetic_path", |cmd| {
///         cmd.arg("--exact");
///         ctx.env.apply_to_std_command(cmd);
///     });
///     assert!(output.status.success());
/// }
/// ```
///
/// [`Command::output`]: std::process::Command::output
/// [`Run::run`]: crate::Run::run
/// [`try_create_temp_dir_and_cd!`]: macro@crate::try_create_temp_dir_and_cd
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
#[derive(Debug)]
pub struct HermeticExecContext {
    /// Root temporary directory owned by this context and deleted on [`Drop`].
    pub temp_dir: TempDir,

    /// Isolated `cwd/` subdirectory inside [`Self::temp_dir`], stamped onto commands
    /// created by [`Self::tokio_command`] and [`Self::std_command`].
    pub current_working_dir: PathBuf,

    /// Isolated `bin/` subdirectory inside [`Self::temp_dir`] where staged scripts and
    /// binaries are installed.
    pub bin_dir: PathBuf,

    /// Resolved child-process environment built from [`HermeticExecContextConfig`].
    pub env: ExecEnv,

    /// Zero-sized witness enforcing construction via [`Self::try_new`].
    _witness: Witness,
}

// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.

/// Zero-sized private token preventing struct-literal construction of
/// [`HermeticExecContext`] outside [`HermeticExecContext::try_new`].
#[derive(Debug)]
struct Witness;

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
    #[error("Failed to create directory '{}'", path.display())]
    CreateDir {
        /// Directory path that could not be created.
        path: PathBuf,
        /// Underlying OS I/O error.
        #[source]
        src_err: std::io::Error,
    },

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

/// Construction
impl HermeticExecContext {
    /// Creates a disposable temporary directory layout and constructs an execution
    /// context from `arg_config`.
    ///
    /// Accepts `()` (fail-closed [`EnvPolicy::Hermetic`] + [`PathPolicy::BinDirOnly`]), a
    /// single [`EnvPolicy`] or [`PathPolicy`], or both combined with `+` (see
    /// [`HermeticExecContextConfig`]).
    ///
    /// # Errors
    ///
    /// Returns [`HermeticExecContextError`] if creating the container [`TempDir`], any
    /// subdirectory, or the `PATH` string fails.
    pub fn try_new(
        arg_config: impl Into<HermeticExecContextConfig>,
    ) -> Result<Self, HermeticExecContextError> {
        let HermeticExecContextConfig {
            env_policy,
            path_policy,
        } = arg_config.into();
        let temp_dir =
            try_create_temp_dir().map_err(HermeticExecContextError::CreateTempDir)?;
        let current_working_dir =
            Self::try_create_dir(temp_dir.join(constants::CURRENT_WORKING_DIR_NAME))?;
        let bin_dir = Self::try_create_dir(temp_dir.join(constants::BIN_DIR_NAME))?;
        let path_val = Self::try_build_path_value(path_policy, &bin_dir)?;

        let env = match env_policy {
            EnvPolicy::Hermetic => {
                let (home_dir, mut env_vars) =
                    Self::try_build_hermetic_baseline(&temp_dir)?;
                env_vars.insert(constants::ENV_KEY_PATH.to_owned(), path_val);
                ExecEnv::Hermetic {
                    home_dir,
                    env_vars,
                    _witness: ExecEnvWitness::new(),
                }
            }
            EnvPolicy::Inherit => {
                let mut env_vars_overrides = EnvVarTable::default();
                env_vars_overrides.insert(constants::ENV_KEY_PATH.to_owned(), path_val);
                ExecEnv::Inherit {
                    env_vars_overrides,
                    _witness: ExecEnvWitness::new(),
                }
            }
        };

        Ok(Self {
            temp_dir,
            current_working_dir,
            bin_dir,
            env,
            _witness: Witness,
        })
    }
}

/// Staging Directories and Executables
impl HermeticExecContext {
    /// Writes `content` to `file_name` inside [`Self::bin_dir`] and marks the file
    /// executable.
    ///
    /// # Errors
    ///
    /// Returns [`HermeticExecContextError::WriteStagedFile`] if writing fails, or
    /// [`HermeticExecContextError::SetExecutable`] if setting executable permissions
    /// fails.
    pub fn try_install_script(
        &self,
        file_name: &str,
        content: &str,
    ) -> Result<PathBuf, HermeticExecContextError> {
        self.try_write_staged_executable(file_name, content.as_bytes())
    }

    /// Writes `exe_bytes` to `<stem>{EXE_SUFFIX}` inside [`Self::bin_dir`] and marks the
    /// file executable.
    ///
    /// # Errors
    ///
    /// Returns [`HermeticExecContextError::WriteStagedFile`] if writing fails, or
    /// [`HermeticExecContextError::SetExecutable`] if setting executable permissions
    /// fails.
    pub fn try_install_native_binary(
        &self,
        stem: &str,
        exe_bytes: &[u8],
    ) -> Result<PathBuf, HermeticExecContextError> {
        let file_name = format!("{stem}{}", env::consts::EXE_SUFFIX);
        self.try_write_staged_executable(&file_name, exe_bytes)
    }

    /// Creates a subdirectory relative to [`Self::temp_dir`] and returns its full path.
    ///
    /// # Errors
    ///
    /// Returns [`HermeticExecContextError::CreateDir`] if directory creation fails.
    pub fn try_create_subdir(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<PathBuf, HermeticExecContextError> {
        Self::try_create_dir(self.temp_dir.join(rel_path))
    }
}

/// Creating Commands
impl HermeticExecContext {
    /// Creates a [`TokioCommand`] configured with
    /// `current_dir(&self.current_working_dir)` and [`Self::env`] (ready for
    /// [`Run::run`]).
    ///
    /// [`Run::run`]: crate::Run::run
    #[must_use]
    pub fn tokio_command(&self, program: impl AsRef<OsStr>) -> TokioCommand {
        let mut cmd = TokioCommand::new(program);
        cmd.current_dir(&self.current_working_dir);
        self.env.apply_to_tokio_command(&mut cmd);
        cmd
    }

    /// Creates a [`std::process::Command`] configured with
    /// `current_dir(&self.current_working_dir)` and [`Self::env`].
    #[must_use]
    pub fn std_command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut cmd = Command::new(program);
        cmd.current_dir(&self.current_working_dir);
        self.env.apply_to_std_command(&mut cmd);
        cmd
    }
}

// Private helpers.
impl HermeticExecContext {
    fn try_create_dir(path: PathBuf) -> Result<PathBuf, HermeticExecContextError> {
        fs::create_dir_all(&path).map_err(|src_err| {
            HermeticExecContextError::CreateDir {
                path: path.clone(),
                src_err,
            }
        })?;
        Ok(path)
    }

    fn try_write_staged_executable(
        &self,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<PathBuf, HermeticExecContextError> {
        let target_path = self.bin_dir.join(file_name);
        fs::write(&target_path, bytes).map_err(|src_err| {
            HermeticExecContextError::WriteStagedFile {
                path: target_path.clone(),
                src_err,
            }
        })?;
        try_set_file_executable(&target_path).map_err(|src_err| {
            HermeticExecContextError::SetExecutable {
                path: target_path.clone(),
                src_err,
            }
        })?;
        Ok(target_path)
    }

    #[cfg(windows)]
    fn resolve_windows_system_root() -> PathBuf {
        env::var_os(constants::ENV_KEY_SYSTEM_ROOT)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(constants::WINDOWS_DEFAULT_SYSTEM_ROOT))
    }

    fn try_build_hermetic_baseline(
        temp_dir: &TempDir,
    ) -> Result<(PathBuf, EnvVarTable), HermeticExecContextError> {
        let home_dir = Self::try_create_dir(temp_dir.join(constants::HOME_DIR_NAME))?;
        let tmp_dir = Self::try_create_dir(temp_dir.join(constants::TMP_DIR_NAME))?;
        let mut env_vars = EnvVarTable::default();

        #[cfg(unix)]
        {
            let xdg_config =
                Self::try_create_dir(temp_dir.join(constants::XDG_CONFIG_DIR_NAME))?;
            let xdg_data =
                Self::try_create_dir(temp_dir.join(constants::XDG_DATA_DIR_NAME))?;
            let xdg_cache =
                Self::try_create_dir(temp_dir.join(constants::XDG_CACHE_DIR_NAME))?;

            env_vars.insert(
                constants::ENV_KEY_HOME.to_owned(),
                home_dir.to_string_lossy().into_owned(),
            );
            env_vars.insert(
                constants::ENV_KEY_TMPDIR.to_owned(),
                tmp_dir.to_string_lossy().into_owned(),
            );
            env_vars.insert(
                constants::ENV_KEY_XDG_CONFIG_HOME.to_owned(),
                xdg_config.to_string_lossy().into_owned(),
            );
            env_vars.insert(
                constants::ENV_KEY_XDG_DATA_HOME.to_owned(),
                xdg_data.to_string_lossy().into_owned(),
            );
            env_vars.insert(
                constants::ENV_KEY_XDG_CACHE_HOME.to_owned(),
                xdg_cache.to_string_lossy().into_owned(),
            );
            env_vars.insert(
                constants::ENV_KEY_USER.to_owned(),
                constants::HERMETIC_USER_VALUE.to_owned(),
            );
            env_vars.insert(
                constants::ENV_KEY_LOGNAME.to_owned(),
                constants::HERMETIC_USER_VALUE.to_owned(),
            );
        }

        #[cfg(windows)]
        {
            let system_root = Self::resolve_windows_system_root();
            let comspec = env::var(constants::ENV_KEY_COMSPEC).unwrap_or_else(|_| {
                system_root
                    .join(constants::WINDOWS_SYSTEM32_SUBDIR)
                    .join(constants::WINDOWS_CMD_EXE)
                    .to_string_lossy()
                    .into_owned()
            });
            let pathext = env::var(constants::ENV_KEY_PATHEXT)
                .unwrap_or_else(|_| constants::WINDOWS_DEFAULT_PATHEXT.to_owned());
            let tmp_str = tmp_dir.to_string_lossy().into_owned();

            env_vars.insert(
                constants::ENV_KEY_USERPROFILE.to_owned(),
                home_dir.to_string_lossy().into_owned(),
            );
            env_vars.insert(constants::ENV_KEY_TEMP.to_owned(), tmp_str.clone());
            env_vars.insert(constants::ENV_KEY_TMP.to_owned(), tmp_str);
            env_vars.insert(
                constants::ENV_KEY_USERNAME.to_owned(),
                constants::HERMETIC_USER_VALUE.to_owned(),
            );
            env_vars.insert(
                constants::ENV_KEY_SYSTEM_ROOT.to_owned(),
                system_root.to_string_lossy().into_owned(),
            );
            env_vars.insert(constants::ENV_KEY_COMSPEC.to_owned(), comspec);
            env_vars.insert(constants::ENV_KEY_PATHEXT.to_owned(), pathext);
        }

        Ok((home_dir, env_vars))
    }

    fn try_build_path_value(
        path_policy: PathPolicy,
        bin_dir: &Path,
    ) -> Result<String, HermeticExecContextError> {
        let joined = match path_policy {
            PathPolicy::BinDirAndSystem => {
                #[cfg(unix)]
                {
                    let mut entries: Vec<&Path> = vec![bin_dir];
                    entries.extend(constants::UNIX_SYSTEM_BIN_DIRS.iter().map(Path::new));
                    env::join_paths(entries)
                        .map_err(HermeticExecContextError::JoinPaths)?
                }
                #[cfg(windows)]
                {
                    let system_root = Self::resolve_windows_system_root();
                    let system32 = system_root.join(constants::WINDOWS_SYSTEM32_SUBDIR);
                    env::join_paths([bin_dir, system32.as_path(), system_root.as_path()])
                        .map_err(HermeticExecContextError::JoinPaths)?
                }
            }
            PathPolicy::BinDirOnly => {
                #[cfg(unix)]
                {
                    env::join_paths([bin_dir])
                        .map_err(HermeticExecContextError::JoinPaths)?
                }
                #[cfg(windows)]
                {
                    // ConPTY requires `conhost.exe` under `System32`; `System32` never
                    // contains user toolchains.
                    let system32 = Self::resolve_windows_system_root()
                        .join(constants::WINDOWS_SYSTEM32_SUBDIR);
                    env::join_paths([bin_dir, system32.as_path()])
                        .map_err(HermeticExecContextError::JoinPaths)?
                }
            }
        };

        Ok(joined.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::Run;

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
                HermeticExecContext::try_new(PathPolicy::BinDirAndSystem).unwrap();
            ctx.env.set("TEST_INIT_KEY", "init_val");

            temp_path = ctx.temp_dir.to_path_buf();
            assert!(ctx.current_working_dir.is_dir());
            assert!(ctx.bin_dir.is_dir());
            assert!(matches!(
                &ctx.env,
                ExecEnv::Hermetic { home_dir, .. } if home_dir.is_dir()
            ));

            ctx.env.set("TEST_POST_KEY", "post_val");

            let env_vars = ctx.env.to_env_var_table();
            assert_eq!(
                env_vars.get("TEST_INIT_KEY").map(String::as_str),
                Some("init_val")
            );
            assert_eq!(
                env_vars.get("TEST_POST_KEY").map(String::as_str),
                Some("post_val")
            );

            let path_val = env_vars
                .get(constants::ENV_KEY_PATH)
                .unwrap_or_else(|| panic!("Expected PATH in hermetic baseline"));
            let path_entries: Vec<PathBuf> = env::split_paths(path_val).collect();

            #[cfg(unix)]
            {
                assert_eq!(
                    path_entries,
                    vec![
                        ctx.bin_dir.clone(),
                        PathBuf::from("/usr/bin"),
                        PathBuf::from("/bin"),
                    ]
                );
                assert_eq!(
                    env_vars.get(constants::ENV_KEY_USER).map(String::as_str),
                    Some(constants::HERMETIC_USER_VALUE)
                );
                assert_eq!(
                    env_vars.get(constants::ENV_KEY_LOGNAME).map(String::as_str),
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
                        env_vars.get(key).is_some_and(|dir| Path::new(dir).is_dir()),
                        "Expected existing quarantined directory for {key}"
                    );
                }
            }

            #[cfg(windows)]
            {
                let system_root = HermeticExecContext::resolve_windows_system_root();
                let system32 = system_root.join(constants::WINDOWS_SYSTEM32_SUBDIR);
                assert_eq!(
                    path_entries,
                    vec![ctx.bin_dir.clone(), system32, system_root]
                );
                assert_eq!(
                    env_vars
                        .get(constants::ENV_KEY_USERNAME)
                        .map(String::as_str),
                    Some(constants::HERMETIC_USER_VALUE)
                );
                for key in [
                    constants::ENV_KEY_USERPROFILE,
                    constants::ENV_KEY_TEMP,
                    constants::ENV_KEY_TMP,
                ] {
                    assert!(
                        env_vars.get(key).is_some_and(|dir| Path::new(dir).is_dir()),
                        "Expected existing quarantined directory for {key}"
                    );
                }
                for key in [
                    constants::ENV_KEY_SYSTEM_ROOT,
                    constants::ENV_KEY_COMSPEC,
                    constants::ENV_KEY_PATHEXT,
                ] {
                    assert!(
                        env_vars.get(key).is_some_and(|val| !val.is_empty()),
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
        ctx.env.set("TEST_INIT_KEY", "init_val");
        ctx.env.set("TEST_POST_KEY", "post_val");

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
        let ctx = HermeticExecContext::try_new(PathPolicy::BinDirAndSystem).unwrap();

        ctx.try_install_script(
            "my-tool",
            "#!/bin/sh\necho \"cwd=$(pwd)\"\necho \"user=$USER\"\necho \"home=$HOME\"\n",
        )
        .unwrap();

        let stdout_bytes = ctx.tokio_command("my-tool").run().await.unwrap();
        let stdout = String::from_utf8(stdout_bytes).unwrap();
        let expected_cwd = fs::canonicalize(&ctx.current_working_dir).unwrap();
        let ExecEnv::Hermetic {
            home_dir: ref expected_home,
            ..
        } = ctx.env
        else {
            panic!("Expected ExecEnv::Hermetic");
        };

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
        let mut ctx = HermeticExecContext::try_new(EnvPolicy::Inherit).unwrap();
        ctx.env.set("CUSTOM_KEY", "val");

        assert!(matches!(ctx.env, ExecEnv::Inherit { .. }));

        ctx.env.set("EXTRA_KEY", "extra");

        // Verify both `std_command` and `tokio_command` stamp `current_working_dir` and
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

        // Verify `ExecEnv` command stampers preserve an unset current working directory.
        let mut env_only_std_cmd = Command::new("dummy");
        ctx.env.apply_to_std_command(&mut env_only_std_cmd);
        assert_eq!(env_only_std_cmd.get_current_dir(), None);

        let mut env_only_tokio_cmd = TokioCommand::new("dummy");
        ctx.env.apply_to_tokio_command(&mut env_only_tokio_cmd);
        assert_eq!(env_only_tokio_cmd.as_std().get_current_dir(), None);

        for envs in [
            collect_cmd_envs(&std_cmd),
            collect_cmd_envs(tokio_cmd.as_std()),
            collect_cmd_envs(&env_only_std_cmd),
            collect_cmd_envs(env_only_tokio_cmd.as_std()),
        ] {
            assert!(envs.contains(&("CUSTOM_KEY".to_owned(), Some("val".to_owned()))));
            assert!(envs.contains(&("EXTRA_KEY".to_owned(), Some("extra".to_owned()))));

            let Some((_, Some(path_entry))) =
                envs.iter().find(|(k, _)| k == constants::ENV_KEY_PATH)
            else {
                panic!("Expected PATH to be overridden");
            };
            let path_entries: Vec<PathBuf> = env::split_paths(path_entry).collect();

            #[cfg(unix)]
            assert_eq!(path_entries, vec![ctx.bin_dir.clone()]);

            #[cfg(windows)]
            {
                let system32 = HermeticExecContext::resolve_windows_system_root()
                    .join(constants::WINDOWS_SYSTEM32_SUBDIR);
                assert_eq!(path_entries, vec![ctx.bin_dir.clone(), system32]);
            }
        }
    }

    #[test]
    fn test_create_subdir_and_stage_native_binary_and_error_branches() {
        let ctx = HermeticExecContext::try_new(()).unwrap();

        // `try_create_subdir` creates nested directories relative to `temp_dir`.
        let nested_dir = ctx.try_create_subdir("nested/sub").unwrap();
        assert_eq!(nested_dir, ctx.temp_dir.join("nested/sub"));
        assert!(nested_dir.is_dir());

        // `try_create_subdir` returns `CreateDir` when blocked by a regular file.
        let blocking_file = ctx.temp_dir.join("blocking_file");
        fs::write(&blocking_file, b"file").unwrap();
        let res_blocked = ctx.try_create_subdir("blocking_file/child");
        assert!(matches!(
            res_blocked,
            Err(HermeticExecContextError::CreateDir { .. })
        ));

        // `try_install_native_binary` writes `<stem>{EXE_SUFFIX}` with exact bytes.
        let payload = b"fake-binary-bytes";
        let staged_path = ctx.try_install_native_binary("fake-bin", payload).unwrap();
        assert_eq!(
            staged_path,
            ctx.bin_dir
                .join(format!("fake-bin{}", env::consts::EXE_SUFFIX))
        );
        assert_eq!(fs::read(&staged_path).unwrap(), payload);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&staged_path).unwrap().permissions().mode();
            assert_ne!(mode & 0o111, 0, "Expected staged binary to be executable");
        }

        // `try_install_script` returns `WriteStagedFile` when target is a directory.
        let dir_in_bin = ctx.bin_dir.join("existing_dir");
        fs::create_dir(&dir_in_bin).unwrap();
        let res_write = ctx.try_install_script("existing_dir", "#!/bin/sh\n");
        assert!(matches!(
            res_write,
            Err(HermeticExecContextError::WriteStagedFile { .. })
        ));
    }
}
