# Task: Fix Cross-Platform Windows Test Failures & Harden Subprocess Isolation

## Overview

Running `/test-cross-platform` across Linux (`nazmul-mobile.local`), macOS
(`nazmul-mac.local`), and Windows (`nazmul-win.local`) passed all tests on Linux and
macOS, and surfaced **11 test failures on Windows** (`2` setup failures in
`r3bl-rust-analyzer-mcp-server` and `9` test failures in `r3bl-cmdr`), plus a dangerous
host-environment leak where Windows test stubs fell through to the host's real
`rustup.exe`.

This plan resolves all 11 Windows failures without production workarounds and locks down
toolchain subprocess tests across **all OSes** (Linux, macOS, and Windows) so test code
can never leak into or mutate the host environment (`~/.rustup`, `~/.cargo`).

---

## Workspace-Wide Host-Leakage Audit

Audit across all 5 workspace crates (`tui`, `cmdr`, `build-infra`,
`rust-analyzer-mcp-server`, `analytics_schema`):

1. **`cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_*`** —
   **The only tests that mutated `~/.rustup` / `~/.cargo`**, because they prepended
   `temp_dir/bin` onto the host's `PATH` and inherited `RUSTUP_HOME` and `CARGO_HOME`.
   Fixed in **Phase 4** below.
2. **`cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_*`** — Already
   safe: copies `env::current_exe()` into an isolated `temp_dir` before invoking
   `self_replace::self_replace`.
3. **`tui/src/core/script/git/git_test_fixtures.rs` & `env_source/conformance_tests/`** —
   Already safe: operate strictly inside `try_create_temp_dir()` and `BaseEnv::Hermetic`.
4. **Additional finding in `tui/src/core/script/package_manager.rs` (lines 334–341)** —
   `test_install_nonexistent_package` invokes `try_install_package(...)` against the real
   host package manager (`sudo apt/dnf/pacman/zypper install -y ...` on Linux;
   `brew install ...` on macOS, triggering real Homebrew queries/auto-update). Hardened in
   **Phase 5** below using stub binaries in a hermetic `PATH` subprocess.

---

## Implementation Plan

### Phase 1: Preserve `node_modules` & Auto-Bootstrap `mcp-inspector` in Fleet Skill

**Target file:** `.agents/skills/test-cross-platform/SKILL.md` _(updated in working tree)_

1. Add `--exclude='node_modules'` to `rsync` (Linux/macOS) and `--exclude=node_modules` to
   `tar -cz` (Windows) so Linux `node_modules/` never overwrites platform-specific shims
   (`.cmd` on Windows).
2. Preserve `rust-analyzer-mcp-server/node_modules/` in place during Windows's pre-sync
   stale-file purge alongside `.git` and `target/`.
3. Add an idempotent local check after syncing on all 3 OSes: if
   `rust-analyzer-mcp-server/node_modules/.bin/mcp-inspector` (`.cmd` on Windows) is
   missing, run `npm install` locally inside `rust-analyzer-mcp-server/` (never global
   `npm install -g`).

- [ ] **Mandatory manual review (Phase 1):**
    - [ ] `.agents/skills/test-cross-platform/SKILL.md`

---

### Phase 2: Remove `is_cargo_run()` Workaround in `r3bl_tui` (Fixes 2 Failures)

**Target file:** `tui/src/core/terminal_io/capabilities/capabilities_impl.rs`

**Brief History — How a Claude Code Workaround Crept In (and Why Removal Is Safe):**

1. **Origin (`2fa2210fd`, July 19, 2025, `Fixes: #435`):** Claude Code was debugging a
   Windows stack overflow and `crossterm` key-release bug (`.claude/settings.local.json`
   was modified in that same commit) by running `cargo run --example tui_apps` inside its
   own **headless Bash tool runner**, where `stdin`/`stdout`/`stderr` were pipes rather
   than a terminal. When `is_fully_uninteractive_terminal()` accurately returned
   `IsNotInteractive` and exited early instead of hitting the crash, Claude Code
   misdiagnosed its own non-TTY runner as _"cargo run on Windows redirects streams"_ and
   added an unmentioned `CARGO` / `CARGO_PKG_NAME` override to `tui/src/core/term.rs`. In
   reality, Cargo's `cargo run` spawns the target `.exe` with inherited Win32 console
   handles (`Stdio::inherit()`) and never redirects stdio.
2. **Creep into `is_tty_*` (`1365b11fa`, March 24, 2026, `fix-isatty-logic.md`):** Taking
   that old comment at face value during the `term.rs` consolidation moved the check out
   of `is_headless()` into `fn is_cargo_run()` inside `is_tty_stdin()`, `is_tty_stdout()`,
   and `is_tty_stderr()`.
3. **Band-aid on top of workaround (`fix-windows-tests-tui-term-api-and-mcp.md`):** Moving
   `is_cargo_run()` into `is_tty_*` immediately broke `r3bl_tui`'s own Windows
   interactivity tests (because `cargo test` sets `CARGO` and `CARGO_PKG_NAME` too), so
   `if cfg!(test) || std::env::var("R3BL_TEST_ISOLATED_PROCESS").is_ok() { return false; }`
   was added. Consequently, **all 3,235 `r3bl_tui` tests on Windows — including
   `test_pty_is_interactive`, `test_piped_stdin`, `test_piped_stdout`, and
   `test_disclaimer` — already run with `is_cargo_run() == false` and pass using pure
   `std::io::IsTerminal`**.
4. **Why keeping it broke `r3bl-cmdr`:** When downstream crates (`r3bl-cmdr`,
   `r3bl-build-infra`) run `cargo test`, `r3bl_tui` is compiled as a library dependency
   with `cfg!(test) == false`, while `cargo test` sets `CARGO` and `CARGO_PKG_NAME` —
   forcing every stream in downstream test binaries (and real piped `cargo run | ...`
   invocations) to falsely report `TtyStatus::IsTty`.

**Changes:**

1. Delete `fn is_cargo_run() -> bool` and its three call sites in `is_tty_stdin()`,
   `is_tty_stdout()`, and `is_tty_stderr()`, leaving `std::io::IsTerminal` (Win32
   `GetConsoleMode` + MSYS2 pipe detection) as the single source of truth on Windows just
   like macOS:

```rust
#[must_use]
pub fn is_tty_stdin() -> TtyStatus {
    #[cfg(unix)]
    {
        let result = match TERMINAL_LIB_BACKEND {
            TerminalLibBackend::Crossterm => std::io::stdin().is_terminal(),
            TerminalLibBackend::DirectToAnsi => rustix::termios::isatty(std::io::stdin()),
        };
        if result {
            TtyStatus::IsTty
        } else {
            TtyStatus::IsNotTty
        }
    }
    #[cfg(not(unix))]
    {
        if std::io::stdin().is_terminal() {
            TtyStatus::IsTty
        } else {
            TtyStatus::IsNotTty
        }
    }
}
```

_(Same clean removal in `is_tty_stdout()` and `is_tty_stderr()`.)_

- [ ] **Mandatory manual review (Phase 2):**
    - [ ] `tui/src/core/terminal_io/capabilities/capabilities_impl.rs`

---

### Phase 3: Account for Windows Loopback `WSAECONNREFUSED` Retry Window (Fixes 2 Failures)

**Target file:**
`cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_unhappy_paths.rs`

**Root cause:** Windows retransmits TCP `SYN` packets on loopback (`127.0.0.1`) for
`~2.0–2.1s` before returning `WSAECONNREFUSED`, racing against
`DEFERRED_CHECK_FETCH_MANIFEST_URL_TIMEOUT` (`2s`). Production behavior
(`ExitOutcome::CheckFailed` with no cooldown file written) is identical whether the 2s
deadline or `WSAECONNREFUSED` wins first.

**Changes:**

Keep `DEFERRED_CHECK_FETCH_MANIFEST_URL_TIMEOUT = 2s` untouched in production, and update
lines 188–197 of
`scenario_manifest_connection_refused_returns_check_failed_without_cooldown`:

```rust
        ExitOutcome::CheckFailed(journey) => match journey.get_state().error {
            CheckFailedError::FetchManifest(
                FetchManifestError::HttpRequestFailed { ref src_err, .. },
            ) => {
                #[cfg(unix)]
                assert!(src_err.is_connect());

                // Windows retransmits loopback TCP SYN packets for ~2.0-2.1s before
                // surfacing WSAECONNREFUSED, racing against the 2s deferred timeout.
                #[cfg(windows)]
                assert!(src_err.is_connect() || src_err.is_timeout());
            }
            ref other => {
                panic!("Expected HttpRequestFailed(connect/timeout), got {other:?}")
            }
        },
```

- [ ] **Mandatory manual review (Phase 3):**
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_unhappy_paths.rs`

---

### Phase 4: Shared Hermetic Mock Toolchain Runner & Native Mock Binary (Fixes 5 Failures)

**Target files:**

- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
  _(new)_
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mod.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`

**Root cause:** On Windows, `std::process::Command::new("rustup")` only searches `PATH`
for `.exe` binaries (ignoring `.cmd` scripts), and `CreateProcessW` in `portable_pty`
cannot directly execute `.cmd` files. Because the tests prepended `temp_dir/bin` onto the
host's `PATH`, execution fell through to the host's real `rustup.exe`.

**Design (`test_fixtures/mock_toolchain.rs`):**

1. **Single shared fixture (`#[cfg(any(test, doc))]` via parent)** replacing the
   duplicated mock generators in `install_via_rustup_happy_paths.rs` and
   `install_via_rustup_unhappy_paths.rs`:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockToolchain {
    /// Both `rustup` and `cargo` succeed (`0`) and emit progress/OSC output.
    Happy,
    /// `rustup --version` exits `0`; `rustup toolchain install ...` exits `1`.
    RustupNonZeroAfterProbe,
    /// `rustup` exits `0`; `cargo` emits `OSC 9;4;1;50` + `OSC 9;4;2;0` and exits `1`.
    CargoBuildErrorOscNonZero,
    /// Leaves `bin/` empty so no `rustup` or `cargo` executable exists on `PATH`.
    Absent,
}
```

2. **3-Layer Host Isolation (`MockToolchain::run_isolated_test`):**
    - **Layer 1 — Hermetic `PATH` on ALL OSes (never inherits host `PATH` or
      `~/.cargo/bin`):**
        - Unix: `<bin_dir>` only
        - Windows: `<bin_dir>;<SystemRoot>\System32` (falling back to
          `C:\Windows\System32`)
    - **Layer 2 — Quarantined `RUSTUP_HOME` & `CARGO_HOME`:**
        - `RUSTUP_HOME` -> `<temp_dir>/rustup_home`
        - `CARGO_HOME` -> `<temp_dir>/cargo_home`
    - **Layer 3 — Single shared closure-based entry point:**
        - Both `install_via_rustup_happy_paths.rs` and
          `install_via_rustup_unhappy_paths.rs` call
          `MockToolchain::<Variant>.run_isolated_test(test_filter, controlled_fn, controller_verify_fn)`,
          which encapsulates `is_isolated_process()` dispatch internally, creates a
          disposable `HermeticExecContext`, runs the isolated subprocess, asserts
          `"1 passed"`, reads `invocations.log`, drops the temp dir, and passes the
          recorded CLI commands to `controller_verify_fn`.

3. **Single Cross-Platform Native Mock Binary (`mod constants`,
   `mod compile_mock_binary`):**
    - Compiles a zero-dependency Rust mock source once per test binary via
      `env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"))` into a
      `OnceLock<Vec<u8>>` (compiling inside a disposable `try_create_temp_dir()` that
      drops immediately after `fs::read`, leaving zero leaked temp directories).
    - Each non-`Absent` run writes those cached bytes to `bin_dir/rustup{EXE_SUFFIX}` and
      `bin_dir/cargo{EXE_SUFFIX}` on **Linux, macOS, and Windows alike** (no shell-script
      vs `.exe` duplication). The mock binary inspects `argv[0]` (`file_stem` ->
      `"rustup"` or `"cargo"`), appends its invocation line to `R3BL_MOCK_LOG_PATH`,
      writes stdout / raw `OSC 9;4` sequences, flushes stdout, and exits with the
      behavior-appropriate code.

- [ ] **Mandatory manual review (Phase 4):**
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mod.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`

---

### Phase 5: Harden `test_install_nonexistent_package` in `package_manager.rs`

**Target file:** `tui/src/core/script/package_manager.rs`

**Rationale:** Keep `test_install_nonexistent_package` testing the `try_install_package`
failure paths, while ensuring it never invokes real `sudo` / `apt` / `dnf` / `pacman` /
`zypper` / `brew` on the host machine.

**Design:**

Use the same Controller / Controlled subprocess isolation pattern with a strictly hermetic
`PATH` (`PATH = <temp_dir/bin>` on Unix; `PATH = <temp_dir/bin>;<SystemRoot>\System32` on
Windows):

1. **Unix (`#[cfg(unix)]`):** Controller writes stub `#!/bin/sh` scripts in
   `temp_dir/bin/`:
    - `apt-get`: exits `0` on `--version` so `PackageManager::detect()` deterministically
      selects `PackageManager::Apt`.
    - `sudo`: logs its arguments (`sudo apt install -y ...`), writes
      `"E: Unable to locate package ..."` to `stderr`, and exits `100` — deterministically
      exercising `PackageManagerError::InstallFailed` without touching host `sudo` or
      system package locks.
2. **All platforms (empty `PATH` branch):** Also verify that when `PATH` contains no
   package manager binaries (`temp_dir/empty_bin`), `try_install_package(...)` returns
   `Err(PackageManagerError::UnsupportedSystem)`.

- [ ] **Mandatory manual review (Phase 5):**
    - [ ] `tui/src/core/script/package_manager.rs`

---

### Phase 6: Local Verification & Full Cross-Platform Fleet Run

1. Run `./check.fish --quick` locally and audit `git diff` across all modified files.
2. Execute `/test-cross-platform`:
    - Sync to `nazmul-mobile.local` (Linux), `nazmul-mac.local` (macOS), and
      `nazmul-win.local` (Windows) — verifying `node_modules` preservation and automatic
      local `npm install` on Windows.
    - Run full workspace tests across all 3 platforms (`./check.fish --test` on
      Linux/macOS; `cargo test --workspace --no-fail-fast` on Windows) and verify **0
      failures** across every crate (`r3bl_tui`, `r3bl-cmdr`, `r3bl-build-infra`,
      `r3bl-rust-analyzer-mcp-server`, `r3bl_analytics_schema`).

---

### Phase 7: Unify Isolated Process Test Fixtures & Simplify Callers

**Target files:**

- `tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_happy_paths.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`
- `tui/src/core/script/package_manager.rs`

**Changes:**

1. **Shared `r3bl_tui` spawning primitive:** Renamed `ISOLATED_PROCESS_ENV_VAR` to
   `ENV_VAR_KEY_ISOLATED_PROCESS` (`"R3BL_ISOLATED_PROCESS"`), added
   `is_isolated_process()`, and added
   `spawn_isolated_process_with(test_filter, configure_cmd)` in
   `generate_isolated_process_test.rs`, with `spawn_isolated_process` delegating to it.
   Every isolated subprocess caller now automatically inherits `suppress_wer_dialogs()`,
   `new_isolated_test_command()` (`CREATE_NO_WINDOW` on Windows),
   `--test-threads 1 --nocapture`, `RUST_BACKTRACE=1`, and
   `ENV_VAR_KEY_ISOLATED_PROCESS=1`.
2. **Simplify `deferred_upgrade_happy_paths.rs`:** Replaced the custom
   `ISOLATED_NON_TTY_PROMPT_ENV_VAR`, test-filter constants, and manual
   `run_non_tty_prompt_coordinator` with `r3bl_tui::generate_isolated_process_test!` and
   `r3bl_tui::generate_async_isolated_process_test!`.
3. **Align `mock_toolchain.rs` & `package_manager.rs`:** Migrated
   `MockToolchain::run_isolated_test` and both `package_manager.rs` isolated tests onto
   `spawn_isolated_process_with` and `is_isolated_process()`, aligned all naming and docs
   to `r3bl_tui`'s **Controller / Controlled** terminology, standardized IPC env var
   constants (`ENV_VAR_KEY_ISOLATED_PROCESS`, `ENV_VAR_KEY_MOCK_BEHAVIOR`,
   `ENV_VAR_KEY_MOCK_LOG_PATH`), simplified the fixture into a single flat
   `test_fixtures/mock_toolchain.rs` exposing `MockToolchain` (`Happy`,
   `RustupNonZeroAfterProbe`, `CargoBuildErrorOscNonZero`, `Absent`) with a closure-based
   `run_isolated_test(test_filter, controlled_fn, controller_verify_fn)` method (no
   wrapper struct), and exposed `mock_toolchain` to `cargo doc` via
   `#[cfg(any(test, doc))]`.

---

### Phase 8: Promote `HermeticExecContext` into `tui/src/core/script/`

Promote the general-purpose RAII directory (`cwd`, `bin/`, `home/`, `tmp/`) and
process-environment containment layer out of `mock_toolchain.rs` into `r3bl_tui`
(`tui/src/core/script/hermetic_exec_context/`), aligned directly with `env_source`'s
[`BaseEnv`] (`Hermetic` vs. `Inherit`) and `EnvMap`.

#### Exact Public Types & Signatures

**1. Shared `BaseEnv` command applicator (`tui/src/core/script/env_source/args.rs`):**

```rust
impl BaseEnv {
    /// Applies this base environment to a [`std::process::Command`] (`env_clear()` +
    /// `envs(map)` when [`BaseEnv::Hermetic`]; no-op when [`BaseEnv::Inherit`]).
    pub fn apply_to_std_command(&self, cmd: &mut std::process::Command);
}
```

**2. `HermeticExecContext` (`tui/src/core/script/hermetic_exec_context/`):**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvScope {
    /// Clears ambient host env (`env_clear()`) and seeds a deterministic OS baseline
    /// pointing into disposable `home/` and `tmp/` subfolders inside
    /// `HermeticExecContext::temp_dir`:
    /// - Unix: `HOME`, `TMPDIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`,
    ///   `USER="hermetic"`, `LOGNAME="hermetic"`, `PATH`
    /// - Windows: `USERPROFILE`, `TEMP`, `TMP`, `USERNAME="hermetic"`, `SystemRoot`,
    ///   `ComSpec`, `PATHEXT`, `PATH`
    Hermetic,

    /// Inherits the ambient parent process environment, overriding only `PATH` (per
    /// [`PathScope`]) and any explicit `set_env_var(...)` keys.
    Inherit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathScope {
    /// `HermeticExecContext::bin_dir` + minimal OS system dirs (`/usr/bin:/bin` on Unix;
    /// `<SystemRoot>\System32;<SystemRoot>` on Windows).
    BinDirAndSystem,

    /// `HermeticExecContext::bin_dir` alone on Unix; `<bin_dir>;<SystemRoot>\System32` on
    /// Windows (`System32` provides `conhost.exe` for Windows `ConPTY`).
    BinDirOnly,
}

#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum HermeticExecContextError {
    #[error("Failed to create temporary directory for hermetic execution context")]
    CreateTempDir(#[source] TempDirError),
    #[error("Failed to create directory '{}'", path.display())]
    CreateDir {
        path: PathBuf,
        #[source]
        src_err: std::io::Error,
    },
    #[error("Failed to write staged file '{}'", path.display())]
    WriteStagedFile {
        path: PathBuf,
        #[source]
        src_err: std::io::Error,
    },
    #[error("Failed to mark staged binary '{}' executable", path.display())]
    SetExecutable {
        path: PathBuf,
        #[source]
        src_err: FilePermissionsError,
    },
    #[error("Failed to join PATH entries for hermetic execution context")]
    JoinPaths(#[source] std::env::JoinPathsError),
}

#[derive(Debug)]
pub struct HermeticExecContext { /* temp_dir, current_working_dir, bin_dir, env_state: EnvState */ }

impl HermeticExecContext {
    pub fn try_new(
        env_scope: EnvScope,
        path_scope: PathScope,
    ) -> Result<Self, HermeticExecContextError>;

    #[must_use] pub fn temp_dir(&self) -> &Path;
    #[must_use] pub fn current_working_dir(&self) -> &Path;
    #[must_use] pub fn bin_dir(&self) -> &Path;
    #[must_use] pub fn maybe_home_dir(&self) -> Option<&Path>;
    #[must_use] pub fn to_env_map(&self) -> EnvMap;

    pub fn set_env_var(&mut self, key: impl Into<String>, val: impl Into<String>);

    pub fn try_create_subdir(&self, rel_path: impl AsRef<Path>) -> Result<PathBuf, HermeticExecContextError>;
    pub fn try_install_native_binary(&self, stem: &str, exe_bytes: &[u8]) -> Result<PathBuf, HermeticExecContextError>;
    pub fn try_install_script(&self, file_name: &str, content: &str) -> Result<PathBuf, HermeticExecContextError>;

    #[must_use] pub fn tokio_command(&self, program: impl AsRef<OsStr>) -> TokioCommand;
    #[must_use] pub fn std_command(&self, program: impl AsRef<OsStr>) -> std::process::Command;
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand);
    pub fn apply_env_to_tokio_command(&self, cmd: &mut TokioCommand);
    pub fn apply_to_std_command(&self, cmd: &mut std::process::Command);
    pub fn apply_env_to_std_command(&self, cmd: &mut std::process::Command);
}
```

#### Steps

- [x] Add `BaseEnv::apply_to_std_command` in `tui/src/core/script/env_source/args.rs`,
      cross-link `HermeticExecContext` in `BaseEnv`'s rustdocs, and reuse
      `base_env.apply_to_std_command(&mut cmd)` inside
      `tui/src/core/script/env_source/run_shell.rs`.
- [x] Create
      `tui/src/core/script/hermetic_exec_context/{mod.rs, constants.rs, types.rs, context.rs}`
      with explicit `HermeticExecContext::try_new(env_scope, path_scope)` (no hidden
      defaults or builder), sum-type `EnvState`, and lossless `to_env_map()` (with
      `impl From<&HermeticExecContext> for BaseEnv` in `env_source/args.rs`), and wire
      `mod hermetic_exec_context; pub use hermetic_exec_context::*;` into
      `tui/src/core/script/mod.rs`.
- [x] Cross-reference `HermeticExecContext` from the `# Warning` doc section on
      `try_create_temp_dir_and_cd!` in `tui/src/core/script/temp_dir.rs` as the
      thread-safe / async-safe alternative.
- [x] Add unit and async command-execution tests covering `EnvScope` (`Hermetic` vs.
      `Inherit`), `PathScope` variants (`BinDirAndSystem` and `BinDirOnly`, including
      Windows `SystemRoot` / `ComSpec` / `PATHEXT` baseline), `BaseEnv::from(&ctx)`
      interop with `try_env_source` across both scopes, concurrent `current_working_dir`
      isolation without process `cwd` mutation, and staged binary execution.
- [x] Migrate `mock_toolchain.rs`
      (`cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`)
      and `tui/src/core/script/package_manager.rs`'s isolated tests onto
      `HermeticExecContext` and `is_isolated_process()`, removing the wrapper struct and
      duplicated `TempDir`, `bin_dir`, `build_hermetic_path`, and `chmod` logic.

---

### Phase 9: Simplify `HermeticExecContext` Public API & Focus Rustdoc Causal Chain

Eliminate getter, passthrough, and unused command-stamper boilerplate on
`HermeticExecContext` (reducing its public methods from **16 down to 6**), co-locate
environment-only operations onto `pub enum EnvState`, enforce construction via a private
zero-sized witness token, and rewrite the rustdocs with an explicit causal chain, focused
purview, and concrete examples.

**Target files:**

- `tui/src/core/script/hermetic_exec_context/types.rs`
- `tui/src/core/script/hermetic_exec_context/context.rs`
- `tui/src/core/script/hermetic_exec_context/mod.rs`
- `tui/src/core/script/env_source/args.rs`
- `tui/src/core/script/package_manager.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`

#### Exact Public Types & Signatures

**1. `EnvState` (`tui/src/core/script/hermetic_exec_context/types.rs`):**

```rust
#[derive(Debug)]
pub enum EnvState {
    /// Clears the parent process's environment (`env_clear()`); owns the quarantined
    /// `home/` directory and full baseline + override environment map.
    Hermetic { home_dir: PathBuf, env_map: EnvMap },

    /// Keeps the parent process's environment; applies only `overrides` (`PATH` plus
    /// keys added via [`Self::set`]).
    Inherit { overrides: EnvMap },
}

impl EnvState {
    pub fn set(&mut self, key: impl Into<String>, val: impl Into<String>);
    pub fn apply_to_std_command(&self, cmd: &mut std::process::Command);
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand);
    #[must_use]
    pub fn to_env_map(&self) -> EnvMap;
}
```

**2. `HermeticExecContext` (`tui/src/core/script/hermetic_exec_context/context.rs`):**

```rust
#[derive(Debug)]
struct Witness;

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

    /// Resolved environment state built from [`EnvScope`] and [`PathScope`].
    pub env_state: EnvState,

    /// Zero-sized witness enforcing construction via [`Self::try_new`].
    _witness: Witness,
}

/// # Construction
impl HermeticExecContext {
    pub fn try_new(
        env_scope: EnvScope,
        path_scope: PathScope,
    ) -> Result<Self, HermeticExecContextError>;
}

/// # Staging Directories and Executables
impl HermeticExecContext {
    pub fn try_install_script(
        &self,
        file_name: &str,
        content: &str,
    ) -> Result<PathBuf, HermeticExecContextError>;

    pub fn try_install_native_binary(
        &self,
        stem: &str,
        exe_bytes: &[u8],
    ) -> Result<PathBuf, HermeticExecContextError>;

    pub fn try_create_subdir(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<PathBuf, HermeticExecContextError>;
}

/// # Creating Commands
impl HermeticExecContext {
    #[must_use]
    pub fn tokio_command(&self, program: impl AsRef<OsStr>) -> TokioCommand;

    #[must_use]
    pub fn std_command(&self, program: impl AsRef<OsStr>) -> std::process::Command;
}
```

**3. `BaseEnv` Integration (`tui/src/core/script/env_source/args.rs`):**

```rust
impl From<&HermeticExecContext> for BaseEnv {
    fn from(ctx: &HermeticExecContext) -> Self {
        Self::Hermetic(ctx.env_state.to_env_map())
    }
}
```

#### Rustdoc Structure & Purview Specification

Rewrite the `HermeticExecContext` struct-level rustdocs (and `mod.rs` summary) following
the Two-Layer Rule (Rust `std` baseline + R3BL `write-documentation` overlay):

1. **Opening 1-sentence summary:** State plainly what `HermeticExecContext` _is_: a
   temporary directory layout and environment configuration for [`std::process::Command`]
   and [`TokioCommand`] builders.
2. **`# Lifecycle` (explicit causal chain of who does what):**
    - `HermeticExecContext::try_new` creates `temp_dir` (`current_working_dir`, `bin_dir`,
      plus `home/`, `tmp/`, and Unix `xdg_*` under `EnvScope::Hermetic`) and initializes
      `env_state`.
    - Staging methods (`try_install_script`, `try_install_native_binary`,
      `try_create_subdir`) populate files and directories, and `ctx.env_state.set(...)`
      adds or overrides environment variables.
    - `tokio_command` and `std_command` copy `current_working_dir` and `env_state` onto a
      new command builder without borrowing `self` (while
      `ctx.env_state.apply_to_std_command(cmd)` or `apply_to_tokio_command(cmd)` stamps
      only the environment onto an existing command builder).
    - **Caller + OS:** `HermeticExecContext` never spawns, awaits, or supervises
      processes. The caller executes the configured command (for example via `Run::run` or
      `Command::output`) and **must keep `ctx` in scope until the child process exits**,
      after which [`Drop`] deletes `temp_dir`.
3. **`# Scope` (focused purview: what it does vs. does not do):**
    - **Does:** Avoid parent-process `std::env::set_current_dir` races across concurrent
      Tokio tasks or parallel test threads, and isolate `PATH`, `HOME`, `TMPDIR`, and XDG
      paths per `EnvScope` and `PathScope`.
    - **Does not:** Spawn, await, or terminate child processes, bind command lifetimes to
      `&self`, or enforce OS/kernel sandboxing on direct host path or network access.
4. **`# Examples` (2 concrete `no_run` doctests):**
    - **Example 1 (Direct command execution):** `try_new` -> `try_install_script` ->
      `ctx.env_state.set(...)` -> `ctx.tokio_command("...").run().await?`.
    - **Example 2 (Isolated `cargo test` child process):**
      `try_new(EnvScope::Inherit, PathScope::BinDirOnly)` +
      `spawn_isolated_process_with(..., |cmd| ctx.env_state.apply_to_std_command(cmd))`.

#### Steps

- [x] Promote `EnvState` to `pub enum EnvState` in
      `tui/src/core/script/hermetic_exec_context/types.rs`, co-locate `set`,
      `apply_to_std_command`, `apply_to_tokio_command`, and `to_env_map` on
      `impl EnvState`, and update `EnvScope` doc links (`EnvState::Hermetic` and
      `EnvState::set`).
- [x] Update `tui/src/core/script/hermetic_exec_context/context.rs`:
    - Make `temp_dir`, `current_working_dir`, `bin_dir`, and `env_state` `pub` fields
      alongside a private zero-sized `_witness: Witness` field.
    - Remove the 10 redundant methods (`temp_dir`, `current_working_dir`, `bin_dir`,
      `maybe_home_dir`, `set_env_var`, `to_env_map`, `apply_to_tokio_command`,
      `apply_env_to_tokio_command`, `apply_to_std_command`, `apply_env_to_std_command`),
      grouping the remaining **6** methods into 3 ordered `impl` blocks (`# Construction`,
      `# Staging Directories and Executables`, `# Creating Commands`).
    - Rewrite `HermeticExecContext` rustdocs (`# Lifecycle`, `# Scope`, and 2 `# Examples`
      `no_run` doctests) and update unit tests to use direct field access and
      `ctx.env_state`.
- [x] Tighten `tui/src/core/script/hermetic_exec_context/mod.rs` summary to match the
      focused purview and list `EnvState` under `types`.
- [x] Update callers in `tui/src/core/script/env_source/args.rs`,
      `tui/src/core/script/package_manager.rs`, and
      `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
      to use `ctx.temp_dir`, `ctx.current_working_dir`, `ctx.bin_dir`,
      `ctx.env_state.set(...)`, `ctx.env_state.apply_to_std_command(cmd)`, and
      `ctx.env_state.to_env_map()`.
- [x] Run `./check.fish --fmt`, `./check.fish --quick`, and audit `git diff` across all
      modified files.

---

### Phase 10: `EnvVarTable` Rename, `ExecEnv`, & `HermeticExecContextConfig` `+` DSL

Rename `EnvMap` -> `EnvVarTable` across `r3bl_tui`, remove the unused legacy
`tui/src/core/script/environment.rs` module, rename `types.rs` -> `config.rs`, rename
`EnvState` / `env_state` -> `ExecEnv` / `env` (`env_vars`, `env_vars_overrides`,
`to_env_var_table`), introduce `HermeticExecContextConfig` with fail-closed defaults
(`EnvPolicy::Hermetic` + `PathPolicy::BinDirOnly` via `From<()>`), and adopt the `+`-only
Elegant Constructor DSL (`impl Into<HermeticExecContextConfig>`, matching
`PtySessionConfig` in `tui/src/core/pty/pty_session/config.rs`, with no tuple `From`
impls).

**Target files:**

- `tui/src/core/common/type_aliases.rs`
- `tui/src/core/common/os_string_ext.rs`
- `tui/src/core/script/environment.rs` _(delete)_
- `tui/src/core/script/mod.rs`
- `tui/src/core/script/command_impl/command_run.rs`
- `tui/src/core/script/hermetic_exec_context/config.rs` _(renamed from `types.rs`)_
- `tui/src/core/script/hermetic_exec_context/mod.rs`
- `tui/src/core/script/hermetic_exec_context/context.rs`
- `tui/src/core/script/env_source/args.rs`
- `tui/src/core/script/env_source/core.rs`
- `tui/src/core/script/env_source/diff.rs`
- `tui/src/core/script/env_source/filter.rs`
- `tui/src/core/script/env_source/parser.rs`
- `tui/src/core/script/env_source/run_shell.rs`
- `tui/src/core/script/env_source/conformance_tests/test_fixtures.rs`
- `tui/src/core/script/package_manager.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`

#### Exact Public Types & Signatures

**1. `EnvVarTable` (`tui/src/core/common/type_aliases.rs` & `os_string_ext.rs`):**

```rust
pub type EnvVarTable = HashMap<String, String>;

pub trait VarsOsExt {
    fn into_env_var_table(self) -> EnvVarTable;
}
```

And in `tui/src/core/script/env_source/filter.rs`:

```rust
pub fn filter_env_var_table(env_vars: &mut EnvVarTable, format: OutputFormat);
```

**2. `config.rs` (`tui/src/core/script/hermetic_exec_context/config.rs`):**

Renames `EnvState` to `ExecEnv` (retaining `set`, `apply_to_std_command`,
`apply_to_tokio_command`, and renaming `to_env_map` -> `to_env_var_table`) alongside
`HermeticExecContextError`, and adds `HermeticExecContextConfig` +
`mod impl_elegant_constructor_dsl_pattern` (no `Default` / `#[default]` derives;
fail-closed defaults live solely in `From<()>`):

```rust
#[derive(Debug)]
pub enum ExecEnv {
    Hermetic { home_dir: PathBuf, env_vars: EnvVarTable },
    Inherit { env_vars_overrides: EnvVarTable },
}

impl ExecEnv {
    pub fn set(&mut self, key: impl Into<String>, val: impl Into<String>);
    pub fn apply_to_std_command(&self, cmd: &mut std::process::Command);
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand);
    #[must_use]
    pub fn to_env_var_table(&self) -> EnvVarTable;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvPolicy {
    /// Clears inherited env and seeds a quarantined OS baseline.
    Hermetic,

    /// Keeps inherited env and applies only `PATH` + [`ExecEnv::set`] overrides.
    Inherit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathPolicy {
    /// `bin_dir` + minimal OS system dirs (`/usr/bin:/bin` or `System32;SystemRoot`).
    BinDirAndSystem,

    /// `bin_dir` only on Unix, or `bin_dir;System32` on Windows.
    BinDirOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HermeticExecContextConfig {
    /// Whether child processes clear or inherit the parent environment.
    pub env_policy: EnvPolicy,
    /// How `PATH` is constructed from [`HermeticExecContext::bin_dir`].
    pub path_policy: PathPolicy,
}
```

**3. `+`-Only Elegant Constructor DSL (`mod impl_elegant_constructor_dsl_pattern` in
`config.rs`):**

```rust
impl From<()> for HermeticExecContextConfig {
    fn from((): ()) -> Self {
        Self {
            env_policy: EnvPolicy::Hermetic,
            path_policy: PathPolicy::BinDirOnly,
        }
    }
}
impl From<EnvPolicy> for HermeticExecContextConfig {
    fn from(env_policy: EnvPolicy) -> Self {
        Self { env_policy, ..Self::from(()) }
    }
}
impl From<PathPolicy> for HermeticExecContextConfig {
    fn from(path_policy: PathPolicy) -> Self {
        Self { path_policy, ..Self::from(()) }
    }
}

impl Add<PathPolicy> for EnvPolicy { type Output = HermeticExecContextConfig; ... }
impl Add<EnvPolicy> for PathPolicy { type Output = HermeticExecContextConfig; ... }

impl Add<EnvPolicy> for HermeticExecContextConfig { type Output = Self; ... }
impl Add<PathPolicy> for HermeticExecContextConfig { type Output = Self; ... }
impl AddAssign<EnvPolicy> for HermeticExecContextConfig { ... }
impl AddAssign<PathPolicy> for HermeticExecContextConfig { ... }
```

**4. Field & Constructor Signature (`tui/src/core/script/hermetic_exec_context/context.rs`):**

```rust
#[derive(Debug)]
pub struct HermeticExecContext {
    pub temp_dir: TempDir,
    pub current_working_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub env: ExecEnv,
    _witness: Witness,
}

/// # Construction
impl HermeticExecContext {
    pub fn try_new(
        config: impl Into<HermeticExecContextConfig>,
    ) -> Result<Self, HermeticExecContextError>;
}
```

**5. Call-Site Examples:**

- `HermeticExecContext::try_new(())?` -> `EnvPolicy::Hermetic` + `PathPolicy::BinDirOnly`
- `HermeticExecContext::try_new(EnvPolicy::Inherit)?` -> `EnvPolicy::Inherit` +
  `PathPolicy::BinDirOnly`
- `HermeticExecContext::try_new(PathPolicy::BinDirAndSystem)?` -> `EnvPolicy::Hermetic` +
  `PathPolicy::BinDirAndSystem`
- `HermeticExecContext::try_new(EnvPolicy::Inherit + PathPolicy::BinDirAndSystem)?` ->
  both axes explicitly relaxed
- `ctx.env.set("TARGET", "world");` / `ctx.env.apply_to_std_command(cmd);` /
  `ctx.env.to_env_var_table()`

#### Steps

- [ ] Delete unused legacy `tui/src/core/script/environment.rs`, detach `mod environment;`
      and `pub use environment::*;` from `tui/src/core/script/mod.rs`, and update the
      `envs => ...` doctest in `tui/src/core/script/command_impl/command_run.rs` to use
      `[("PATH", "/usr/bin")]`.
- [ ] Rename `EnvMap` -> `EnvVarTable` across `tui/src/core/`:
    - `tui/src/core/common/type_aliases.rs`: `pub type EnvVarTable = HashMap<String, String>;`.
    - `tui/src/core/common/os_string_ext.rs`: `VarsOsExt::into_env_var_table`,
      `test_vars_os_into_env_var_table`, local `env_vars`.
    - `tui/src/core/script/env_source/{args,core,diff,filter,parser,run_shell}.rs` and
      `conformance_tests/test_fixtures.rs`: `EnvVarTable`, `filter_env_var_table`,
      `test_filter_env_var_table`, `BaseEnv::Hermetic(EnvVarTable)`, and local `env_vars`
      bindings.
- [ ] Rename `tui/src/core/script/hermetic_exec_context/types.rs` to
      `tui/src/core/script/hermetic_exec_context/config.rs` and update
      `tui/src/core/script/hermetic_exec_context/mod.rs`
      (`mod config; pub use config::*;`).
- [ ] In `config.rs`:
    - Rename `EnvState` -> `ExecEnv` with `Hermetic { home_dir, env_vars: EnvVarTable }`,
      `Inherit { env_vars_overrides: EnvVarTable }`, and `to_env_var_table() -> EnvVarTable`
      (updating rustdocs and intra-doc links).
    - Add `pub struct HermeticExecContextConfig`
      (`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`, no `Default` / `#[default]` derives
      on `EnvPolicy`, `PathPolicy`, or `HermeticExecContextConfig`).
    - Implement `mod impl_elegant_constructor_dsl_pattern` (`From<()>` as the single
      definition of fail-closed `Hermetic + BinDirOnly`, `From<EnvPolicy>`,
      `From<PathPolicy>`, commutative `Add` between `EnvPolicy` and `PathPolicy`, and
      `Add` / `AddAssign` on `HermeticExecContextConfig`; no tuple `From` impls).
    - Add branch-targeted unit tests covering all custom `From`, `Add`, and `AddAssign`
      impls (zero derive test bloat).
- [ ] Update `tui/src/core/script/hermetic_exec_context/context.rs`:
    - Rename field `pub env_state: EnvState` to `pub env: ExecEnv` and align locals
      (`env_vars`, `env_vars_overrides`).
    - Change `HermeticExecContext::try_new` to take
      `config: impl Into<HermeticExecContextConfig>`.
    - Update struct/method rustdocs, both `no_run` `# Examples` doctests, and unit tests
      to use `ctx.env`, `ExecEnv`, `EnvVarTable`, the `+` DSL, and fail-closed defaults.
- [ ] Migrate callers in `tui/src/core/script/env_source/args.rs`,
      `tui/src/core/script/package_manager.rs`, and
      `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
      to use `ctx.env` / `ExecEnv` / `to_env_var_table()` and pass
      `PathPolicy::BinDirAndSystem`, `EnvPolicy::Inherit`, or
      `EnvPolicy::Inherit + PathPolicy::BinDirAndSystem` to
      `HermeticExecContext::try_new`.
- [ ] Run `./check.fish --fmt`, `./check.fish --quick`,
      `cargo check -q --message-format=short --tests -p r3bl_tui -p r3bl-cmdr`, targeted
      unit/doctests, `cargo doc --no-deps -q -p r3bl_tui -p r3bl-cmdr`, and audit
      `git diff`.
- [ ] **Mandatory manual review (Phase 10):**
    - [ ] `tui/src/core/common/type_aliases.rs`
    - [ ] `tui/src/core/common/os_string_ext.rs`
    - [ ] `tui/src/core/script/environment.rs` _(deleted)_
    - [ ] `tui/src/core/script/mod.rs`
    - [ ] `tui/src/core/script/command_impl/command_run.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/config.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/mod.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/context.rs`
    - [ ] `tui/src/core/script/env_source/args.rs`
    - [ ] `tui/src/core/script/env_source/core.rs`
    - [ ] `tui/src/core/script/env_source/diff.rs`
    - [ ] `tui/src/core/script/env_source/filter.rs`
    - [ ] `tui/src/core/script/env_source/parser.rs`
    - [ ] `tui/src/core/script/env_source/run_shell.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/test_fixtures.rs`
    - [ ] `tui/src/core/script/package_manager.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`

---

### Mandatory Manual Review

Verify every file modified across Phases 1 through 10 before moving this task file to
`task/done/`:

- [ ] **Production code (`tui/`):**
    - [ ] `tui/src/core/common/type_aliases.rs`
    - [ ] `tui/src/core/common/os_string_ext.rs`
    - [ ] `tui/src/core/pty/pty_session/builder.rs`
    - [ ] `tui/src/core/terminal_io/capabilities/capabilities_impl.rs`
- [ ] **Script execution environment (`tui/` & `cmdr/`):**
    - [ ] `tui/src/core/script/mod.rs`
    - [ ] `tui/src/core/script/environment.rs` _(deleted)_
    - [ ] `tui/src/core/script/temp_dir.rs`
    - [ ] `tui/src/core/script/command_impl/command_run.rs`
    - [ ] `tui/src/core/script/command_impl/command_run_report.rs`
    - [ ] `tui/src/core/script/command_impl/process_execution_outcome.rs`
    - [ ] `tui/src/core/script/env_source/args.rs`
    - [ ] `tui/src/core/script/env_source/core.rs`
    - [ ] `tui/src/core/script/env_source/diff.rs`
    - [ ] `tui/src/core/script/env_source/filter.rs`
    - [ ] `tui/src/core/script/env_source/parser.rs`
    - [ ] `tui/src/core/script/env_source/run_shell.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/mod.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/test_fixtures.rs`
    - [ ] `tui/src/core/script/git/status_ops.rs`
    - [ ] `cmdr/src/giti/branch/branch_checkout_command.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/mod.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/constants.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/config.rs` _(renamed from
          `types.rs`)_
    - [ ] `tui/src/core/script/hermetic_exec_context/context.rs`
- [ ] **Shared test fixtures (`tui/` & `cmdr/`):**
    - [ ] `tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mod.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
- [ ] **Integration & unit tests (`tui/` & `cmdr/`):**
    - [ ] `tui/src/core/script/package_manager.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`
- [ ] **Skills & task docs:**
    - [ ] `.agents/skills/check-code-quality/SKILL.md`
    - [ ] `.agents/skills/design-cli-args/SKILL.md`
    - [ ] `.agents/skills/remove-crate-prefix/SKILL.md`
    - [ ] `.agents/skills/test-cross-platform/SKILL.md`
    - [ ] `.agents/skills/write-documentation/SKILL.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
    - [ ] `task/task_fix_cross_platform_windows_tests.md`
