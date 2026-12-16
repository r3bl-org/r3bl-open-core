// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Test harness scaffolding and mock environment builders for `env-source` conformance
//! tests.

#[cfg(unix)]
mod unix_fixtures {
    use crate::{BaseEnv, EnvVarTable, OutputFormat, TempDir, try_env_source};
    use std::io::Write;

    /// Generates a deterministic hermetic mock initial environment for Unix.
    #[must_use]
    pub fn create_mock_initial_env_unix() -> EnvVarTable {
        let mut env_vars = EnvVarTable::default();
        env_vars.insert("HOME".to_string(), "/home/testuser".to_string());
        env_vars.insert("USER".to_string(), "testuser".to_string());
        env_vars.insert("PATH".to_string(), "/usr/bin:/bin".to_string());
        env_vars
    }

    /// Generates a deterministic mock initial environment for Unix with an existing
    /// variable to be removed or unset.
    #[must_use]
    pub fn create_mock_initial_env_unix_with_existing_var() -> EnvVarTable {
        let mut env_vars = create_mock_initial_env_unix();
        env_vars.insert("EXISTING_VAR".to_string(), "to_be_deleted".to_string());
        env_vars
    }

    /// Helper to write a `.sh` script to a temporary directory and evaluate it via
    /// [`try_env_source`].
    ///
    /// # Errors
    ///
    /// Returns an error if creating the temporary directory or evaluating the shell
    /// script fails.
    ///
    /// # Panics
    ///
    /// Panics if creating the script file or writing content fails.
    pub fn run_fixture_sh(
        fixture_content: &str,
        output_format: OutputFormat,
        base_env: BaseEnv,
    ) -> miette::Result<String> {
        let temp_dir = TempDir::try_new()?;
        let script_path = temp_dir.try_join("test_fixture.sh")?;
        let mut file = std::fs::File::create(&script_path).unwrap();
        file.write_all(fixture_content.as_bytes()).unwrap();
        file.flush().unwrap();
        Ok(try_env_source(&script_path, output_format, base_env)?)
    }
}
#[cfg(unix)]
pub use unix_fixtures::*;

#[cfg(windows)]
mod windows_fixtures {
    use crate::{BaseEnv, EnvVarTable, OutputFormat, TempDir, try_env_source};
    use std::io::Write;

    /// Generates a deterministic hermetic mock initial environment for Windows.
    #[must_use]
    pub fn create_mock_initial_env_windows() -> EnvVarTable {
        let mut env_vars = EnvVarTable::default();
        env_vars.insert("USERPROFILE".to_string(), r"C:\Users\testuser".to_string());
        env_vars.insert(
            "PATH".to_string(),
            r"C:\Windows\system32;C:\Windows".to_string(),
        );
        env_vars.insert(
            "ComSpec".to_string(),
            r"C:\Windows\system32\cmd.exe".to_string(),
        );
        env_vars.insert(
            "PATHEXT".to_string(),
            ".COM;.EXE;.BAT;.CMD;.VBS;.JS;.WS;.MSC".to_string(),
        );
        env_vars
    }

    /// Generates a deterministic mock initial environment for Windows with an existing
    /// variable to be removed or unset.
    #[must_use]
    pub fn create_mock_initial_env_windows_with_existing_var() -> EnvVarTable {
        let mut env_vars = create_mock_initial_env_windows();
        env_vars.insert("EXISTING_VAR".to_string(), "to_be_deleted".to_string());
        env_vars
    }

    /// Helper to write a `.bat` script to a temporary directory and evaluate it via
    /// [`try_env_source`].
    ///
    /// # Errors
    ///
    /// Returns an error if creating the temporary directory or evaluating the shell
    /// script fails.
    ///
    /// # Panics
    ///
    /// Panics if creating the script file or writing content fails.
    pub fn run_fixture_bat(
        fixture_content: &str,
        output_format: OutputFormat,
        base_env: BaseEnv,
    ) -> miette::Result<String> {
        let temp_dir = TempDir::try_new()?;
        let script_path = temp_dir.try_join("test_fixture.bat")?;
        let mut file = std::fs::File::create(&script_path).unwrap();
        file.write_all(fixture_content.as_bytes()).unwrap();
        file.flush().unwrap();
        Ok(try_env_source(&script_path, output_format, base_env)?)
    }
}
#[cfg(windows)]
pub use windows_fixtures::*;
