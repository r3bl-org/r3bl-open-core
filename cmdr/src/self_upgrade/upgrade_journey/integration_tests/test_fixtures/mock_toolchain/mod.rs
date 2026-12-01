// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Runs [`self_upgrade`] integration tests against fake `rustup` and `cargo` executables,
//! in a protected sandbox, instead of touching the host machine's real Rust toolchain.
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
//! - [`MockToolchain`]: Chooses which scenario the fake `rustup` and `cargo` binaries
//!   simulate ([`Happy`], [`RustupNonZeroAfterProbe`], or [`CargoBuildErrorOscNonZero`]).
//!   Pass `None` to [`MockToolchainSandbox::new`] to leave `PATH` without any toolchain
//!   installed.
//! - [`MockToolchainSandbox`]: Sets up the temporary directories, installs the fake
//!   binaries, launches the isolated controlled subprocess, and reads back every CLI call
//!   the controlled process made.
//!
//! ```ignore
//! use super::test_fixtures::{MockToolchain, MockToolchainSandbox};
//!
//! const TEST_FILTER: &str =
//!     "self_upgrade::upgrade_journey::integration_tests::my_mod::test_fallback";
//!
//! #[test]
//! fn test_fallback() {
//!     // 1. Controlled branch: runs inside the sealed sandbox with fake binaries.
//!     if MockToolchainSandbox::is_controlled_process() {
//!         // Run `UpgradeJourney::new(config).start()` and assert the expected outcome.
//!         return;
//!     }
//!
//!     // 2. Controller branch: creates the sandbox and spawns this test as a child.
//!     let sandbox = MockToolchainSandbox::new(Some(MockToolchain::Happy));
//!     sandbox.run_controlled_process(TEST_FILTER);
//!
//!     // 3. Verify the exact CLI invocations recorded by the mock binaries.
//!     assert_eq!(
//!         sandbox.read_invocations(),
//!         vec![
//!             "rustup --version",
//!             "rustup toolchain install nightly --force",
//!             "cargo +nightly install r3bl-cmdr --version 9.9.9 --force",
//!         ]
//!     );
//! }
//! ```
//!
//! ## Controller / Controlled Orchestration & Env-Var IPC
//!
//! This sandbox follows the same self-spawning **Controller / Controlled** process
//! isolation pattern documented in [`generate_isolated_process_test!`], and delegates
//! spawning to [`spawn_isolated_process_with`] rather than invoking that macro directly
//! (because [`generate_isolated_process_test!`] only configures [`stdio`], whereas this
//! sandbox needs to inject a hermetic `PATH`, quarantined `RUSTUP_HOME`/`CARGO_HOME`, and
//! mock binary IPC env vars):
//!
//! 1. **Controller (parent test process):** When `cargo test` enters a test,
//!    [`ENV_VAR_KEY_ISOLATED_PROCESS`] is unset, so
//!    [`MockToolchainSandbox::is_controlled_process`] returns `false`. The test creates a
//!    [`MockToolchainSandbox::new`] for the desired [`MockToolchain`] (or `None` for an
//!    empty `PATH`) and calls [`MockToolchainSandbox::run_controlled_process`], which
//!    spawns a child copy of the test binary via [`spawn_isolated_process_with`] with
//!    [`ENV_VAR_KEY_ISOLATED_PROCESS`] set to `"1"` and the sealed environment below.
//! 2. **Controlled (child test process):** Re-entering the same `#[test]` sees
//!    [`MockToolchainSandbox::is_controlled_process`] return `true` and executes
//!    [`UpgradeJourney`] inside the sealed sandbox.
//! 3. **Verification:** Back in the controller,
//!    [`MockToolchainSandbox::read_invocations`] returns the ordered list of CLI calls
//!    recorded by the fake binaries (see `install_via_rustup_happy_paths` and
//!    `install_via_rustup_unhappy_paths` for complete callers).
//!
//! All sandboxes run the same native mock executable built by [`mock_binary_compiler`].
//! The controller passes per-test instructions to that binary through two environment
//! variables defined in [`constants`], which the controlled process and its spawned
//! `Command` / [`PTY`] children inherit automatically:
//!
//! - [`ENV_VAR_KEY_MOCK_BEHAVIOR`]: Tells the fake binary which [`MockToolchain`]
//!   scenario to simulate when invoked.
//! - [`ENV_VAR_KEY_MOCK_LOG_PATH`]: Points to the sandbox's `invocations.log` file, where
//!   each invocation appends `"<bin_name> <args...>"` for
//!   [`MockToolchainSandbox::read_invocations`] to verify.
//!
//! ```text
//! Controller (outer `cargo test` process; ENV_VAR_KEY_ISOLATED_PROCESS unset)
//!   ├── MockToolchainSandbox::new(Some(MockToolchain::...))  // or None for empty PATH
//!   │     ├── Creates TempDir/{bin, rustup_home, cargo_home, invocations.log}
//!   │     └── Writes cached mock binary → bin/rustup{EXE_SUFFIX}, bin/cargo{EXE_SUFFIX}
//!   └── MockToolchainSandbox::run_controlled_process(test_filter)
//!         │  Calls `spawn_isolated_process_with(test_filter, ...)` (`--exact`) with:
//!         │  ├── ENV_VAR_KEY_ISOLATED_PROCESS          = "1"
//!         │  ├── PATH                                  = hermetic (excludes ~/.cargo/bin)
//!         │  ├── RUSTUP_HOME                           = TempDir/rustup_home
//!         │  ├── CARGO_HOME                            = TempDir/cargo_home
//!         │  ├── constants::ENV_VAR_KEY_MOCK_BEHAVIOR  = "<MockToolchain::as_str()>"
//!         │  └── constants::ENV_VAR_KEY_MOCK_LOG_PATH  = "TempDir/invocations.log"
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
//! 1. **Hermetic `PATH`** ([`MockToolchainSandbox::build_hermetic_path`]): Replaces
//!    `PATH` completely instead of prepending onto the host's `PATH`.
//!    - 🐧 **Linux** & 🍎 **macOS**: Sets `PATH` to `<temp_dir>/bin` alone (the compiled
//!      binary needs no shell or `/usr/bin` utilities).
//!    - 🪟 **Windows**: Sets `PATH` to `<temp_dir>/bin;<SystemRoot>\System32` (provides
//!      `conhost.exe` for [`ConPTY`] while completely excluding `.cargo\bin`).
//! 2. **Quarantined `RUSTUP_HOME` & `CARGO_HOME`**
//!    ([`MockToolchainSandbox::apply_sandbox_env`]): Redirects both into empty disposable
//!    folders inside `temp_dir`, so even if a real toolchain binary were somehow
//!    launched, `~/.rustup` and `~/.cargo` remain untouched.
//! 3. **Native compiled binary** ([`mock_binary_compiler`]): Ensures both
//!    [`std::process::Command`] and [`PtySessionBuilder`] resolve the mock binaries
//!    identically on every operating system.
//!
//! [`CargoBuildErrorOscNonZero`]: MockToolchain::CargoBuildErrorOscNonZero
//! [`ConPTY`]:
//!     https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
//! [`ENV_VAR_KEY_ISOLATED_PROCESS`]: r3bl_tui::ENV_VAR_KEY_ISOLATED_PROCESS
//! [`ENV_VAR_KEY_MOCK_BEHAVIOR`]: constants::ENV_VAR_KEY_MOCK_BEHAVIOR
//! [`ENV_VAR_KEY_MOCK_LOG_PATH`]: constants::ENV_VAR_KEY_MOCK_LOG_PATH
//! [`generate_isolated_process_test!`]: macro@r3bl_tui::generate_isolated_process_test
//! [`Happy`]: MockToolchain::Happy
//! [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
//! [`PtySessionBuilder`]: r3bl_tui::core::pty::PtySessionBuilder
//! [`RustupNonZeroAfterProbe`]: MockToolchain::RustupNonZeroAfterProbe
//! [`self_upgrade`]: mod@crate::self_upgrade
//! [`spawn_isolated_process_with`]: r3bl_tui::spawn_isolated_process_with
//! [`stdio`]: std::io
//! [`UpgradeJourney`]: crate::self_upgrade::UpgradeJourney

// Attach.
mod constants;
mod mock_binary_compiler;
mod sandbox;

// Re-export.
pub use sandbox::*;
