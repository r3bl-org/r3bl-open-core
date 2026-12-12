// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Private environment variable table helpers for [`HermeticExecContext`].
//!
//! This module centralizes:
//! - Platform-aware key lookup, insertion, and removal on [`EnvVarTable`] (including
//!   Windows case-insensitive key matching, tested unconditionally on every OS).
//! - OS-specific hermetic baseline directory/variable setup and `PATH` construction.
//!
//! [`HermeticExecContext`]: crate::HermeticExecContext

use super::{HermeticExecContextError, constants, env_policy};
use crate::{EnvVarTable, TempDir, TempDirChildPath};
#[cfg(windows)]
use std::path::PathBuf;
use std::{env, path::Path};

/// Looks up `key` in `env_vars` (case-insensitive on Windows, case-sensitive on Unix).
pub(in crate::core::script::hermetic_exec_context) fn get_env_var<'a>(
    env_vars: &'a EnvVarTable,
    key: &str,
) -> Option<&'a str> {
    #[cfg(windows)]
    {
        windows_case_insensitive_env_ops::get(env_vars, key)
    }
    #[cfg(not(windows))]
    {
        env_vars.get(key).map(String::as_str)
    }
}

/// Inserts or overrides `key` in `env_vars` (updating any existing case-variant in place
/// on Windows, case-sensitive insert on Unix).
pub(in crate::core::script::hermetic_exec_context) fn set_env_var(
    env_vars: &mut EnvVarTable,
    key: String,
    val: String,
) {
    #[cfg(windows)]
    {
        windows_case_insensitive_env_ops::set(env_vars, key, val);
    }
    #[cfg(not(windows))]
    {
        env_vars.insert(key, val);
    }
}

/// Removes `key` from `env_vars` and returns its previous value, if present
/// (case-insensitive on Windows, case-sensitive on Unix).
pub(in crate::core::script::hermetic_exec_context) fn remove_env_var(
    env_vars: &mut EnvVarTable,
    key: &str,
) -> Option<String> {
    #[cfg(windows)]
    {
        windows_case_insensitive_env_ops::remove(env_vars, key)
    }
    #[cfg(not(windows))]
    {
        env_vars.remove(key)
    }
}

/// Case-insensitive [`EnvVarTable`] operations used on Windows (compiled unconditionally
/// under `#[cfg(test)]` so unit tests verify the Windows logic on Linux and macOS too).
#[cfg(any(windows, test))]
mod windows_case_insensitive_env_ops {
    use crate::EnvVarTable;

    pub(in crate::core::script::hermetic_exec_context::env_helpers) fn get<'a>(
        env_vars: &'a EnvVarTable,
        key: &str,
    ) -> Option<&'a str> {
        env_vars
            .iter()
            .find(|(existing_key, _)| existing_key.eq_ignore_ascii_case(key))
            .map(|(_, val)| val.as_str())
    }

    pub(in crate::core::script::hermetic_exec_context::env_helpers) fn set(
        env_vars: &mut EnvVarTable,
        key: String,
        val: String,
    ) {
        if let Some((_, existing_val)) = env_vars
            .iter_mut()
            .find(|(existing_key, _)| existing_key.eq_ignore_ascii_case(&key))
        {
            *existing_val = val;
            return;
        }
        env_vars.insert(key, val);
    }

    pub(in crate::core::script::hermetic_exec_context::env_helpers) fn remove(
        env_vars: &mut EnvVarTable,
        key: &str,
    ) -> Option<String> {
        let existing_key = env_vars
            .keys()
            .find(|existing_key| existing_key.eq_ignore_ascii_case(key))
            .cloned()?;
        env_vars.remove(&existing_key)
    }
}

/// Resolves Windows `SystemRoot` from the parent process environment, falling back to
/// [`constants::WINDOWS_DEFAULT_SYSTEM_ROOT`].
#[cfg(windows)]
pub(in crate::core::script::hermetic_exec_context) fn resolve_windows_system_root()
-> PathBuf {
    env::var_os(constants::ENV_KEY_SYSTEM_ROOT)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(constants::WINDOWS_DEFAULT_SYSTEM_ROOT))
}

/// Creates quarantined baseline subdirectories (`home/`, `tmp/`, and `xdg_*` on Unix)
/// inside `temp_dir` and returns `(home_dir, baseline_env_vars)`.
pub(in crate::core::script::hermetic_exec_context) fn try_build_hermetic_baseline(
    temp_dir: &TempDir,
) -> Result<(TempDirChildPath, EnvVarTable), HermeticExecContextError> {
    let home_dir = temp_dir
        .try_create_subdir(constants::HOME_DIR_NAME)
        .map_err(HermeticExecContextError::CreateSubdir)?;
    let tmp_dir = temp_dir
        .try_create_subdir(constants::TMP_DIR_NAME)
        .map_err(HermeticExecContextError::CreateSubdir)?;
    let mut env_vars = EnvVarTable::default();

    #[cfg(unix)]
    {
        let xdg_config = temp_dir
            .try_create_subdir(constants::XDG_CONFIG_DIR_NAME)
            .map_err(HermeticExecContextError::CreateSubdir)?;
        let xdg_data = temp_dir
            .try_create_subdir(constants::XDG_DATA_DIR_NAME)
            .map_err(HermeticExecContextError::CreateSubdir)?;
        let xdg_cache = temp_dir
            .try_create_subdir(constants::XDG_CACHE_DIR_NAME)
            .map_err(HermeticExecContextError::CreateSubdir)?;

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
        let system_root = resolve_windows_system_root();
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

/// Joins `PATH` entries for `bin_dir` according to `path_policy`.
pub(in crate::core::script::hermetic_exec_context) fn try_build_path_value(
    path_policy: env_policy::Path,
    bin_dir: &Path,
) -> Result<String, HermeticExecContextError> {
    let joined = match path_policy {
        env_policy::Path::BinDirAndSystem => {
            #[cfg(unix)]
            {
                let mut entries: Vec<&Path> = vec![bin_dir];
                entries.extend(constants::UNIX_SYSTEM_BIN_DIRS.iter().map(Path::new));
                env::join_paths(entries).map_err(HermeticExecContextError::JoinPaths)?
            }
            #[cfg(windows)]
            {
                let system_root = resolve_windows_system_root();
                let system32 = system_root.join(constants::WINDOWS_SYSTEM32_SUBDIR);
                env::join_paths([bin_dir, system32.as_path(), system_root.as_path()])
                    .map_err(HermeticExecContextError::JoinPaths)?
            }
        }
        env_policy::Path::BinDirOnly => {
            #[cfg(unix)]
            {
                env::join_paths([bin_dir]).map_err(HermeticExecContextError::JoinPaths)?
            }
            #[cfg(windows)]
            {
                // ConPTY requires `conhost.exe` under `System32`; `System32` never
                // contains user toolchains.
                let system32 = resolve_windows_system_root()
                    .join(constants::WINDOWS_SYSTEM32_SUBDIR);
                env::join_paths([bin_dir, system32.as_path()])
                    .map_err(HermeticExecContextError::JoinPaths)?
            }
        }
    };

    Ok(joined.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests_env_helpers {
    use super::*;

    /// Runs on every OS (Linux, macOS, Windows) to verify the Windows case-insensitive
    /// `EnvVarTable` logic without needing a Windows host.
    #[test]
    fn test_windows_case_insensitive_env_ops_preserves_casing_and_prevents_duplicates() {
        let mut table = EnvVarTable::default();
        table.insert(
            "Path".to_owned(),
            r"C:\Windows;C:\Users\dev\.cargo\bin".to_owned(),
        );

        // Overriding with `"PATH"` updates `"Path"` in place rather than inserting a
        // duplicate key.
        windows_case_insensitive_env_ops::set(
            &mut table,
            "PATH".to_owned(),
            r"C:\Temp\bin;C:\Windows\System32".to_owned(),
        );
        assert_eq!(table.len(), 1);
        assert_eq!(
            table.get("Path").map(String::as_str),
            Some(r"C:\Temp\bin;C:\Windows\System32")
        );
        assert_eq!(table.get("PATH"), None);

        // Lookups match regardless of casing.
        assert_eq!(
            windows_case_insensitive_env_ops::get(&table, "PATH"),
            Some(r"C:\Temp\bin;C:\Windows\System32")
        );
        assert_eq!(
            windows_case_insensitive_env_ops::get(&table, "path"),
            Some(r"C:\Temp\bin;C:\Windows\System32")
        );
        assert_eq!(
            windows_case_insensitive_env_ops::get(&table, "Path"),
            Some(r"C:\Temp\bin;C:\Windows\System32")
        );
        assert_eq!(
            windows_case_insensitive_env_ops::get(&table, "NONEXISTENT"),
            None
        );

        // Inserting a brand-new key adds it with the caller's casing.
        windows_case_insensitive_env_ops::set(
            &mut table,
            "SystemRoot".to_owned(),
            r"C:\Windows".to_owned(),
        );
        assert_eq!(table.len(), 2);
        assert_eq!(
            windows_case_insensitive_env_ops::get(&table, "SYSTEMROOT"),
            Some(r"C:\Windows")
        );

        // Removal matches case-insensitively and returns the previous value.
        assert_eq!(
            windows_case_insensitive_env_ops::remove(&mut table, "path").as_deref(),
            Some(r"C:\Temp\bin;C:\Windows\System32")
        );
        assert_eq!(table.len(), 1);
        assert_eq!(windows_case_insensitive_env_ops::get(&table, "PATH"), None);
        assert_eq!(
            windows_case_insensitive_env_ops::remove(&mut table, "NONEXISTENT"),
            None
        );
    }
}
