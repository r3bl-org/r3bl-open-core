// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Compiles a single cross-platform native mock binary via `rustc` once per test process
//! and copies its cached bytes into each test's disposable [`MockToolchainSandbox`].
//!
//! # Process-Wide Cache vs. Per-Test Sandboxes
//!
//! When `cargo test` runs this crate's library tests, it compiles **one test binary** and
//! starts it as **one OS process**. Inside that single process, the Rust test harness
//! runs `#[test]` functions concurrently on **separate threads**:
//!
//! ```text
//! Outer `cargo test` process (1 OS process, 1 compiled test binary)
//! ├── static MOCK_EXE_BYTES: OnceLock<Vec<u8>>                  ◄── compiled ONCE, shared by all threads
//! │
//! ├── Thread 1 (#[test]): MockToolchainSandbox::new(Some(..))   ──► TempDir #1/bin/{rustup,cargo}
//! ├── Thread 2 (#[test]): MockToolchainSandbox::new(None)       ──► TempDir #2/bin/ (empty)
//! └── Thread 3 (#[test]): MockToolchainSandbox::new(Some(..))   ──► TempDir #3/bin/{rustup,cargo}
//! ```
//!
//! - **Process-wide bytes ([`MOCK_EXE_BYTES`]):** [`get_or_compile_mock_binary_bytes`]
//!   runs `rustc` at most once per `cargo test` process on the first test that passes
//!   `Some(...)` and stores the compiled executable bytes in [`MOCK_EXE_BYTES`]
//!   ([`OnceLock<Vec<u8>>`][`OnceLock`]). Controlled child processes return early before
//!   calling [`MockToolchainSandbox::new`], so they never invoke `rustc`.
//! - **Per-test sandbox ([`MockToolchainSandbox`]):** Each `#[test]` creates its own
//!   local sandbox backed by a uniquely named [`TempDir`] ([`try_create_temp_dir`]).
//!   [`install_mock_binaries`] copies the cached bytes twice into that sandbox's `bin/`
//!   folder (`rustup{EXE_SUFFIX}` and `cargo{EXE_SUFFIX}`). Because every test owns a
//!   separate directory and `invocations.log`, tests run concurrently without colliding
//!   and delete their temp folders automatically on [`Drop`].
//! - **Why [`OnceLock`]?** Compiles the binary once instead of on every test, and ensures
//!   only one thread runs `rustc` when parallel test threads start together.
//! - **Why `Vec<u8>` in RAM instead of `OnceLock<TempDir>`?** Rust never runs [`Drop`] on
//!   `static` variables when a process exits, so a `static OnceLock<TempDir>` would never
//!   delete its `/tmp` folder. Reading the compiled bytes into RAM lets the local
//!   `compile_dir` drop and clean up `/tmp` right after `rustc` finishes.
//!
//! # Two-Phase Code Generation & Dispatch
//!
//! 1. **Code generation (once per test process):** [`generate_mock_binary_source`] uses
//!    `format!` (`{:?}`) to bake [`MockToolchain::as_str`] values from [`constants`] into
//!    the `match` arms of a standalone, zero-dependency `fn main()` program.
//! 2. **Execution (per test):** Because `bin/rustup` and `bin/cargo` contain the exact
//!    same compiled bytes, the binary checks `argv[0]` (`"rustup"` vs. `"cargo"`) and
//!    reads [`constants::ENV_VAR_KEY_MOCK_BEHAVIOR`] from the environment to pick the
//!    matching arm. Sharing [`MockToolchain::as_str`] across both phases keeps the
//!    controller and standalone binary in sync without the mock binary importing this
//!    crate.
//!
//! [`MockToolchainSandbox::new`]: super::MockToolchainSandbox::new
//! [`MockToolchainSandbox`]: super::MockToolchainSandbox
//! [`TempDir`]: r3bl_tui::TempDir

use super::{MockToolchain, constants};
use r3bl_tui::{OSC_PROGRESS_END, OSC_PROGRESS_START, OscSequence, pc,
               try_create_temp_dir, try_set_file_executable};
use std::{env, ffi::OsString, fs, path::Path, process::Command, sync::OnceLock};

/// Process-wide cache of the compiled native mock executable bytes.
static MOCK_EXE_BYTES: OnceLock<Vec<u8>> = OnceLock::new();

/// Writes the cached native mock binary to `rustup{EXE_SUFFIX}` and `cargo{EXE_SUFFIX}`
/// inside `bin_dir` and marks both executable.
///
/// See [`mock_binary_compiler`] for caching and lifetime details.
///
/// [`mock_binary_compiler`]: super::mock_binary_compiler
pub fn install_mock_binaries(bin_dir: &Path) {
    let exe_bytes = get_or_compile_mock_binary_bytes();
    let suffix = env::consts::EXE_SUFFIX;
    for stem in ["rustup", "cargo"] {
        let target_path = bin_dir.join(format!("{stem}{suffix}"));
        fs::write(&target_path, exe_bytes).unwrap();
        try_set_file_executable(&target_path).unwrap();
    }
}

/// Compiles a zero-dependency native mock executable once per test binary and caches its
/// raw bytes in [`MOCK_EXE_BYTES`] so the compilation temp directory drops immediately.
fn get_or_compile_mock_binary_bytes() -> &'static [u8] {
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
/// [`constants`], [`MockToolchain::as_str`], and [`OscSequence`] formatting.
fn generate_mock_binary_source() -> String {
    let osc_progress_50 = OscSequence::ProgressUpdate(pc!(50).unwrap()).to_string();
    let osc_progress_cleared = OscSequence::ProgressCleared.to_string();
    // `OSC 9;4;2;0` encodes `OscPtyEvent::BuildError` for `PtyOscProgressScanner`.
    let osc_build_error = format!("{OSC_PROGRESS_START}2;0{OSC_PROGRESS_END}");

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
