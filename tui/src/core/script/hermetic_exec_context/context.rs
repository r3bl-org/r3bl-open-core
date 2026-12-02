// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{EnvScope, EnvState, HermeticExecContextError, PathScope, constants};
use crate::{BaseEnv, EnvMap, TempDir, TokioCommand, VarsOsExt, try_create_temp_dir,
            try_set_file_executable};
use std::{env,
          ffi::OsStr,
          fs,
          path::{Path, PathBuf},
          process::Command};

/// An execution context for running a command in an isolated child process.
///
/// Use [`HermeticExecContext::try_new`] to create an instance of this struct with
/// explicit [`EnvScope`] and [`PathScope`] policies. It applies its working-directory and
/// environment settings to commands run in child processes without mutating the parent
/// process, and works on Linux, macOS, and Windows without root privileges. It also
/// creates a [`Self::temp_dir`], inside of which exist the following:
///
/// 1. A working directory ([`Self::current_dir`]).
/// 2. A directory for staged executables ([`Self::bin_dir`]).
/// 3. When constructed with [`EnvScope::Hermetic`], quarantined `home/` and `tmp/`
///    subdirectories (plus `xdg_config/`, `xdg_data/`, and `xdg_cache/` on Unix).
///
/// This struct uses [RAII] ([`Drop`]) to manage a disposable temporary directory
/// ([`Self::temp_dir`]) that is automatically deleted with all of its contents when this
/// struct goes out of scope.
///
/// For shell-script evaluation via [`try_env_source`], call [`Self::to_base_env`] to
/// convert the context's environment into a [`BaseEnv`] without dropping any overrides.
///
/// # Isolation Model
///
/// Running scripts or CLI tools in a child process that inherits the parent process's
/// environment has two common hazards:
///
/// 1. **Process-global `cwd` mutation:** Macros like [`try_create_temp_dir_and_cd!`] call
///    [`std::env::set_current_dir`], which mutates the parent process and races across
///    concurrent Tokio tasks or parallel test threads. Instead, each command configured
///    by this context runs in a child process whose working directory is
///    [`Self::current_dir`].
/// 2. **Ambient environment leakage:** Commands run in child processes (`git`, `cargo`,
///    shells) inherit the parent process's `PATH`, `HOME`, `~/.config`, and
///    `~/.cargo/bin`, making runs non-deterministic or causing accidental host side
///    effects. [`EnvScope::Hermetic`] clears inherited variables and seeds a minimal OS
///    baseline backed by disposable `home/` and `tmp/` subdirectories, while
///    [`EnvScope::Inherit`] keeps the parent process's environment and applies only
///    explicit overrides. Independently, [`PathScope`] controls how `PATH` is built from
///    [`Self::bin_dir`].
///
/// This struct provides **process-level environment and directory hygiene**, not a kernel
/// security jail. For full OS or kernel-namespace sandboxing on Linux, use
/// `systemd-nspawn`.
///
/// # Examples
///
/// ```no_run
/// use r3bl_tui::{EnvScope, HermeticExecContext, PathScope, Run};
///
/// async fn example() -> miette::Result<()> {
///     let mut ctx = HermeticExecContext::try_new(
///         EnvScope::Hermetic,
///         PathScope::BinDirAndSystem,
///     )?;
///     ctx.set_env_var("MY_FLAG", "1");
///
///     // Runs in `ctx.current_dir()` with quarantined `HOME`, `TMPDIR`, and `PATH`.
///     let stdout = ctx.tokio_command("sh").args(["-c", "pwd"]).run().await?;
///     println!("{}", String::from_utf8_lossy(&stdout));
///     Ok(())
/// }
/// ```
///
/// [`BaseEnv`]: crate::BaseEnv
/// [`try_create_temp_dir_and_cd!`]: macro@crate::try_create_temp_dir_and_cd
/// [`try_env_source`]: crate::try_env_source
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
#[derive(Debug)]
pub struct HermeticExecContext {
    temp_dir: TempDir,
    current_dir: PathBuf,
    bin_dir: PathBuf,
    env_state: EnvState,
}

// Public API.
impl HermeticExecContext {
    /// Creates a disposable temporary directory layout and constructs an execution
    /// context with the explicit `env_scope` and `path_scope` policies.
    ///
    /// See [`PathScope`] for why `PATH` is configured separately from [`EnvScope`].
    ///
    /// # Errors
    ///
    /// Returns [`HermeticExecContextError`] if creating the container [`TempDir`], any
    /// subdirectory, or the `PATH` string fails.
    pub fn try_new(
        env_scope: EnvScope,
        path_scope: PathScope,
    ) -> Result<Self, HermeticExecContextError> {
        let temp_dir =
            try_create_temp_dir().map_err(HermeticExecContextError::CreateTempDir)?;
        let current_dir =
            Self::try_create_dir(temp_dir.join(constants::CURRENT_DIR_NAME))?;
        let bin_dir = Self::try_create_dir(temp_dir.join(constants::BIN_DIR_NAME))?;
        let path_val = Self::try_build_path_value(path_scope, &bin_dir)?;

        let env_state = match env_scope {
            EnvScope::Hermetic => {
                let (home_dir, mut env_map) =
                    Self::try_build_hermetic_baseline(&temp_dir)?;
                env_map.insert(constants::ENV_KEY_PATH.to_owned(), path_val);
                EnvState::Hermetic { home_dir, env_map }
            }
            EnvScope::Inherit => {
                let mut overrides = EnvMap::default();
                overrides.insert(constants::ENV_KEY_PATH.to_owned(), path_val);
                EnvState::Inherit { overrides }
            }
        };

        Ok(Self {
            temp_dir,
            current_dir,
            bin_dir,
            env_state,
        })
    }

    /// Returns the container [`TempDir`] path owned by this context (deleted on
    /// [`Drop`]).
    #[must_use]
    pub fn temp_dir(&self) -> &Path { self.temp_dir.as_ref() }

    /// Returns the child process's working directory inside [`Self::temp_dir`] stamped
    /// via `Command::current_dir` by [`Self::std_command`] and [`Self::tokio_command`].
    #[must_use]
    pub fn current_dir(&self) -> &Path { self.current_dir.as_path() }

    /// Returns the `bin/` directory inside [`Self::temp_dir`] where staged binaries and
    /// scripts are installed.
    #[must_use]
    pub fn bin_dir(&self) -> &Path { self.bin_dir.as_path() }

    /// Returns the quarantined `home/` directory inside [`Self::temp_dir`] when
    /// constructed with [`EnvScope::Hermetic`], or `None` when constructed with
    /// [`EnvScope::Inherit`].
    #[must_use]
    pub fn maybe_home_dir(&self) -> Option<&Path> {
        match &self.env_state {
            EnvState::Hermetic { home_dir, .. } => Some(home_dir.as_path()),
            EnvState::Inherit { .. } => None,
        }
    }

    /// Converts this context's environment into a [`BaseEnv`] for [`try_env_source`]:
    ///
    /// - [`EnvScope::Hermetic`]: Clones the sanitized [`EnvMap`] into
    ///   [`BaseEnv::Hermetic`].
    /// - [`EnvScope::Inherit`]: Snapshots the parent process's environment
    ///   (`env::vars_os()`) merged with this context's `PATH` and [`Self::set_env_var`]
    ///   overrides into [`BaseEnv::Hermetic`] so no overrides are lost.
    ///
    /// [`try_env_source`]: crate::try_env_source
    #[must_use]
    pub fn to_base_env(&self) -> BaseEnv {
        match &self.env_state {
            EnvState::Hermetic { env_map, .. } => BaseEnv::Hermetic(env_map.clone()),
            EnvState::Inherit { overrides } => {
                let mut merged = env::vars_os().into_env_map();
                merged.extend(overrides.iter().map(|(k, v)| (k.clone(), v.clone())));
                BaseEnv::Hermetic(merged)
            }
        }
    }

    /// Inserts or overrides an environment variable applied to commands run in child
    /// processes in this context.
    pub fn set_env_var(&mut self, key: impl Into<String>, val: impl Into<String>) {
        match &mut self.env_state {
            EnvState::Hermetic { env_map, .. } => {
                env_map.insert(key.into(), val.into());
            }
            EnvState::Inherit { overrides } => {
                overrides.insert(key.into(), val.into());
            }
        }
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

    /// Creates a [`TokioCommand`] configured with `current_dir(self.current_dir())` and
    /// this context's environment settings (ready for [`Run::run`]).
    ///
    /// [`Run::run`]: crate::Run::run
    #[must_use]
    pub fn tokio_command(&self, program: impl AsRef<OsStr>) -> TokioCommand {
        let mut cmd = TokioCommand::new(program);
        self.apply_to_tokio_command(&mut cmd);
        cmd
    }

    /// Creates a [`std::process::Command`] configured with
    /// `current_dir(self.current_dir())` and this context's environment settings.
    #[must_use]
    pub fn std_command(&self, program: impl AsRef<OsStr>) -> Command {
        let mut cmd = Command::new(program);
        self.apply_to_std_command(&mut cmd);
        cmd
    }

    /// Stamps `current_dir(self.current_dir())` and this context's environment settings
    /// onto `cmd`.
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand) {
        cmd.current_dir(&self.current_dir);
        self.apply_env_to_tokio_command(cmd);
    }

    /// Stamps only this context's environment settings onto `cmd` without changing its
    /// working directory.
    pub fn apply_env_to_tokio_command(&self, cmd: &mut TokioCommand) {
        match &self.env_state {
            EnvState::Hermetic { env_map, .. } => {
                cmd.env_clear();
                cmd.envs(env_map);
            }
            EnvState::Inherit { overrides } => {
                cmd.envs(overrides);
            }
        }
    }

    /// Stamps `current_dir(self.current_dir())` and this context's environment settings
    /// onto `cmd`.
    pub fn apply_to_std_command(&self, cmd: &mut Command) {
        cmd.current_dir(&self.current_dir);
        self.apply_env_to_std_command(cmd);
    }

    /// Stamps only this context's environment settings onto `cmd` without changing its
    /// working directory (for callers such as [`spawn_isolated_process_with`] that
    /// preserve the test runner's working directory).
    ///
    /// [`spawn_isolated_process_with`]: crate::spawn_isolated_process_with
    pub fn apply_env_to_std_command(&self, cmd: &mut Command) {
        match &self.env_state {
            EnvState::Hermetic { env_map, .. } => {
                cmd.env_clear();
                cmd.envs(env_map);
            }
            EnvState::Inherit { overrides } => {
                cmd.envs(overrides);
            }
        }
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
    ) -> Result<(PathBuf, EnvMap), HermeticExecContextError> {
        let home_dir = Self::try_create_dir(temp_dir.join(constants::HOME_DIR_NAME))?;
        let tmp_dir = Self::try_create_dir(temp_dir.join(constants::TMP_DIR_NAME))?;
        let mut env_map = EnvMap::default();

        #[cfg(unix)]
        {
            let xdg_config =
                Self::try_create_dir(temp_dir.join(constants::XDG_CONFIG_DIR_NAME))?;
            let xdg_data =
                Self::try_create_dir(temp_dir.join(constants::XDG_DATA_DIR_NAME))?;
            let xdg_cache =
                Self::try_create_dir(temp_dir.join(constants::XDG_CACHE_DIR_NAME))?;

            env_map.insert(
                constants::ENV_KEY_HOME.to_owned(),
                home_dir.to_string_lossy().into_owned(),
            );
            env_map.insert(
                constants::ENV_KEY_TMPDIR.to_owned(),
                tmp_dir.to_string_lossy().into_owned(),
            );
            env_map.insert(
                constants::ENV_KEY_XDG_CONFIG_HOME.to_owned(),
                xdg_config.to_string_lossy().into_owned(),
            );
            env_map.insert(
                constants::ENV_KEY_XDG_DATA_HOME.to_owned(),
                xdg_data.to_string_lossy().into_owned(),
            );
            env_map.insert(
                constants::ENV_KEY_XDG_CACHE_HOME.to_owned(),
                xdg_cache.to_string_lossy().into_owned(),
            );
            env_map.insert(
                constants::ENV_KEY_USER.to_owned(),
                constants::HERMETIC_USER_VALUE.to_owned(),
            );
            env_map.insert(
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

            env_map.insert(
                constants::ENV_KEY_USERPROFILE.to_owned(),
                home_dir.to_string_lossy().into_owned(),
            );
            env_map.insert(constants::ENV_KEY_TEMP.to_owned(), tmp_str.clone());
            env_map.insert(constants::ENV_KEY_TMP.to_owned(), tmp_str);
            env_map.insert(
                constants::ENV_KEY_USERNAME.to_owned(),
                constants::HERMETIC_USER_VALUE.to_owned(),
            );
            env_map.insert(
                constants::ENV_KEY_SYSTEM_ROOT.to_owned(),
                system_root.to_string_lossy().into_owned(),
            );
            env_map.insert(constants::ENV_KEY_COMSPEC.to_owned(), comspec);
            env_map.insert(constants::ENV_KEY_PATHEXT.to_owned(), pathext);
        }

        Ok((home_dir, env_map))
    }

    fn try_build_path_value(
        path_scope: PathScope,
        bin_dir: &Path,
    ) -> Result<String, HermeticExecContextError> {
        let joined = match path_scope {
            PathScope::BinDirAndSystem => {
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
            PathScope::BinDirOnly => {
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
    use crate::{OutputFormat, try_env_source};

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
            let mut ctx = HermeticExecContext::try_new(
                EnvScope::Hermetic,
                PathScope::BinDirAndSystem,
            )
            .unwrap();
            ctx.set_env_var("TEST_INIT_KEY", "init_val");

            temp_path = ctx.temp_dir().to_path_buf();
            assert!(ctx.current_dir().is_dir());
            assert!(ctx.bin_dir().is_dir());
            assert!(ctx.maybe_home_dir().is_some_and(Path::is_dir));

            ctx.set_env_var("TEST_POST_KEY", "post_val");

            let BaseEnv::Hermetic(env_map) = ctx.to_base_env() else {
                panic!("Expected BaseEnv::Hermetic for EnvScope::Hermetic");
            };
            assert_eq!(
                env_map.get("TEST_INIT_KEY").map(String::as_str),
                Some("init_val")
            );
            assert_eq!(
                env_map.get("TEST_POST_KEY").map(String::as_str),
                Some("post_val")
            );

            let path_val = env_map
                .get(constants::ENV_KEY_PATH)
                .unwrap_or_else(|| panic!("Expected PATH in hermetic baseline"));
            let path_entries: Vec<PathBuf> = env::split_paths(path_val).collect();

            #[cfg(unix)]
            {
                assert_eq!(
                    path_entries,
                    vec![
                        ctx.bin_dir().to_path_buf(),
                        PathBuf::from("/usr/bin"),
                        PathBuf::from("/bin"),
                    ]
                );
                assert_eq!(
                    env_map.get(constants::ENV_KEY_USER).map(String::as_str),
                    Some(constants::HERMETIC_USER_VALUE)
                );
                assert_eq!(
                    env_map.get(constants::ENV_KEY_LOGNAME).map(String::as_str),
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
                        env_map.get(key).is_some_and(|dir| Path::new(dir).is_dir()),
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
                    vec![ctx.bin_dir().to_path_buf(), system32, system_root]
                );
                assert_eq!(
                    env_map.get(constants::ENV_KEY_USERNAME).map(String::as_str),
                    Some(constants::HERMETIC_USER_VALUE)
                );
                for key in [
                    constants::ENV_KEY_USERPROFILE,
                    constants::ENV_KEY_TEMP,
                    constants::ENV_KEY_TMP,
                ] {
                    assert!(
                        env_map.get(key).is_some_and(|dir| Path::new(dir).is_dir()),
                        "Expected existing quarantined directory for {key}"
                    );
                }
                for key in [
                    constants::ENV_KEY_SYSTEM_ROOT,
                    constants::ENV_KEY_COMSPEC,
                    constants::ENV_KEY_PATHEXT,
                ] {
                    assert!(
                        env_map.get(key).is_some_and(|val| !val.is_empty()),
                        "Expected non-empty baseline env var {key}"
                    );
                }
            }
        }

        // Dropping `HermeticExecContext` removes its temporary directory.
        assert!(!temp_path.exists());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_staged_script_executes_in_current_dir_without_mutating_process_cwd() {
        let parent_cwd_before = env::current_dir().unwrap();
        let ctx =
            HermeticExecContext::try_new(EnvScope::Hermetic, PathScope::BinDirAndSystem)
                .unwrap();

        ctx.try_install_script(
            "my-tool",
            "#!/bin/sh\necho \"cwd=$(pwd)\"\necho \"user=$USER\"\necho \"home=$HOME\"\n",
        )
        .unwrap();

        let stdout_bytes = ctx.tokio_command("my-tool").run().await.unwrap();
        let stdout = String::from_utf8(stdout_bytes).unwrap();
        let expected_cwd = fs::canonicalize(ctx.current_dir()).unwrap();
        let expected_home = ctx.maybe_home_dir().unwrap();

        assert!(
            stdout.contains(&format!("cwd={}", expected_cwd.display())),
            "Expected child process cwd in current_dir, got:\n{stdout}"
        );
        assert!(
            stdout.contains("user=hermetic"),
            "Expected synthetic USER=hermetic, got:\n{stdout}"
        );
        assert!(
            stdout.contains(&format!("home={}", expected_home.display())),
            "Expected quarantined HOME, got:\n{stdout}"
        );

        // Parent process working directory must remain completely untouched.
        assert_eq!(env::current_dir().unwrap(), parent_cwd_before);
    }

    #[test]
    fn test_to_base_env_integrates_with_try_env_source_in_both_scopes() {
        // 1. `EnvScope::Hermetic` passes the sanitized baseline to `try_env_source`.
        let hermetic_ctx =
            HermeticExecContext::try_new(EnvScope::Hermetic, PathScope::BinDirAndSystem)
                .unwrap();
        #[cfg(unix)]
        let (file_name, contents) = ("profile.sh", "export HERMETIC_EXPORTED=42\n");
        #[cfg(windows)]
        let (file_name, contents) =
            ("profile.bat", "@echo off\r\nset HERMETIC_EXPORTED=42\r\n");

        let script_path = hermetic_ctx.current_dir().join(file_name);
        fs::write(&script_path, contents).unwrap();

        let dotenv_out = try_env_source(
            &script_path,
            OutputFormat::Dotenv,
            hermetic_ctx.to_base_env(),
        )
        .unwrap();
        assert!(
            dotenv_out.contains("HERMETIC_EXPORTED=\"42\""),
            "Expected HERMETIC_EXPORTED in dotenv output, got:\n{dotenv_out}"
        );

        // 2. `EnvScope::Inherit` with overrides preserves `set_env_var` in `to_base_env`.
        let mut inherit_ctx =
            HermeticExecContext::try_new(EnvScope::Inherit, PathScope::BinDirAndSystem)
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
        let inherit_script = inherit_ctx.current_dir().join(inherit_file);
        fs::write(&inherit_script, inherit_contents).unwrap();

        let inherit_out = try_env_source(
            &inherit_script,
            OutputFormat::Dotenv,
            inherit_ctx.to_base_env(),
        )
        .unwrap();
        assert!(
            inherit_out.contains("DERIVED_FROM_CTX=\"hello-world\""),
            "Expected override to survive to_base_env() in Inherit mode, got:\n{inherit_out}"
        );
    }

    #[test]
    fn test_inherit_scope_with_bin_dir_only_path_and_command_builders() {
        let mut ctx =
            HermeticExecContext::try_new(EnvScope::Inherit, PathScope::BinDirOnly)
                .unwrap();
        ctx.set_env_var("CUSTOM_KEY", "val");

        assert!(ctx.maybe_home_dir().is_none());

        ctx.set_env_var("EXTRA_KEY", "extra");

        // Verify both `std_command` and `tokio_command` stamp `current_dir` and
        // overrides.
        let std_cmd = ctx.std_command("dummy");
        assert_eq!(std_cmd.get_current_dir(), Some(ctx.current_dir()));

        let tokio_cmd = ctx.tokio_command("dummy");
        assert_eq!(
            tokio_cmd.as_std().get_current_dir(),
            Some(ctx.current_dir())
        );

        for envs in [
            collect_cmd_envs(&std_cmd),
            collect_cmd_envs(tokio_cmd.as_std()),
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
            assert_eq!(path_entries, vec![ctx.bin_dir().to_path_buf()]);

            #[cfg(windows)]
            {
                let system32 = HermeticExecContext::resolve_windows_system_root()
                    .join(constants::WINDOWS_SYSTEM32_SUBDIR);
                assert_eq!(path_entries, vec![ctx.bin_dir().to_path_buf(), system32]);
            }
        }
    }

    #[test]
    fn test_create_subdir_and_stage_native_binary_and_error_branches() {
        let ctx =
            HermeticExecContext::try_new(EnvScope::Hermetic, PathScope::BinDirAndSystem)
                .unwrap();

        // `try_create_subdir` creates nested directories relative to `temp_dir`.
        let nested_dir = ctx.try_create_subdir("nested/sub").unwrap();
        assert_eq!(nested_dir, ctx.temp_dir().join("nested/sub"));
        assert!(nested_dir.is_dir());

        // `try_create_subdir` returns `CreateDir` when blocked by a regular file.
        let blocking_file = ctx.temp_dir().join("blocking_file");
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
            ctx.bin_dir()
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
        let dir_in_bin = ctx.bin_dir().join("existing_dir");
        fs::create_dir(&dir_in_bin).unwrap();
        let res_write = ctx.try_install_script("existing_dir", "#!/bin/sh\n");
        assert!(matches!(
            res_write,
            Err(HermeticExecContextError::WriteStagedFile { .. })
        ));
    }
}
