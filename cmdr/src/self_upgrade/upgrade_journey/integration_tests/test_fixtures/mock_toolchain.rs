// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Runs [`self_upgrade`] integration tests against fake `rustup` and `cargo` executables,
//! in a hermetic execution context, instead of touching the host machine's real Rust
//! toolchain.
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
//! This module provides [`MockToolchain`] so that tests execute fast, deterministically,
//! and are completely sealed off (don't produce side effects) from the host OS (Linux,
//! macOS, Windows) environment:
//!
//! - Pick a scenario variant:
//!   - [`Happy`] to simulate `rustup` and `cargo` succeeding.
//!   - [`RustupNonZeroAfterProbe`] to simulate `rustup toolchain install` failing.
//!   - [`CargoBuildErrorOscNonZero`] to simulate `cargo` failing with a build error.
//!   - [`Absent`] to simulate a machine with no `rustup` or `cargo` on `PATH`.
//! - Call [`MockToolchain::run_isolated_test`] with the exact test filter, a
//!   `controlled_fn` closure (runs inside the sealed child process), and a
//!   `controller_verify_fn` closure (runs in the parent process after the child exits to
//!   assert the recorded CLI calls).
//!
//! <!-- `ignore` is required here because `integration_tests` is `#[cfg(any(test, doc))]`
//! and omitted from `libr3bl_cmdr.rlib` during `cargo test --doc`, and `super::*` cannot
//! resolve from an external doctest crate root. -->
//!
//! ```ignore
//! use super::test_fixtures::MockToolchain;
//!
//! const TEST_FILTER: &str =
//!     "self_upgrade::upgrade_journey::integration_tests::my_mod::test_fallback";
//!
//! #[test]
//! fn test_fallback() {
//!     MockToolchain::Happy.run_isolated_test(
//!         TEST_FILTER,
//!         // Controlled (runs inside the sealed child process with fake rustup/cargo):
//!         // `UpgradeJourney` falls back to building from source and invokes the fake
//!         // `rustup` and `cargo` binaries on `PATH`, which exit `0` under `Happy` and
//!         // record each command line they received.
//!         || {
//!             let outcome = UpgradeJourney::new(config).start();
//!             assert!(matches!(
//!                 outcome,
//!                 StartOutcome::ImmediateUpgrade(ImmediateUpgradeOutcome::Completed(_))
//!             ));
//!         },
//!         // Controller (runs in the parent after the child exits):
//!         // Verify the exact CLI commands that `UpgradeJourney` invoked on the mock
//!         // binaries (recorded in order).
//!         |recorded_commands| {
//!             assert_eq!(
//!                 recorded_commands,
//!                 vec![
//!                     "rustup --version",
//!                     "rustup toolchain install nightly --force",
//!                     "cargo +nightly install r3bl-cmdr --version 9.9.9 --force",
//!                 ]
//!             );
//!         },
//!     );
//! }
//! ```
//!
//! # Architecture
//!
//! Each layer is documented directly on the item that implements it:
//! - Controller / Controlled orchestration & flow diagram:
//!   [`MockToolchain::run_isolated_test`]
//! - Host isolation (3 layers): [`MockToolchain::spawn_controlled_process`]
//! - Env var IPC keys & values: [`constants`]
//! - Cached native mock binary compilation: [`compile_mock_binary`]
//!
//! [`Absent`]: MockToolchain::Absent
//! [`CargoBuildErrorOscNonZero`]: MockToolchain::CargoBuildErrorOscNonZero
//! [`Happy`]: MockToolchain::Happy
//! [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
//! [`RustupNonZeroAfterProbe`]: MockToolchain::RustupNonZeroAfterProbe
//! [`self_upgrade`]: mod@crate::self_upgrade

use r3bl_tui::{HermeticExecContext, OSC_PROGRESS_END, OSC_PROGRESS_START, OscSequence,
               env_policy, is_isolated_process, pc, spawn_isolated_process_with,
               try_create_temp_dir};
use std::{env, ffi::OsString, fs, process::Command, sync::OnceLock};

/// Scenario simulated by the mock `rustup` and `cargo` executables installed inside a
/// disposable [`HermeticExecContext`], running `install_via_rustup_*` controlled
/// subprocesses without any possibility of touching the host's `rustup`, `cargo`,
/// `~/.rustup`, or `~/.cargo`.
///
/// Call [`MockToolchain::run_isolated_test`] from an `install_via_rustup_*` test with a
/// `controlled_fn` closure (runs in the sealed child process) and a
/// `controller_verify_fn` closure (runs in the parent after the child exits to assert
/// recorded CLI invocations). See the [module docs] for usage and isolation architecture.
///
/// [module docs]: self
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

    /// Leaves `bin/` empty so no `rustup` or `cargo` executable exists on `PATH`.
    Absent,
}

impl MockToolchain {
    /// Runs a Controller / Controlled isolated test for `test_filter` under this mock
    /// toolchain scenario.
    ///
    /// See the [module docs] for a usage example, [`Self::spawn_controlled_process`] for
    /// the 3 layers of host isolation, and [`constants`] for the IPC environment
    /// variables shared with the mock binary.
    ///
    /// # Controller / Controlled Orchestration
    ///
    /// This method follows the same self-spawning **Controller / Controlled** process
    /// isolation pattern documented in [`generate_isolated_process_test!`], and delegates
    /// spawning to [`spawn_isolated_process_with`] rather than invoking that macro
    /// directly (because [`generate_isolated_process_test!`] only configures [`stdio`],
    /// whereas this fixture injects a hermetic `PATH`, quarantined
    /// `RUSTUP_HOME`/`CARGO_HOME`, and mock binary IPC env vars). Dispatching via
    /// [`is_isolated_process`] inside this method guarantees callers cannot forget an
    /// early `return` or trigger infinite recursion:
    ///
    /// 1. **Controller (parent test process):** When `cargo test` enters a test,
    ///    [`ENV_VAR_KEY_ISOLATED_PROCESS`] is unset, so [`is_isolated_process`] returns
    ///    `false`. This method skips `controlled_fn`, creates a disposable
    ///    [`HermeticExecContext`] in [`Self::spawn_controlled_process`], and spawns a
    ///    child copy of the test binary via [`spawn_isolated_process_with`] with
    ///    [`ENV_VAR_KEY_ISOLATED_PROCESS`] set to `"1"` and the sealed environment below.
    /// 2. **Controlled (child test process):** Re-entering the same `#[test]` sees
    ///    [`is_isolated_process`] return `true`. This method runs `controlled_fn` (which
    ///    executes [`UpgradeJourney`] inside the sealed context) and returns immediately
    ///    without calling `controller_verify_fn`.
    /// 3. **Verification:** Back in the controller, [`Self::spawn_controlled_process`]
    ///    asserts `"1 passed"`, reads `invocations.log` (empty for [`Self::Absent`]), and
    ///    drops the [`HermeticExecContext`]. This method then passes the ordered list of
    ///    recorded CLI commands to `controller_verify_fn` (see
    ///    `install_via_rustup_happy_paths` and `install_via_rustup_unhappy_paths` for
    ///    complete callers).
    ///
    /// ```text
    /// Controller (outer `cargo test` process; ENV_VAR_KEY_ISOLATED_PROCESS unset)
    ///   └── MockToolchain::<Variant>.run_isolated_test(test_filter, controlled_fn, controller_verify_fn)
    ///         ├── is_isolated_process() == false (skips `controlled_fn`)
    ///         ├── Creates HermeticExecContext/{bin, rustup_home, cargo_home, invocations.log}
    ///         ├── Writes cached mock binary → bin/rustup{EXE_SUFFIX}, bin/cargo{EXE_SUFFIX} (unless Absent)
    ///         └── Calls `spawn_isolated_process_with(test_filter, ...)` (`--exact`) with:
    ///               ├── ENV_VAR_KEY_ISOLATED_PROCESS          = "1"
    ///               ├── PATH                                  = hermetic (excludes ~/.cargo/bin)
    ///               ├── constants::ENV_VAR_KEY_RUSTUP_HOME    = TempDir/rustup_home
    ///               ├── constants::ENV_VAR_KEY_CARGO_HOME     = TempDir/cargo_home
    ///               ├── constants::ENV_VAR_KEY_MOCK_BEHAVIOR  = "<MockToolchain::as_str()>"
    ///               └── constants::ENV_VAR_KEY_MOCK_LOG_PATH  = "TempDir/invocations.log"
    ///               │
    ///               ▼
    /// Controlled (inner child of the same test binary; ENV_VAR_KEY_ISOLATED_PROCESS = "1")
    ///   └── Re-enters MockToolchain::<Variant>.run_isolated_test(...)
    ///         ├── is_isolated_process() == true → runs `controlled_fn()` and returns early
    ///         └── UpgradeJourney invokes `rustup` / `cargo` (Command + PTY)
    ///               │  (inherits ENV_VAR_KEY_MOCK_BEHAVIOR and ENV_VAR_KEY_MOCK_LOG_PATH)
    ///               ▼
    /// Mock Binary (`bin/rustup` or `bin/cargo`)
    ///   ├── Dispatches on argv[0] ("rustup" | "cargo") + ENV_VAR_KEY_MOCK_BEHAVIOR
    ///   ├── Appends "<bin> <args>" → ENV_VAR_KEY_MOCK_LOG_PATH (`invocations.log`)
    ///   └── Prints stdout / OSC 9;4 sequences and exits 0 or 1
    ///         │
    ///         ▼
    /// Controller reads `invocations.log`, drops TempDir, and runs `controller_verify_fn(recorded_commands)`
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if the disposable temp directory or mock executables cannot be created, if
    /// spawning the controlled process fails, if the controlled process does not pass, or
    /// if the invocations log file cannot be read for a non-[`Self::Absent`] scenario.
    ///
    /// [`ENV_VAR_KEY_ISOLATED_PROCESS`]: r3bl_tui::ENV_VAR_KEY_ISOLATED_PROCESS
    /// [`generate_isolated_process_test!`]: macro@r3bl_tui::generate_isolated_process_test
    /// [`HermeticExecContext`]: r3bl_tui::HermeticExecContext
    /// [`is_isolated_process`]: r3bl_tui::is_isolated_process
    /// [`spawn_isolated_process_with`]: r3bl_tui::spawn_isolated_process_with
    /// [`stdio`]: std::io
    /// [`UpgradeJourney`]: crate::self_upgrade::UpgradeJourney
    /// [module docs]: self
    pub fn run_isolated_test(
        self,
        test_filter: &str,
        controlled_fn: impl FnOnce(),
        controller_verify_fn: impl FnOnce(Vec<String>),
    ) {
        if is_isolated_process() {
            controlled_fn();
            return;
        }
        let recorded_commands = self.spawn_controlled_process(test_filter);
        controller_verify_fn(recorded_commands);
    }

    /// Creates the disposable [`HermeticExecContext`], spawns the isolated child test
    /// binary for `test_filter`, asserts `"1 passed"`, and returns the recorded CLI
    /// commands (empty for [`Self::Absent`]).
    ///
    /// # Host Isolation (3 Layers)
    ///
    /// Combines three isolation layers so a test can never leak into the host
    /// environment:
    ///
    /// 1. **Hermetic `PATH`** ([`env_policy::Path::BinDirOnly`]): Replaces `PATH`
    ///    completely instead of prepending onto the host's `PATH`.
    ///    - 🐧 **Linux** & 🍎 **macOS**: Sets `PATH` to `<temp_dir>/bin` alone (the
    ///      compiled binary needs no shell or `/usr/bin` utilities).
    ///    - 🪟 **Windows**: Sets `PATH` to `<temp_dir>/bin;<SystemRoot>\System32`
    ///      (provides `conhost.exe` for [`ConPTY`] while completely excluding
    ///      `.cargo\bin`).
    /// 2. **Quarantined `RUSTUP_HOME` & `CARGO_HOME`** ([`HermeticExecContext`]):
    ///    Redirects both into empty disposable folders inside `temp_dir`, so even if a
    ///    real toolchain binary were somehow launched, `~/.rustup` and `~/.cargo` remain
    ///    untouched.
    /// 3. **Native compiled binary** ([`compile_mock_binary`]): Ensures both
    ///    [`std::process::Command`] and [`PtySessionBuilder`] resolve the mock binaries
    ///    identically on every operating system.
    ///
    /// See the [module docs] and [`Self::run_isolated_test`] for orchestration details.
    ///
    /// [`ConPTY`]:
    ///     https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
    /// [`env_policy::Path::BinDirOnly`]: r3bl_tui::env_policy::Path::BinDirOnly
    /// [`HermeticExecContext`]: r3bl_tui::HermeticExecContext
    /// [`PtySessionBuilder`]: r3bl_tui::core::pty::PtySessionBuilder
    /// [module docs]: self
    fn spawn_controlled_process(self, test_filter: &str) -> Vec<String> {
        // Layer 1: Strictly hermetic `PATH` excluding `~/.cargo/bin` and host `rustup` /
        // `cargo` (`<temp_dir>/bin` on Unix; `<temp_dir>/bin;<SystemRoot>\System32` on
        // Windows so ConPTY can locate `conhost.exe`, while `System32` never contains
        // `rustup.exe` or `cargo.exe`).
        let mut exec_ctx =
            HermeticExecContext::try_new(env_policy::General::Inherit).unwrap();

        // Layer 2: Quarantined `RUSTUP_HOME` and `CARGO_HOME` inside the disposable
        // temporary directory.
        let rustup_home = exec_ctx
            .get_temp_dir()
            .try_create_subdir(constants::SUBDIR_RUSTUP_HOME)
            .unwrap();
        let cargo_home = exec_ctx
            .get_temp_dir()
            .try_create_subdir(constants::SUBDIR_CARGO_HOME)
            .unwrap();
        exec_ctx.set_env_var(
            constants::ENV_VAR_KEY_RUSTUP_HOME,
            rustup_home.to_string_lossy(),
        );
        exec_ctx.set_env_var(
            constants::ENV_VAR_KEY_CARGO_HOME,
            cargo_home.to_string_lossy(),
        );

        let invocations_log = exec_ctx
            .get_temp_dir()
            .try_join(constants::FILE_INVOCATIONS_LOG)
            .unwrap();

        // Layer 3: Install cached native mock binaries and wire IPC env vars unless
        // simulating a machine with no toolchain installed (`Self::Absent`).
        if self != Self::Absent {
            compile_mock_binary::install_mock_binaries(&exec_ctx);
            exec_ctx.set_env_var(constants::ENV_VAR_KEY_MOCK_BEHAVIOR, self.as_str());
            exec_ctx.set_env_var(
                constants::ENV_VAR_KEY_MOCK_LOG_PATH,
                invocations_log.to_string_lossy(),
            );
        }

        // Re-enter only `test_filter` (`--exact`) inside the isolated child test binary.
        let output = spawn_isolated_process_with(test_filter, |cmd| {
            cmd.arg("--exact");
            exec_ctx.apply_env_to_std_command(cmd);
        });

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "Isolated mock toolchain controlled process failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
            output.status,
        );

        if self == Self::Absent {
            Vec::new()
        } else {
            fs::read_to_string(&invocations_log)
                .unwrap()
                .lines()
                .map(ToOwned::to_owned)
                .collect()
        }
    }

    /// Returns the string identifier for this scenario (passed via
    /// [`constants::ENV_VAR_KEY_MOCK_BEHAVIOR`] when mock binaries are installed).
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
            Self::Absent => constants::ENV_VAR_VAL_ABSENT,
        }
    }
}

mod compile_mock_binary {
    //! Compiles a single cross-platform native mock binary via `rustc` once per test
    //! process and copies its cached bytes into each test's disposable
    //! [`HermeticExecContext`].
    //!
    //! # Process-Wide Cache vs. Per-Test Contexts
    //!
    //! When `cargo test` runs this crate's library tests, it compiles **one test binary**
    //! and starts it as **one OS process**. Inside that single process, the Rust test
    //! harness runs `#[test]` functions in parallel on **separate OS threads**:
    //!
    //! ```text
    //! Outer `cargo test` process (1 OS process, 1 compiled test binary)
    //! ├── static MOCK_EXE_BYTES: OnceLock<Vec<u8>>                      ◄─ compiled ONCE,
    //! │                                                                    shared by all threads
    //! ├── Thread 1 (#[test]): MockToolchain::Happy.run_isolated_test()  ─► TempDir #1
    //! │                                                                    /bin/{rustup,cargo}
    //! ├── Thread 2 (#[test]): MockToolchain::Absent.run_isolated_test() ─► TempDir #2
    //! │                                                                    /bin/ (empty)
    //! └── Thread 3 (#[test]): MockToolchain::...run_isolated_test()     ─► TempDir #3
    //!                                                                      /bin/{rustup,cargo}
    //! ```
    //!
    //! - **Process-wide bytes ([`MOCK_EXE_BYTES`]):**
    //!   [`get_or_compile_mock_binary_bytes`] runs `rustc` at most once per `cargo test`
    //!   process on the first test that runs a non-[`MockToolchain::Absent`] scenario and
    //!   stores the compiled executable bytes in [`MOCK_EXE_BYTES`]
    //!   ([`OnceLock<Vec<u8>>`][`OnceLock`]). Controlled child processes return early
    //!   inside [`MockToolchain::run_isolated_test`] before spawning or installing
    //!   binaries, so they never invoke `rustc`.
    //! - **Per-test context ([`HermeticExecContext`]):** Each `#[test]` creates its own
    //!   local [`HermeticExecContext`] ([`TempDir`]) inside
    //!   [`MockToolchain::run_isolated_test`]. [`install_mock_binaries`] copies the
    //!   cached bytes twice into that context's `bin/` folder (`rustup{EXE_SUFFIX}` and
    //!   `cargo{EXE_SUFFIX}`). Because every test owns a separate directory and
    //!   `invocations.log`, tests run in parallel without colliding and delete their temp
    //!   folders automatically on [`Drop`].
    //! - **Why [`OnceLock`]?** Compiles the binary once instead of on every test, and
    //!   ensures only one thread runs `rustc` when parallel test threads start together.
    //! - **Why `Vec<u8>` in RAM instead of `OnceLock<TempDir>`?** Rust never runs
    //!   [`Drop`] on `static` variables when a process exits, so a `static
    //!   OnceLock<TempDir>` would never delete its `/tmp` folder. Reading the compiled
    //!   bytes into RAM lets the local `compile_dir` drop and clean up `/tmp` right after
    //!   `rustc` finishes.
    //!
    //! # Two-Phase Code Generation & Dispatch
    //!
    //! 1. **Code generation (once per test process):** [`generate_mock_binary_source`]
    //!    uses `format!` (`{:?}`) to bake [`MockToolchain::as_str`] values into the
    //!    `match` arms of a standalone, zero-dependency `fn main()` program.
    //! 2. **Execution (per test):** Because `bin/rustup` and `bin/cargo` contain the
    //!    exact same compiled bytes, the binary checks `argv[0]` (`"rustup"` vs.
    //!    `"cargo"`) and reads [`constants::ENV_VAR_KEY_MOCK_BEHAVIOR`] from the
    //!    environment to pick the matching arm. Sharing [`MockToolchain::as_str`] across
    //!    both phases keeps the controller and standalone binary in sync without the mock
    //!    binary importing this crate.
    //!
    //! [`HermeticExecContext`]: r3bl_tui::HermeticExecContext
    //! [`MockToolchain::Absent`]: super::MockToolchain::Absent
    //! [`MockToolchain::as_str`]: super::MockToolchain::as_str
    //! [`MockToolchain::run_isolated_test`]: super::MockToolchain::run_isolated_test
    //! [`TempDir`]: r3bl_tui::TempDir

    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Process-wide cache of the compiled native mock executable bytes.
    static MOCK_EXE_BYTES: OnceLock<Vec<u8>> = OnceLock::new();

    /// Writes the cached native mock binary to `rustup{EXE_SUFFIX}` and
    /// `cargo{EXE_SUFFIX}` inside `exec_ctx.bin_dir` and marks both executable.
    ///
    /// See [`compile_mock_binary`] for caching and lifetime details.
    ///
    /// [`compile_mock_binary`]: self
    pub fn install_mock_binaries(exec_ctx: &HermeticExecContext) {
        let exe_bytes = get_or_compile_mock_binary_bytes();
        for stem in constants::MOCK_BINARY_STEMS {
            let file_name = format!("{stem}{}", env::consts::EXE_SUFFIX);
            exec_ctx.try_write_exec_file(file_name, exe_bytes).unwrap();
        }
    }

    /// Compiles a zero-dependency native mock executable once per test binary and caches
    /// its raw bytes in [`MOCK_EXE_BYTES`] so the compilation temp directory drops
    /// immediately.
    fn get_or_compile_mock_binary_bytes() -> &'static [u8] {
        MOCK_EXE_BYTES.get_or_init(|| {
            let mock_source = generate_mock_binary_source();

            let compile_dir = try_create_temp_dir().unwrap();
            let src_path = compile_dir.try_join(constants::FILE_MOCK_SOURCE).unwrap();
            let exe_path = compile_dir
                .try_join(format!(
                    "{}{}",
                    constants::BIN_STEM_MOCK_TOOLCHAIN,
                    env::consts::EXE_SUFFIX,
                ))
                .unwrap();
            fs::write(&src_path, mock_source).unwrap();

            let rustc = env::var_os(constants::ENV_VAR_KEY_RUSTC)
                .unwrap_or_else(|| OsString::from(constants::BIN_DEFAULT_RUSTC));
            let output = Command::new(&rustc)
                .arg(&src_path)
                .arg(constants::RUSTC_ARG_OUTPUT)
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
    /// [`constants`], [`MockToolchain::as_str`], and [`OscSequence`] formatting.
    fn generate_mock_binary_source() -> String {
        let osc_progress_update =
            OscSequence::ProgressUpdate(pc!(constants::MOCK_PROGRESS_PERCENT).unwrap())
                .to_string();
        let osc_progress_cleared = OscSequence::ProgressCleared.to_string();
        let osc_build_error = format!(
            "{OSC_PROGRESS_START}{}{OSC_PROGRESS_END}",
            constants::OSC_PROGRESS_BUILD_ERROR_PARAMS,
        );

        let bin_rustup = constants::BIN_STEM_RUSTUP;
        let bin_cargo = constants::BIN_STEM_CARGO;
        let behavior_env_var = constants::ENV_VAR_KEY_MOCK_BEHAVIOR;
        let invocations_log_env_var = constants::ENV_VAR_KEY_MOCK_LOG_PATH;
        let wire_happy = MockToolchain::Happy.as_str();
        let wire_rustup_fail = MockToolchain::RustupNonZeroAfterProbe.as_str();
        let wire_cargo_osc_fail = MockToolchain::CargoBuildErrorOscNonZero.as_str();

        format!(
            r#"use std::{{env, fs::OpenOptions, io::Write, path::Path, process}};

fn main() {{
    let mut args = env::args();
    let argv0 = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let bin_name = match Path::new(&argv0).file_stem() {{
        Some(stem) => stem.to_string_lossy().to_ascii_lowercase(),
        None => String::new(),
    }};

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
    let osc_progress_update = {osc_progress_update:?};
    let osc_progress_cleared = {osc_progress_cleared:?};
    let osc_build_error = {osc_build_error:?};

    let exit_code = match (bin_name.as_str(), behavior.as_str()) {{
        ({bin_rustup:?}, {wire_happy:?}) => {{
            println!("info: syncing channel updates for 'nightly'");
            println!("info: installing component 'cargo'");
            0
        }}
        ({bin_cargo:?}, {wire_happy:?}) => {{
            println!("{{osc_progress_update}}");
            println!("{{osc_progress_cleared}}");
            0
        }}
        ({bin_rustup:?}, {wire_rustup_fail:?}) => {{
            if rest.first().map(String::as_str) == Some("--version") {{
                0
            }} else {{
                println!("error: toolchain download failed");
                1
            }}
        }}
        ({bin_cargo:?}, {wire_rustup_fail:?}) => 0,
        ({bin_rustup:?}, {wire_cargo_osc_fail:?}) => {{
            println!("info: syncing channel updates for 'nightly'");
            0
        }}
        ({bin_cargo:?}, {wire_cargo_osc_fail:?}) => {{
            println!("{{osc_progress_update}}");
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

mod constants {
    //! Subdirectory names, file names, compiler args, and env-var IPC keys and values
    //! shared between [`MockToolchain`] (controller) and [`compile_mock_binary`]
    //! (compiled mock binary).
    //!
    //! # Env-Var IPC Protocol
    //!
    //! All non-[`MockToolchain::Absent`] scenarios run the same native mock executable
    //! built by [`compile_mock_binary`]. The controller passes per-test instructions to
    //! that binary through two environment variables, which the controlled process and
    //! its spawned `Command` / [`PTY`] children inherit automatically:
    //!
    //! - [`ENV_VAR_KEY_MOCK_BEHAVIOR`]: Tells the fake binary which [`MockToolchain`]
    //!   scenario to simulate when invoked.
    //! - [`ENV_VAR_KEY_MOCK_LOG_PATH`]: Points to the context's [`FILE_INVOCATIONS_LOG`],
    //!   where each invocation appends `"<bin_name> <args...>"` for
    //!   [`MockToolchain::run_isolated_test`] to pass to `controller_verify_fn`.
    //!
    //! [`compile_mock_binary`]: super::compile_mock_binary
    //! [`MockToolchain::Absent`]: super::MockToolchain::Absent
    //! [`MockToolchain::run_isolated_test`]: super::MockToolchain::run_isolated_test
    //! [`MockToolchain`]: super::MockToolchain
    //! [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal

    /// Subdirectory under the hermetic root used as quarantined `RUSTUP_HOME`.
    pub const SUBDIR_RUSTUP_HOME: &str = "rustup_home";

    /// Subdirectory under the hermetic root used as quarantined `CARGO_HOME`.
    pub const SUBDIR_CARGO_HOME: &str = "cargo_home";

    /// File under the hermetic root where each mock binary invocation appends a line.
    pub const FILE_INVOCATIONS_LOG: &str = "invocations.log";

    /// Standard Rustup environment variable overriding `~/.rustup`.
    pub const ENV_VAR_KEY_RUSTUP_HOME: &str = "RUSTUP_HOME";

    /// Standard Cargo environment variable overriding `~/.cargo`.
    pub const ENV_VAR_KEY_CARGO_HOME: &str = "CARGO_HOME";

    /// Env var key carrying the active [`MockToolchain`] string value to the mock binary.
    ///
    /// [`MockToolchain`]: super::MockToolchain
    pub const ENV_VAR_KEY_MOCK_BEHAVIOR: &str = "R3BL_MOCK_BEHAVIOR";

    /// Env var key carrying the path to [`FILE_INVOCATIONS_LOG`] where each mock
    /// invocation appends its recorded command line.
    pub const ENV_VAR_KEY_MOCK_LOG_PATH: &str = "R3BL_MOCK_LOG_PATH";

    /// Env var value for [`MockToolchain::Happy`].
    ///
    /// [`MockToolchain::Happy`]: super::MockToolchain::Happy
    pub const ENV_VAR_VAL_HAPPY: &str = "happy";

    /// Env var value for [`MockToolchain::RustupNonZeroAfterProbe`][variant].
    ///
    /// [variant]: super::MockToolchain::RustupNonZeroAfterProbe
    pub const ENV_VAR_VAL_RUSTUP_FAIL_AFTER_PROBE: &str = "rustup_fail_after_probe";

    /// Env var value for [`MockToolchain::CargoBuildErrorOscNonZero`][variant].
    ///
    /// [variant]: super::MockToolchain::CargoBuildErrorOscNonZero
    pub const ENV_VAR_VAL_CARGO_BUILD_ERROR_OSC: &str = "cargo_build_error_osc";

    /// String identifier for [`MockToolchain::Absent`].
    ///
    /// [`MockToolchain::Absent`]: super::MockToolchain::Absent
    pub const ENV_VAR_VAL_ABSENT: &str = "absent";

    /// Installed binary stem for the fake `rustup` executable (`bin/rustup{EXE_SUFFIX}`).
    pub const BIN_STEM_RUSTUP: &str = "rustup";

    /// Installed binary stem for the fake `cargo` executable (`bin/cargo{EXE_SUFFIX}`).
    pub const BIN_STEM_CARGO: &str = "cargo";

    /// All binary stems installed into `exec_ctx.bin_dir` by
    /// [`compile_mock_binary::install_mock_binaries`][install].
    ///
    /// [install]: super::compile_mock_binary::install_mock_binaries
    pub const MOCK_BINARY_STEMS: [&str; 2] = [BIN_STEM_RUSTUP, BIN_STEM_CARGO];

    /// Temporary source filename written during one-time mock binary compilation.
    pub const FILE_MOCK_SOURCE: &str = "mock_toolchain.rs";

    /// Temporary output executable stem written during one-time mock binary compilation.
    pub const BIN_STEM_MOCK_TOOLCHAIN: &str = "mock_toolchain";

    /// Cargo/Rust environment variable overriding the `rustc` compiler path.
    pub const ENV_VAR_KEY_RUSTC: &str = "RUSTC";

    /// Default `rustc` compiler binary name when [`ENV_VAR_KEY_RUSTC`] is unset.
    pub const BIN_DEFAULT_RUSTC: &str = "rustc";

    /// `rustc` CLI flag specifying the output executable path.
    pub const RUSTC_ARG_OUTPUT: &str = "-o";

    /// Sample progress percentage (`50%`) emitted via [`OscSequence::ProgressUpdate`] by
    /// the mock `cargo` binary.
    ///
    /// [`OscSequence::ProgressUpdate`]: r3bl_tui::OscSequence::ProgressUpdate
    pub const MOCK_PROGRESS_PERCENT: u8 = 50;

    /// `OSC 9;4` `{state};{progress}` parameter payload (`"2;0"`) encoding
    /// [`OscPtyEvent::BuildError`] for [`PtyOscProgressScanner`].
    ///
    /// [`OscPtyEvent::BuildError`]: r3bl_tui::OscPtyEvent::BuildError
    /// [`PtyOscProgressScanner`]: r3bl_tui::PtyOscProgressScanner
    pub const OSC_PROGRESS_BUILD_ERROR_PARAMS: &str = "2;0";
}
