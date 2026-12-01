// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Runs [`self_upgrade`] integration tests against fake `rustup` and `cargo` executables
//! instead of touching the host machine's real Rust toolchain.
//!
//! # Why do we need this?
//!
//! When a pre-built release archive is unavailable, [`self_upgrade`] falls back to
//! running `rustup toolchain install nightly --force` and `cargo +nightly install` inside
//! a [`PTY`]. Testing that path directly against the host OS environment in which this
//! test binary is running is slow and dangerous: an unintended command could download
//! toolchains, mutate `~/.rustup` or `~/.cargo`, or race across parallel test threads.
//!
//! # How to use this mock toolchain fixture?
//!
//! This module provides the following so that tests execute fast, deterministically, and
//! are completely sealed off (don't produce side effects) from the host OS (Linux, macOS,
//! Windows) environment:
//!
//! - [`MockToolchainBehavior`]: Chooses which scenario the fake `rustup` and `cargo`
//!   binaries simulate ([`EmptyPath`], [`Happy`], [`RustupNonZeroAfterProbe`], or
//!   [`CargoBuildErrorOscNonZero`]).
//! - [`MockToolchainSandbox`]: Sets up the temporary directories, installs the fake
//!   binaries, launches the isolated controlled subprocess, and reads back every CLI call
//!   the controlled process made.
//!
//! ## Controller / Controlled Orchestration & Env-Var IPC
//!
//! This sandbox follows the same self-spawning **Controller / Controlled** process
//! isolation pattern documented in [`generate_isolated_process_test!`], but implements it
//! directly via [`new_isolated_test_command`] and [`ENV_VAR_KEY_ISOLATED_PROCESS`] rather
//! than invoking that macro (because [`generate_isolated_process_test!`] only configures
//! [`stdio`], whereas this sandbox needs to inject a hermetic `PATH`, quarantined
//! `RUSTUP_HOME`/`CARGO_HOME`, and mock binary IPC env vars):
//!
//! 1. **Controller (parent test process):** When `cargo test` enters a test,
//!    [`ENV_VAR_KEY_ISOLATED_PROCESS`] is unset, so
//!    [`MockToolchainSandbox::is_controlled_process`] returns `false`. The test creates a
//!    [`MockToolchainSandbox::new`] for the desired [`MockToolchainBehavior`] and calls
//!    [`MockToolchainSandbox::run_controlled_process`], which spawns a child copy of the
//!    test binary via [`new_isolated_test_command`] with [`ENV_VAR_KEY_ISOLATED_PROCESS`]
//!    set to `"1"` and the sealed environment below.
//! 2. **Controlled (child test process):** Re-entering the same `#[test]` sees
//!    [`MockToolchainSandbox::is_controlled_process`] return `true` and executes
//!    [`UpgradeJourney`] inside the sealed sandbox.
//! 3. **Verification:** Back in the controller,
//!    [`MockToolchainSandbox::read_invocations`] returns the ordered list of CLI calls
//!    recorded by the fake binaries (see [`install_via_rustup_happy_paths`] and
//!    [`install_via_rustup_unhappy_paths`] for complete callers).
//!
//! Under the hood, [`mock_binary_compiler`] compiles one small, zero-dependency Rust
//! program via `rustc` the first time a test needs it and caches its bytes in a
//! [`OnceLock`]. Each sandbox writes those cached bytes to both `rustup{EXE_SUFFIX}` and
//! `cargo{EXE_SUFFIX}`, so every operating system runs the exact same native executable.
//!
//! Because every test shares that single compiled binary, the controller passes per-test
//! instructions through two environment variables defined in [`ipc_protocol`], which the
//! controlled process and its spawned `Command` / [`PTY`] children inherit automatically:
//!
//! - [`ENV_VAR_KEY_MOCK_BEHAVIOR`]: Tells the fake binary which [`MockToolchainBehavior`]
//!   scenario to simulate when invoked.
//! - [`ENV_VAR_KEY_MOCK_LOG_PATH`]: Points to the sandbox's `invocations.log` file, where
//!   each invocation appends `"<bin_name> <args...>"` for
//!   [`MockToolchainSandbox::read_invocations`] to verify.
//!
//! ```text
//! Controller (outer `cargo test` process; ENV_VAR_KEY_ISOLATED_PROCESS unset)
//!   ├── MockToolchainSandbox::new(MockToolchainBehavior::...)
//!   │     ├── Creates TempDir/{bin, rustup_home, cargo_home, invocations.log}
//!   │     └── Writes cached mock binary → bin/rustup{EXE_SUFFIX}, bin/cargo{EXE_SUFFIX}
//!   └── MockToolchainSandbox::run_controlled_process(test_filter)
//!         │  Spawns `new_isolated_test_command()` (`--exact <test_filter>`) with:
//!         │  ├── ENV_VAR_KEY_ISOLATED_PROCESS            = "1"
//!         │  ├── PATH                                    = hermetic (excludes ~/.cargo/bin)
//!         │  ├── RUSTUP_HOME                             = TempDir/rustup_home
//!         │  ├── CARGO_HOME                              = TempDir/cargo_home
//!         │  ├── ipc_protocol::ENV_VAR_KEY_MOCK_BEHAVIOR = "<wire_str>"
//!         │  └── ipc_protocol::ENV_VAR_KEY_MOCK_LOG_PATH = "TempDir/invocations.log"
//!         ▼
//! Controlled (inner child of the same test binary; ENV_VAR_KEY_ISOLATED_PROCESS = "1")
//!   └── Runs UpgradeJourney → invokes `rustup` / `cargo` (Command + PTY)
//!         │  (inherits ENV_VAR_KEY_MOCK_BEHAVIOR and ENV_VAR_KEY_MOCK_LOG_PATH)
//!         ▼
//! Mock Binary (`bin/rustup` or `bin/cargo`)
//!   ├── Dispatches on argv[0] ("rustup" | "cargo") + ENV_VAR_KEY_MOCK_BEHAVIOR
//!   ├── Appends "<bin> <args>" → ENV_VAR_KEY_MOCK_LOG_PATH (`invocations.log`)
//!   └── Prints stdout / OSC 9;4 sequences and exits 0 or 1
//!         │
//!         ▼
//! Controller reads `sandbox.read_invocations()` and asserts exact CLI call order
//! ```
//!
//! # Defense-in-Depth Isolation
//!
//! [`MockToolchainSandbox`] combines three isolation layers so a test can never leak into
//! the host environment:
//!
//! 1. **Hermetic `PATH`** ([`hermetic_env`]): Replaces `PATH` completely instead of
//!    prepending onto the host's `PATH`.
//!    - 🐧 **Linux** & 🍎 **macOS**: Sets `PATH` to `<temp_dir>/bin` alone (the compiled
//!      binary needs no shell or `/usr/bin` utilities).
//!    - 🪟 **Windows**: Sets `PATH` to `<temp_dir>/bin;<SystemRoot>\System32` (provides
//!      `conhost.exe` for [`ConPTY`] while completely excluding `.cargo\bin`).
//! 2. **Quarantined `RUSTUP_HOME` & `CARGO_HOME`** ([`hermetic_env`]): Redirects both
//!    into empty disposable folders inside `temp_dir`, so even if a real toolchain binary
//!    were somehow launched, `~/.rustup` and `~/.cargo` remain untouched.
//! 3. **Native compiled binary** ([`mock_binary_compiler`]): Ensures both
//!    [`std::process::Command`] and [`PtySessionBuilder`] resolve the mock binaries
//!    identically on every operating system.
//!
//! [`CargoBuildErrorOscNonZero`]: MockToolchainBehavior::CargoBuildErrorOscNonZero
//! [`ConPTY`]:
//!     https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
//! [`EmptyPath`]: MockToolchainBehavior::EmptyPath
//! [`ENV_VAR_KEY_ISOLATED_PROCESS`]: r3bl_tui::ENV_VAR_KEY_ISOLATED_PROCESS
//! [`ENV_VAR_KEY_MOCK_BEHAVIOR`]: ipc_protocol::ENV_VAR_KEY_MOCK_BEHAVIOR
//! [`ENV_VAR_KEY_MOCK_LOG_PATH`]: ipc_protocol::ENV_VAR_KEY_MOCK_LOG_PATH
//! [`generate_isolated_process_test!`]: macro@r3bl_tui::generate_isolated_process_test
//! [`Happy`]: MockToolchainBehavior::Happy
//! [`install_via_rustup_happy_paths`]:
//!     mod@crate::self_upgrade::integration_tests::install_via_rustup_happy_paths
//! [`install_via_rustup_unhappy_paths`]:
//!     mod@crate::self_upgrade::integration_tests::install_via_rustup_unhappy_paths
//! [`new_isolated_test_command`]: r3bl_tui::new_isolated_test_command
//! [`OnceLock`]: std::sync::OnceLock
//! [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
//! [`PtySessionBuilder`]: r3bl_tui::core::pty::PtySessionBuilder
//! [`RustupNonZeroAfterProbe`]: MockToolchainBehavior::RustupNonZeroAfterProbe
//! [`self_upgrade`]: mod@crate::self_upgrade
//! [`stdio`]: std::io
//! [`UpgradeJourney`]: crate::self_upgrade::UpgradeJourney

use r3bl_tui::{ENV_VAR_KEY_ISOLATED_PROCESS, OSC_PROGRESS_END, OSC_PROGRESS_START,
               OscSequence, TempDir, new_isolated_test_command, pc,
               suppress_wer_dialogs, try_create_temp_dir, try_set_file_executable};
use std::{env, fs, path::PathBuf};

// -------------------------------------------------------------------------------------------------
// Top-level Public Entry Points
// -------------------------------------------------------------------------------------------------

/// Behavior simulated by the mock `rustup` and `cargo` executables inside a
/// [`MockToolchainSandbox`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockToolchainBehavior {
    /// Leave `bin_dir` empty so no `rustup` or `cargo` binary exists on `PATH`.
    EmptyPath,

    /// Both `rustup` and `cargo` succeed (`0`) and emit realistic progress and `OSC 9;4`
    /// output.
    Happy,

    /// `rustup --version` succeeds (`0`); `rustup toolchain install ...` exits `1`.
    RustupNonZeroAfterProbe,

    /// `rustup` succeeds (`0`); `cargo` emits `OSC 9;4;1;50` + `OSC 9;4;2;0` and exits
    /// `1`.
    CargoBuildErrorOscNonZero,
}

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
    behavior: MockToolchainBehavior,
}

impl MockToolchainSandbox {
    /// Creates a new sandbox populated with native mock `rustup` and `cargo` executables
    /// for `behavior` (or an empty `bin_dir` when
    /// `behavior == MockToolchainBehavior::EmptyPath`).
    ///
    /// # Panics
    ///
    /// Panics if the disposable temp directory or mock executables cannot be created.
    #[must_use]
    pub fn new(behavior: MockToolchainBehavior) -> Self {
        let temp_dir = try_create_temp_dir().unwrap();
        let bin_dir = temp_dir.join("bin");
        let rustup_home = temp_dir.join("rustup_home");
        let cargo_home = temp_dir.join("cargo_home");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&rustup_home).unwrap();
        fs::create_dir_all(&cargo_home).unwrap();

        let invocations_log = temp_dir.join("invocations.log");

        if behavior != MockToolchainBehavior::EmptyPath {
            mock_binary_compiler::install_mock_binaries(&bin_dir);
        }

        Self {
            _temp_dir: temp_dir,
            bin_dir,
            rustup_home,
            cargo_home,
            invocations_log,
            behavior,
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
        suppress_wer_dialogs();
        let mut cmd = new_isolated_test_command();
        cmd.env(ENV_VAR_KEY_ISOLATED_PROCESS, "1")
            .arg("--exact")
            .arg(test_filter)
            .arg("--nocapture");
        hermetic_env::apply_sandbox_env(&mut cmd, self);

        let output = cmd
            .output()
            .expect("Failed to spawn isolated mock toolchain controlled subprocess");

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
}

// -------------------------------------------------------------------------------------------------
// Inner Modules (Functional Groupings)
// -------------------------------------------------------------------------------------------------

/// Env-var names and wire values shared between [`MockToolchainSandbox`] (controller)
/// and the compiled mock binary (child).
mod ipc_protocol {
    use super::MockToolchainBehavior;

    /// Env var key carrying the active [`MockToolchainBehavior`] wire value to the mock
    /// binary.
    pub const ENV_VAR_KEY_MOCK_BEHAVIOR: &str = "R3BL_MOCK_BEHAVIOR";

    /// Env var key carrying the path to `invocations.log` where each mock invocation
    /// appends its recorded command line.
    pub const ENV_VAR_KEY_MOCK_LOG_PATH: &str = "R3BL_MOCK_LOG_PATH";

    /// Wire strings interpolated into both [`MockToolchainBehavior::as_wire_str`] and
    /// the generated mock binary source so parent and child can never drift.
    pub const WIRE_EMPTY_PATH: &str = "empty_path";
    pub const WIRE_HAPPY: &str = "happy";
    pub const WIRE_RUSTUP_FAIL_AFTER_PROBE: &str = "rustup_fail_after_probe";
    pub const WIRE_CARGO_BUILD_ERROR_OSC: &str = "cargo_build_error_osc";

    impl MockToolchainBehavior {
        #[must_use]
        pub(super) const fn as_wire_str(self) -> &'static str {
            match self {
                Self::EmptyPath => WIRE_EMPTY_PATH,
                Self::Happy => WIRE_HAPPY,
                Self::RustupNonZeroAfterProbe => WIRE_RUSTUP_FAIL_AFTER_PROBE,
                Self::CargoBuildErrorOscNonZero => WIRE_CARGO_BUILD_ERROR_OSC,
            }
        }
    }
}

/// Hermetic environment construction (`PATH`, `RUSTUP_HOME`, `CARGO_HOME`, and IPC env
/// vars) isolating controlled subprocesses from the host toolchain on every OS.
mod hermetic_env {
    use super::{MockToolchainSandbox, ipc_protocol};
    #[cfg(windows)]
    use std::path::PathBuf;
    use std::{env, ffi::OsString, path::Path, process::Command};

    /// Applies the hermetic `PATH`, quarantined `RUSTUP_HOME`/`CARGO_HOME`, and mock
    /// IPC environment variables to `cmd`.
    pub fn apply_sandbox_env(cmd: &mut Command, sandbox: &MockToolchainSandbox) {
        let hermetic_path = build_hermetic_path(&sandbox.bin_dir);
        cmd.env(
            ipc_protocol::ENV_VAR_KEY_MOCK_BEHAVIOR,
            sandbox.behavior.as_wire_str(),
        )
        .env(
            ipc_protocol::ENV_VAR_KEY_MOCK_LOG_PATH,
            &sandbox.invocations_log,
        )
        .env("PATH", &hermetic_path)
        .env("RUSTUP_HOME", &sandbox.rustup_home)
        .env("CARGO_HOME", &sandbox.cargo_home);
    }

    /// Constructs a strictly hermetic `PATH` that excludes the developer's `~/.cargo/bin`
    /// (and any host `rustup`/`cargo` binaries) on every platform.
    fn build_hermetic_path(bin_dir: &Path) -> OsString {
        #[cfg(unix)]
        {
            // Compiled native mock binaries need no shell or system utilities on `PATH`.
            env::join_paths([bin_dir]).unwrap()
        }

        #[cfg(windows)]
        {
            // ConPTY requires `conhost.exe` under `System32`; `System32` never contains
            // `rustup.exe` or `cargo.exe`.
            let system_root = env::var_os("SystemRoot")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            let system32 = system_root.join("System32");
            env::join_paths([bin_dir, system32.as_path()]).unwrap()
        }
    }
}

/// On-demand `rustc` compilation (`OnceLock<Vec<u8>>`) and installation of the single
/// cross-platform native mock `rustup` / `cargo` binary.
mod mock_binary_compiler {
    use super::{OSC_PROGRESS_END, OSC_PROGRESS_START, OscSequence, env, fs,
                ipc_protocol, pc, try_create_temp_dir, try_set_file_executable};
    use std::{ffi::OsString, path::Path, process::Command, sync::OnceLock};

    /// Writes the cached native mock binary to `rustup{EXE_SUFFIX}` and
    /// `cargo{EXE_SUFFIX}` inside `bin_dir` and marks both executable.
    pub fn install_mock_binaries(bin_dir: &Path) {
        let exe_bytes = get_or_compile_mock_binary_bytes();
        let suffix = env::consts::EXE_SUFFIX;
        for stem in ["rustup", "cargo"] {
            let target_path = bin_dir.join(format!("{stem}{suffix}"));
            fs::write(&target_path, exe_bytes).unwrap();
            try_set_file_executable(&target_path).unwrap();
        }
    }

    /// Compiles a zero-dependency native mock executable once per test binary and caches
    /// its raw bytes in memory so the compilation temp directory drops immediately.
    fn get_or_compile_mock_binary_bytes() -> &'static [u8] {
        static MOCK_EXE_BYTES: OnceLock<Vec<u8>> = OnceLock::new();

        MOCK_EXE_BYTES.get_or_init(|| {
            let mock_source = generate_mock_binary_source();

            let compile_dir = try_create_temp_dir().unwrap();
            let src_path = compile_dir.join("mock_toolchain.rs");
            let exe_path =
                compile_dir.join(format!("mock_toolchain{}", env::consts::EXE_SUFFIX));
            fs::write(&src_path, mock_source).unwrap();

            let rustc = env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"));
            let output = Command::new(&rustc)
                .arg(&src_path)
                .arg("-o")
                .arg(&exe_path)
                .output()
                .expect("Failed to invoke rustc to build mock toolchain binary");

            assert!(
                output.status.success(),
                "Failed to compile mock toolchain binary ({}):\n{}",
                output.status,
                String::from_utf8_lossy(&output.stderr),
            );

            fs::read(&exe_path).expect("Failed to read compiled mock toolchain binary")
        })
    }

    /// Generates the standalone zero-dependency Rust source for the mock binary using
    /// [`ipc_protocol`] wire constants and [`OscSequence`] formatting.
    fn generate_mock_binary_source() -> String {
        let osc_progress_50 = OscSequence::ProgressUpdate(pc!(50).unwrap()).to_string();
        let osc_progress_cleared = OscSequence::ProgressCleared.to_string();
        // `OSC 9;4;2;0` encodes `OscPtyEvent::BuildError` for `PtyOscProgressScanner`.
        let osc_build_error = format!("{OSC_PROGRESS_START}2;0{OSC_PROGRESS_END}");

        let behavior_env_var = ipc_protocol::ENV_VAR_KEY_MOCK_BEHAVIOR;
        let invocations_log_env_var = ipc_protocol::ENV_VAR_KEY_MOCK_LOG_PATH;
        let wire_happy = ipc_protocol::WIRE_HAPPY;
        let wire_rustup_fail = ipc_protocol::WIRE_RUSTUP_FAIL_AFTER_PROBE;
        let wire_cargo_osc_fail = ipc_protocol::WIRE_CARGO_BUILD_ERROR_OSC;

        format!(
            r#"use std::{{env, fs::OpenOptions, io::Write, path::Path, process}};

fn main() {{
    let mut args = env::args();
    let argv0 = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let bin_name = Path::new(&argv0)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if let Ok(log_path) = env::var({invocations_log_env_var:?}) {{
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {{
            if rest.is_empty() {{
                let _ = writeln!(file, "{{bin_name}}");
            }} else {{
                let _ = writeln!(file, "{{bin_name}} {{}}", rest.join(" "));
            }}
        }}
    }}

    let behavior = env::var({behavior_env_var:?}).unwrap_or_default();
    let osc_progress_50 = {osc_progress_50:?};
    let osc_progress_cleared = {osc_progress_cleared:?};
    let osc_build_error = {osc_build_error:?};

    let exit_code = match (bin_name.as_str(), behavior.as_str()) {{
        ("rustup", {wire_happy:?}) => {{
            println!("info: syncing channel updates for 'nightly'");
            println!("info: installing component 'cargo'");
            0
        }}
        ("cargo", {wire_happy:?}) => {{
            println!("{{osc_progress_50}}");
            println!("{{osc_progress_cleared}}");
            0
        }}
        ("rustup", {wire_rustup_fail:?}) => {{
            if rest.first().map(String::as_str) == Some("--version") {{
                0
            }} else {{
                println!("error: toolchain download failed");
                1
            }}
        }}
        ("cargo", {wire_rustup_fail:?}) => 0,
        ("rustup", {wire_cargo_osc_fail:?}) => {{
            println!("info: syncing channel updates for 'nightly'");
            0
        }}
        ("cargo", {wire_cargo_osc_fail:?}) => {{
            println!("{{osc_progress_50}}");
            println!("{{osc_build_error}}");
            1
        }}
        _ => 2,
    }};

    let _ = std::io::stdout().flush();
    process::exit(exit_code);
}}
"#
        )
    }
}
