// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Hermetic sandbox ([`MockToolchainSandbox`]) and scenario selector ([`MockToolchain`])
//! for `install_via_rustup_*` integration tests. See the [module docs] for usage and
//! isolation architecture.
//!
//! [module docs]: super

use super::{constants, mock_binary_compiler};
use r3bl_tui::{ENV_VAR_KEY_ISOLATED_PROCESS, TempDir, spawn_isolated_process_with,
               try_create_temp_dir};
use std::{env, ffi::OsString, fs, path::PathBuf, process::Command};

/// Disposable, hermetic sandbox for running `install_via_rustup_*` controlled
/// subprocesses without any possibility of touching the host's `rustup`, `cargo`,
/// `~/.rustup`, or `~/.cargo`.
#[derive(Debug)]
pub struct MockToolchainSandbox {
    _temp_dir: TempDir,
    bin_dir: PathBuf,
    rustup_home: PathBuf,
    cargo_home: PathBuf,
    invocations_log: PathBuf,
    maybe_toolchain: Option<MockToolchain>,
}

impl MockToolchainSandbox {
    /// Creates a new sandbox populated with native mock `rustup` and `cargo` executables
    /// for `maybe_toolchain` (or an empty `bin_dir` when `None`, leaving no `rustup` or
    /// `cargo` on `PATH`).
    ///
    /// # Panics
    ///
    /// Panics if the disposable temp directory or mock executables cannot be created.
    #[must_use]
    pub fn new(maybe_toolchain: Option<MockToolchain>) -> Self {
        let temp_dir = try_create_temp_dir().unwrap();
        let bin_dir = temp_dir.join("bin");
        let rustup_home = temp_dir.join("rustup_home");
        let cargo_home = temp_dir.join("cargo_home");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&rustup_home).unwrap();
        fs::create_dir_all(&cargo_home).unwrap();

        let invocations_log = temp_dir.join("invocations.log");

        if maybe_toolchain.is_some() {
            mock_binary_compiler::install_mock_binaries(&bin_dir);
        }

        Self {
            _temp_dir: temp_dir,
            bin_dir,
            rustup_home,
            cargo_home,
            invocations_log,
            maybe_toolchain,
        }
    }

    /// Returns `true` when the current process is the controlled subprocess spawned by
    /// [`Self::run_controlled_process`] (indicated by [`ENV_VAR_KEY_ISOLATED_PROCESS`]).
    #[must_use]
    pub fn is_controlled_process() -> bool {
        env::var(ENV_VAR_KEY_ISOLATED_PROCESS).is_ok()
    }

    /// Spawns the current test binary as an isolated controlled subprocess for
    /// `test_filter`, sets [`ENV_VAR_KEY_ISOLATED_PROCESS`] to `"1"`, applies the
    /// hermetic sandbox environment, and asserts that the controlled process exits
    /// cleanly with `"1 passed"`.
    ///
    /// # Panics
    ///
    /// Panics if spawning the controlled process fails or if the controlled process does
    /// not pass.
    pub fn run_controlled_process(&self, test_filter: &str) {
        let output = spawn_isolated_process_with(test_filter, |cmd| {
            cmd.arg("--exact");
            self.apply_sandbox_env(cmd);
        });

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "Isolated mock toolchain controlled process failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
            output.status,
        );
    }

    /// Reads the ordered list of CLI invocations recorded by the mock toolchain binaries
    /// during [`Self::run_controlled_process`].
    ///
    /// # Panics
    ///
    /// Panics if the invocations log file was not created or cannot be read.
    #[must_use]
    pub fn read_invocations(&self) -> Vec<String> {
        fs::read_to_string(&self.invocations_log)
            .unwrap()
            .lines()
            .map(ToOwned::to_owned)
            .collect()
    }

    /// Applies the hermetic `PATH`, quarantined `RUSTUP_HOME`/`CARGO_HOME`, and mock
    /// IPC environment variables to `cmd`.
    fn apply_sandbox_env(&self, cmd: &mut Command) {
        let hermetic_path = self.build_hermetic_path();
        if let Some(toolchain) = self.maybe_toolchain {
            cmd.env(constants::ENV_VAR_KEY_MOCK_BEHAVIOR, toolchain.as_str())
                .env(constants::ENV_VAR_KEY_MOCK_LOG_PATH, &self.invocations_log);
        }
        cmd.env("PATH", &hermetic_path)
            .env("RUSTUP_HOME", &self.rustup_home)
            .env("CARGO_HOME", &self.cargo_home);
    }

    /// Constructs a strictly hermetic `PATH` that excludes the developer's `~/.cargo/bin`
    /// (and any host `rustup`/`cargo` binaries) on every platform.
    fn build_hermetic_path(&self) -> OsString {
        #[cfg(unix)]
        {
            // Compiled native mock binaries need no shell or system utilities on `PATH`.
            env::join_paths([self.bin_dir.as_path()]).unwrap()
        }

        #[cfg(windows)]
        {
            // ConPTY requires `conhost.exe` under `System32`; `System32` never contains
            // `rustup.exe` or `cargo.exe`.
            let system_root = env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            let system32 = system_root.join("System32");
            env::join_paths([self.bin_dir.as_path(), system32.as_path()]).unwrap()
        }
    }
}

/// Scenario simulated by the mock `rustup` and `cargo` executables installed inside a
/// [`MockToolchainSandbox`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockToolchain {
    /// Both `rustup` and `cargo` succeed (`0`) and emit realistic progress and `OSC 9;4`
    /// output.
    Happy,

    /// `rustup --version` succeeds (`0`); `rustup toolchain install ...` exits `1`.
    RustupNonZeroAfterProbe,

    /// `rustup` succeeds (`0`); `cargo` emits `OSC 9;4;1;50` + `OSC 9;4;2;0` and exits
    /// `1`.
    CargoBuildErrorOscNonZero,
}

impl MockToolchain {
    /// Returns the string value passed via [`constants::ENV_VAR_KEY_MOCK_BEHAVIOR`] to
    /// identify this scenario to the compiled mock binary.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Happy => constants::ENV_VAR_VAL_HAPPY,
            Self::RustupNonZeroAfterProbe => {
                constants::ENV_VAR_VAL_RUSTUP_FAIL_AFTER_PROBE
            }
            Self::CargoBuildErrorOscNonZero => {
                constants::ENV_VAR_VAL_CARGO_BUILD_ERROR_OSC
            }
        }
    }
}
