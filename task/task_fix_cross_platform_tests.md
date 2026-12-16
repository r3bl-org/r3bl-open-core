Task: Fix Cross-Platform Test Failures & Harden Subprocess Isolation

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

**4. Field & Constructor Signature
(`tui/src/core/script/hermetic_exec_context/context.rs`):**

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

- [x] Delete unused legacy `tui/src/core/script/environment.rs`, detach `mod environment;`
      and `pub use environment::*;` from `tui/src/core/script/mod.rs`, and update the
      `envs => ...` doctest in `tui/src/core/script/command_impl/command_run.rs` to use
      `[("PATH", "/usr/bin")]`.
- [x] Rename `EnvMap` -> `EnvVarTable` across `tui/src/core/`:
    - `tui/src/core/common/type_aliases.rs`:
      `pub type EnvVarTable = HashMap<String, String>;`.
    - `tui/src/core/common/os_string_ext.rs`: `VarsOsExt::into_env_var_table`,
      `test_vars_os_into_env_var_table`, local `env_vars`.
    - `tui/src/core/script/env_source/{args,core,diff,filter,parser,run_shell}.rs` and
      `conformance_tests/test_fixtures.rs`: `EnvVarTable`, `filter_env_var_table`,
      `test_filter_env_var_table`, `BaseEnv::Hermetic(EnvVarTable)`, and local `env_vars`
      bindings.
- [x] Rename `tui/src/core/script/hermetic_exec_context/types.rs` to
      `tui/src/core/script/hermetic_exec_context/config.rs` and update
      `tui/src/core/script/hermetic_exec_context/mod.rs`
      (`mod config; pub use config::*;`).
- [x] In `config.rs`:
    - Rename `EnvState` -> `ExecEnv` with `Hermetic { home_dir, env_vars: EnvVarTable }`,
      `Inherit { env_vars_overrides: EnvVarTable }`, and
      `to_env_var_table() -> EnvVarTable` (updating rustdocs and intra-doc links).
    - Add `pub struct HermeticExecContextConfig`
      (`#[derive(Debug, Clone, Copy, PartialEq, Eq)]`, no `Default` / `#[default]` derives
      on `EnvPolicy`, `PathPolicy`, or `HermeticExecContextConfig`).
    - Implement `mod impl_elegant_constructor_dsl_pattern` (`From<()>` as the single
      definition of fail-closed `Hermetic + BinDirOnly`, `From<EnvPolicy>`,
      `From<PathPolicy>`, commutative `Add` between `EnvPolicy` and `PathPolicy`, and
      `Add` / `AddAssign` on `HermeticExecContextConfig`; no tuple `From` impls).
    - Add branch-targeted unit tests covering all custom `From`, `Add`, and `AddAssign`
      impls (zero derive test bloat).
- [x] Update `tui/src/core/script/hermetic_exec_context/context.rs`:
    - Rename field `pub env_state: EnvState` to `pub env: ExecEnv` and align locals
      (`env_vars`, `env_vars_overrides`).
    - Change `HermeticExecContext::try_new` to take
      `config: impl Into<HermeticExecContextConfig>`.
    - Update struct/method rustdocs, both `no_run` `# Examples` doctests, and unit tests
      to use `ctx.env`, `ExecEnv`, `EnvVarTable`, the `+` DSL, and fail-closed defaults.
- [x] Migrate callers in `tui/src/core/script/env_source/args.rs`,
      `tui/src/core/script/package_manager.rs`, and
      `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
      to use `ctx.env` / `ExecEnv` / `to_env_var_table()` and pass
      `PathPolicy::BinDirAndSystem`, `EnvPolicy::Inherit`, or
      `EnvPolicy::Inherit + PathPolicy::BinDirAndSystem` to
      `HermeticExecContext::try_new`.
- [x] Run `./check.fish --fmt`, `./check.fish --quick`,
      `cargo check -q --message-format=short --tests -p r3bl_tui -p r3bl-cmdr`, targeted
      unit/doctests, `cargo doc --no-deps -q -p r3bl_tui -p r3bl-cmdr`, and audit
      `git diff`.

---

### Phase 11: Workspace-Wide Zero-Sized Witness & Field Encapsulation Hardening

Extend the zero-sized witness constructor-sealing pattern introduced in
`HermeticExecContext` (`context.rs`) and `ExecEnv` (`config.rs`) across all 14 unsealed
RAII guards, split-borrowed session/context handles, engine/buffer structs with prose _"do
not construct directly"_ comments, enum gates, typestate payloads, and destructive `Drop`
wrappers identified across `r3bl_tui`, `r3bl-cmdr`, and `r3bl-rust-analyzer-mcp-server`.

**Target files:**

- `tui/src/core/ansi/terminal_raw_mode/raw_mode_core.rs`
- `tui/src/core/log/rolling_file_appender_impl.rs`
- `tui/src/core/log/tracing_config.rs`
- `tui/src/core/log/log_public_api.rs`
- `tui/src/core/log/tracing_init.rs`
- `tui/src/tui/terminal_lib_backends/direct_to_ansi/input/input_device_public_api.rs`
- `tui/src/core/pty/pty_session/session.rs`
- `tui/src/core/pty/pty_session/builder.rs`
- `tui/src/readline_async/readline_async_api.rs`
- `tui/src/core/test_fixtures/pty_test_fixtures/pty_test_watchdog.rs`
- `tui/src/core/resilient_reactor_thread/rrt_subscriber_guard.rs`
- `tui/src/core/resilient_reactor_thread/rrt_termination_guard.rs`
- `tui/src/core/resilient_reactor_thread/rrt_engine.rs`
- `tui/src/core/resilient_reactor_thread/rrt.rs`
- `tui/src/core/resilient_reactor_thread/unit_tests/group_b_state_machine.rs`
- `tui/src/tui/editor/editor_engine/engine_struct.rs`
- `tui/src/tui/editor/test_fixtures_editor.rs`
- `tui/src/tui/editor/editor_engine/validate_scroll_on_resize.rs`
- `tui/src/tui/editor/editor_component/editor_event.rs`
- `tui/src/tui/dialog/dialog_engine/dialog_engine_struct.rs`
- `tui/src/tui/dialog/test_dialog.rs`
- `tui/src/tui/dialog/dialog_buffer/dialog_buffer_struct.rs`
- `cmdr/src/self_upgrade/check/remote_version_check_gate.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/mod.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/not_started.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/disabled.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/skipped.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/checking.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/up_to_date.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/upgrade_available.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/check_failed.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/upgrading.rs`
- `cmdr/src/self_upgrade/upgrade_journey/typestates/completed.rs`
- `cmdr/src/self_upgrade/upgrade_journey/upgrade_journey_macro.rs`
- `rust-analyzer-mcp-server/src/mcp/server.rs`
- `rust-analyzer-mcp-server/src/lsp/client.rs`
- `tui/src/core/script/temp_dir.rs`

#### Exact Witness & Encapsulation Signatures

```rust
// 1. Same-file struct witness (`RawModeGuard`, `DirectToAnsiInputDevice`,
//    `ReadlineAsyncContext`, `PtyTestWatchdog`, `EditorEngine`, `DialogEngine`,
//    `DialogBuffer`, `RustAnalyzerMCPServer`, `RustAnalyzerClient`, `RRT<W>`):
#[derive(Debug)] // (+ Clone, Copy, PartialEq, Eq where outer struct derives them)
struct Witness;

// 2. Sibling-submodule struct witness (`PtySession` / `AsyncPtySession` in `pty_session/`,
//    `GlobalLogFileGuard` in `core::log/`, and typestate payloads in `typestates/`):
#[derive(Debug)]
pub(super) struct Witness; // (`pub(in crate::core::log)` for `GlobalLogFileGuard`)

// 3. `pub enum` variant witness (`RemoteVersionCheckGate::Enabled`, matching `ExecEnvWitness`):
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateWitness {
    _private_inner: (),
}
impl GateWitness {
    const fn new() -> Self { Self { _private_inner: () } }
}

// 4. Ongoing-mutation invariant (`TempDir` — private field + existing `Deref` / `AsRef<Path>`):
#[derive(Debug)]
pub struct TempDir {
    inner: std::path::PathBuf,
}
```

#### Steps

- [x] **1. Seal `RawModeGuard` (`tui/src/core/ansi/terminal_raw_mode/raw_mode_core.rs`):**
      Replace bare unit struct `pub struct RawModeGuard;` with
      `pub struct RawModeGuard { _witness: Witness }` + private
      `#[derive(Debug)] struct Witness;` so `drop(RawModeGuard)` cannot trigger
      `try_disable_raw_mode()` without calling `RawModeGuard::try_new()`.
- [x] **2. Seal `GlobalLogFileGuard` (`tui/src/core/log/`):** Replace bare unit struct
      `pub struct GlobalLogFileGuard;` in `rolling_file_appender_impl.rs` with
      `pub struct GlobalLogFileGuard { _witness: Witness }` + private
      `#[derive(Debug)] struct Witness;` and a
      `pub(in crate::core::log) const fn new() -> Self` constructor, updating internal
      minting/test sites in `rolling_file_appender_impl.rs`, `tracing_config.rs`,
      `log_public_api.rs`, and `tracing_init.rs`.
- [x] **3. Seal `DirectToAnsiInputDevice`
      (`tui/src/tui/terminal_lib_backends/direct_to_ansi/input/input_device_public_api.rs`):**
      Add `_witness: Witness` + private `struct Witness;` (keep manual `Debug` unchanged)
      so callers holding an `InputSubscriberGuard` cannot construct a second device
      literal that bypasses `at_most_one_instance_assert::claim_and_assert()` and releases
      the singleton gate early on `Drop`.
- [x] **4. Seal `PtySession` & `AsyncPtySession` (`tui/src/core/pty/pty_session/`):** Add
      `pub(super) _witness: Witness` + `#[derive(Debug)] pub(super) struct Witness;` in
      `session.rs` and populate `_witness: Witness` inside
      `PtySessionBuilder::try_start()` and `try_start_async()` in `builder.rs`, keeping
      all 4 data fields `pub` for `tokio::select!` split-borrowing.
- [x] **5. Seal `ReadlineAsyncContext` (`tui/src/readline_async/readline_async_api.rs`):**
      Add `_witness: Witness` + private `struct Witness;` initialized in
      `ReadlineAsyncContext::try_new()`, preserving `pub` field access for `rla_println!`
      / `rla_print!` / `rla_println_prefixed!` macros and split-borrowing while preventing
      mismatched `(readline, shared_writer, shutdown_complete_sender)` triplets.
- [x] **6. Seal `PtyTestWatchdog`
      (`tui/src/core/test_fixtures/pty_test_fixtures/pty_test_watchdog.rs`):** Add
      `_witness: Witness` + private `struct Witness;` initialized in
      `PtyTestWatchdog::new(termination_handle)` so callers cannot construct an inert
      watchdog without spawning the 30s timeout killer thread.
- [x] **7. Seal RRT Guards & Singleton (`tui/src/core/resilient_reactor_thread/`):**
    - `rrt_subscriber_guard.rs`: Add trailing `_witness: Witness` + private
      `struct Witness;` on `SubscriberGuard<W>` (after `sender`, preserving [RFC 1857]
      `receiver` -> `interrupt_on_drop` -> `sender` drop order) and on
      `InterruptOnDrop<W>`; narrow `SubscriberGuard::new` to `pub(super) fn new(...)`.
    - `rrt_termination_guard.rs`, `rrt_engine.rs`, &
      `unit_tests/group_b_state_machine.rs`: Add `_witness: Witness` + private
      `struct Witness;` to `TerminationGuard<W>`, replace the public
      `impl From<Arc<ThreadLifecycleMonitor<W>>>` with
      `pub(super) fn new(shared_state: Arc<ThreadLifecycleMonitor<W>>) -> Self`, and
      update the call sites in `rrt_engine.rs` and `group_b_state_machine.rs`.
    - `rrt.rs`: Add `_witness: Witness` + private `struct Witness;` to `RRT<W>`,
      initialized inside `pub const fn new() -> Self`.
- [x] **8. Seal `EditorEngine` (`tui/src/tui/editor/`):** Add `_witness: Witness` +
      `#[derive(Debug)] struct Witness;` to `EditorEngine` in
      `editor_engine/engine_struct.rs` (turning the prose _"Do not create this struct
      directly"_ warning into a compile-time seal), and migrate test struct literals in
      `test_fixtures_editor.rs`, `editor_engine/validate_scroll_on_resize.rs`, and
      `editor_component/editor_event.rs` to construct via `EditorEngine::default()` /
      `EditorEngine::new(...)` and assign `engine.current_box`.
- [x] **9. Seal `DialogEngine` & Fix `Default` (`tui/src/tui/dialog/`):** In
      `dialog_engine/dialog_engine_struct.rs`, replace `#[derive(Default)]` with a manual
      `impl Default for DialogEngine` delegating to
      `Self::new(DialogEngineConfig::default(), EditorEngineConfig::default())` (fixing
      the uninitialized `ColorWheel` bypass), add `_witness: Witness` +
      `#[derive(Debug)] struct Witness;`, and update `test_dialog.rs` to construct via
      `DialogEngine::default()` and assign `engine.editor_engine`.
- [x] **10. Seal `DialogBuffer`
      (`tui/src/tui/dialog/dialog_buffer/dialog_buffer_struct.rs`):** Add
      `_witness: Witness` + `#[derive(Clone, PartialEq)] struct Witness;` initialized in
      `DialogBuffer::new_empty()`, enforcing the existing prose _"Please do not construct
      this struct directly"_ rule at compile time.
- [x] **11. Seal `RemoteVersionCheckGate::Enabled`
      (`cmdr/src/self_upgrade/check/remote_version_check_gate.rs`):** Add
      `_witness: GateWitness` to `RemoteVersionCheckGate::Enabled` backed by
      `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct GateWitness { _private_inner: () }`
      with private `GateWitness::new()` so `Enabled` can only be constructed via
      `RemoteVersionCheckGate::try_new` (prod) or `RemoteVersionCheckGate::new_temp_dir`
      (hermetic `TempDirChildPath` tests), preserving exhaustive `match`.
- [x] **12. Seal Standalone `UpgradeJourney` Typestate Payloads
      (`cmdr/src/self_upgrade/upgrade_journey/typestates/`):** Define
      `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub(in crate::self_upgrade::upgrade_journey::typestates) struct Witness;`
      in `typestates/state_machine.rs` (keeping `typestates/mod.rs` a pure coordinator)
      and add `pub(in crate::self_upgrade::upgrade_journey::typestates) _witness: Witness`
      to all 9 typestate structs (`NotStarted`, `Disabled`, `Skipped`, `Checking`,
      `UpToDate`, `UpgradeAvailable`, `CheckFailed`, `Upgrading`, `Completed`) so
      standalone typestate values cannot be forged outside `typestates/` while
      `journey.get_state()` fields stay `pub`, and update the `NotStarted` pattern check
      in `upgrade_journey/upgrade_journey_macro.rs`.
- [x] **13. Encapsulate `RustAnalyzerMCPServer` & `RustAnalyzerClient`
      (`rust-analyzer-mcp-server/src/`):** Privatize `client` & `workspace_root` on
      `RustAnalyzerMCPServer` in `mcp/server.rs`, and in `lsp/client.rs` remove
      `#[derive(Default)]` on `RustAnalyzerClient`, initialize all fields directly inside
      `RustAnalyzerClient::new(workspace_root)` after
      `resolve_to_canonical_path(&workspace_root)`, scope fields to private /
      `pub(in crate::lsp)` (Tier 3 encapsulation, preventing both struct-literal
      construction and post-construction mutation), and remove redundant
      `test_handshake_status_default` bloat (remembering
      `cargo install --path rust-analyzer-mcp-server --force` after modifying this crate).
- [x] **14. Privatize `TempDir::inner` (`tui/src/core/script/temp_dir.rs`):** Change
      `pub inner: std::path::PathBuf` on `TempDir` to private `inner: std::path::PathBuf`
      (matching `TempDirChildPath`), preventing both struct-literal forgery and
      post-construction `temp_dir.inner = ...` mutation before `Drop` runs
      `std::fs::remove_dir_all(&self.inner)` while retaining `Deref<Target = PathBuf>`,
      `AsRef<Path>`, and `Display`.
- [x] Run `./check.fish --fmt`, `./check.fish --quick`, targeted tests across `r3bl_tui`,
      `r3bl-cmdr`, and `r3bl-rust-analyzer-mcp-server`, `./check.fish --quick-doc`,
      `cargo install --path rust-analyzer-mcp-server --force`, and audit `git diff` across
      all modified files.

---

### Phase 12: Eliminate Unused & Wasteful `Default` Implementations Workspace-Wide (Plus Seal `Lolcat`)

Full-workspace audit of `Default` derives and manual `impl Default` blocks across `tui/`,
`cmdr/`, `build-infra/`, and `rust-analyzer-mcp-server/` uncovered 10 unused or actively
wasteful `Default` implementations (including hidden throwaway `DialogEngine` and
`EditorEngine` allocations inside `..Default::default()` struct literals used solely to
populate `PhantomData`, a panicking `Default` on a fallible singleton, a redundant
`test_default_implementation` test, and `Lolcat` carrying an unsealed _"Please do not use
this struct directly"_ prose warning).

**Target files:**

- `tui/src/tui/dialog/dialog_component/dialog_component_struct.rs`
- `tui/src/tui/editor/editor_component/editor_component_struct.rs`
- `tui/src/tui/dialog/dialog_engine/dialog_engine_struct.rs`
- `tui/src/tui/dialog/test_dialog.rs`
- `tui/src/tui/terminal_lib_backends/direct_to_ansi/input/input_device_public_api.rs`
- `tui/src/core/resilient_reactor_thread/rrt.rs`
- `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/pixel_char_renderer.rs`
- `tui/src/core/ansi/osc/pty_osc_progress_scanner.rs`
- `tui/src/core/color_wheel/lolcat.rs`
- `tui/src/readline_async/readline_async_impl/line_state/prompt.rs`
- `tui/src/readline_async/readline_async_impl/history.rs`
- `.agents/skills/design-philosophy/patterns.md`

#### Audit Assessment

- **Remove (unused or wasteful `Default` impls):**
    - **`DialogComponent` & `DialogComponentData`** (`dialog_component_struct.rs`) — _0
      prod callers, 0 test callers_: `DialogComponent::new()` uses `..Default::default()`
      solely to fill `_phantom: PhantomData`, allocating and immediately dropping a
      throwaway `DialogEngine` (`ColorWheel` + `EditorEngine`) on every call
      (`Component<S, AS>` only requires `S: Default` and `AS: Default`, not
      `Self: Default`).
    - **`EditorComponentData`** (`editor_component_struct.rs`) — _0 prod callers, 0 test
      callers_: `EditorComponent::new()` uses `..Default::default()` solely to fill
      `_phantom: PhantomData`, constructing and immediately dropping a throwaway
      `EditorEngine` on every call.
    - **`DialogEngine`** (`dialog_engine_struct.rs`) — _0 prod callers, 1 test caller
      (`test_dialog.rs`)_: Only existed for `DialogComponentData`'s `#[derive(Default)]`
      and one test fixture; `DialogEngine::new(dialog_options, editor_options)` becomes
      the single unambiguous constructor.
    - **`DirectToAnsiInputDevice`** (`input_device_public_api.rs`) — _0 prod callers, 0
      test callers_: Panicking `Default` (`Self::try_new().expect(...)`) on a fallible
      singleton contradicts `try_new()`'s "total honesty" API
      (`InputDevice::new_direct_to_ansi()` calls `try_new()` directly).
    - **`RRT<W>`** (`rrt.rs`) — _0 prod callers, 0 test callers_: Unused wrapper around
      `pub const fn RRT::new()` (`Default::default()` is non-`const` and unusable in
      `static SINGLETON` declarations).
    - **`PixelCharRenderer`** (`pixel_char_renderer.rs`) — _0 prod callers, 0 real test
      callers_: All 4 production call sites and 12 unit tests use
      `PixelCharRenderer::new()`; its sole caller is `test_default_implementation()`,
      which is pure test bloat asserting `default() == new()`.
    - **`PtyOscProgressScanner`** (`pty_osc_progress_scanner.rs`) — _0 prod callers, 0
      test callers_: `pty_session/threads/reader.rs` and all 15 unit tests call
      `PtyOscProgressScanner::new()`.
    - **`Lolcat`** (`lolcat.rs`) — _0 prod callers, 0 test callers_: Every caller uses
      `LolcatBuilder::new()...build()`. Also carries a prose _"Please use the
      `[LolcatBuilder]` to create this struct ... Please do not use this struct directly"_
      warning with `pub` fields and no `_witness`, constructed only in
      `LolcatBuilder::build()`.
    - **`Prompt`** (`prompt.rs`) — _0 prod callers, 0 test callers_: Callers always use
      `Prompt::new(...)` / `From`, and `LineState` does not derive `Default`.
    - **`History`** (`history.rs`) — _0 external callers_: Only `History::new()` calls
      `Self::default()`; moving the struct literal into `History::new()` eliminates the
      unused `Default` impl.
- **Keep / Already Clean:**
    - **`EditorEngine`** (`engine_struct.rs`) — _0 prod callers, 25+ test callers_:
      Delegates cleanly to `EditorEngine::new(EditorEngineConfig::default())` and is
      heavily used across 25+ editor, buffer, and render-cache unit tests.
    - **`EditorBuffer`** (`buffer_struct.rs`) — _App `S: Default` + 15+ test callers_:
      Pure data struct (all fields private) required by `S: Default` component/app state
      bounds.
    - **`DialogEngineConfig` / `EditorEngineConfig` / `RestartPolicy` / `LolcatBuilder` /
      `StyleSheet` / `Header` / `ColorWheel` / `ChunkFramer` / `ChunkAccumulator` /
      `DefaultIoDevices` / `InputDevice` / `OutputDevice` / `HudData` / `HasFocus` /
      `Animator` / `Budget` / `Deadline` / `StdoutMock` / `PTYMuxBuilder` /
      `ServerReadinessMonitor`** — _Actively used in prod, `#[derive(Default)]` parent
      structs, or tests_.
    - **`DialogBuffer`** (`dialog_buffer_struct.rs`): Already clean — has no `Default`
      impl (only `DialogBuffer::new_empty()`).
    - **`ComponentRegistry` & `EventLoopState`** (`component_registry.rs`,
      `main_event_loop.rs`): Already clean — the other two `PhantomData` structs in the
      workspace already omit `#[derive(Default)]`.

#### Target Signatures

```rust
// 1. `dialog_component_struct.rs` — drop `#[derive(Default)]` & initialize `_phantom` directly:
#[derive(Debug)]
pub struct DialogComponent<S, AS>
where
    S: Debug + Default + Clone + Sync + Send,
    AS: Debug + Default + Clone + Sync + Send,
{
    pub data: DialogComponentData<S, AS>,
}

#[derive(Debug)]
pub struct DialogComponentData<S, AS>
where
    S: Debug + Default + Clone + Sync + Send,
    AS: Debug + Default + Clone + Sync + Send,
{
    pub id: FlexBoxId,
    pub dialog_engine: DialogEngine,
    pub on_dialog_press_handler: Option<OnDialogPressFn<S, AS>>,
    pub on_dialog_editor_change_handler: Option<OnDialogEditorChangeFn<S, AS>>,
    _phantom: std::marker::PhantomData<AS>,
}

// Inside `DialogComponent::new`:
Self {
    data: DialogComponentData {
        id,
        dialog_engine,
        on_dialog_press_handler: Some(on_dialog_press_handler),
        on_dialog_editor_change_handler: Some(on_dialog_editor_change_handler),
        _phantom: std::marker::PhantomData,
    },
}

// 2. `editor_component_struct.rs` — drop `#[derive(Default)]` & initialize `_phantom` directly:
#[derive(Debug)]
pub struct EditorComponentData<S, AS>
where
    S: Debug + Default + Clone + Sync + Send,
    AS: Debug + Default + Clone + Sync + Send,
{
    pub editor_engine: EditorEngine,
    pub id: FlexBoxId,
    pub on_editor_buffer_change_handler: Option<OnEditorBufferChangeFn<AS>>,
    _phantom: std::marker::PhantomData<S>,
}

// Inside `EditorComponent::new`:
Self {
    data: EditorComponentData {
        editor_engine: EditorEngine::new(config_options),
        id,
        on_editor_buffer_change_handler: Some(on_buffer_change),
        _phantom: std::marker::PhantomData,
    },
}

// 3. `lolcat.rs` — drop unused `impl Default` and seal construction to `LolcatBuilder::build`:
#[derive(Clone, Copy, PartialEq)]
pub struct Lolcat {
    pub color_wheel_control: ColorWheelControl,
    pub seed_delta: SeedDelta,
    /// Zero-sized witness enforcing construction via [`LolcatBuilder::build`].
    _witness: Witness,
}

#[derive(Clone, Copy, PartialEq)]
struct Witness;
```

#### Steps

- [x] **1. Remove `#[derive(Default)]` on `DialogComponent` & `DialogComponentData`
      (`tui/src/tui/dialog/dialog_component/dialog_component_struct.rs`):** Replace
      `#[derive(Debug, Default)]` with `#[derive(Debug)]` on both structs, and in
      `DialogComponent::new()` replace `..Default::default()` with
      `_phantom: std::marker::PhantomData` to eliminate the throwaway `DialogEngine`
      allocation on every call.
- [x] **2. Remove `#[derive(Default)]` on `EditorComponentData`
      (`tui/src/tui/editor/editor_component/editor_component_struct.rs`):** Replace
      `#[derive(Debug, Default)]` with `#[derive(Debug)]` on `EditorComponentData`, and in
      `EditorComponent::new()` replace `..Default::default()` with
      `_phantom: std::marker::PhantomData` to eliminate the throwaway `EditorEngine`
      allocation on every call.
- [x] **3. Remove unused `impl Default for DialogEngine`
      (`tui/src/tui/dialog/dialog_engine/dialog_engine_struct.rs` &
      `tui/src/tui/dialog/test_dialog.rs`):** Delete `impl Default for DialogEngine` in
      `dialog_engine_struct.rs`, import `DialogEngineConfig` and `EditorEngineConfig` in
      `test_dialog.rs`, and update `make_dialog_engine()` in `test_dialog.rs` to call
      `DialogEngine::new(DialogEngineConfig::default(), EditorEngineConfig::default())`.
- [x] **4. Remove panicking `impl Default for DirectToAnsiInputDevice`
      (`tui/src/tui/terminal_lib_backends/direct_to_ansi/input/input_device_public_api.rs`):**
      Delete the unused `impl Default for DirectToAnsiInputDevice` so callers must go
      through fallible `DirectToAnsiInputDevice::try_new()`.
- [x] **5. Remove unused `impl<W: RRTWorker> Default for RRT<W>`
      (`tui/src/core/resilient_reactor_thread/rrt.rs`):** Delete `impl Default for RRT<W>`
      and annotate `pub const fn RRT::new()` with
      `#[allow(clippy::new_without_default, reason = "...")]` so `RRT::new()` is the
      single constructor.
- [x] **6. Remove unused `impl Default for PixelCharRenderer` & redundant test
      (`tui/src/tui/terminal_lib_backends/direct_to_ansi/output/pixel_char_renderer.rs`):**
      Delete `impl Default for PixelCharRenderer` and `test_default_implementation()`, and
      annotate `PixelCharRenderer::new()` with
      `#[allow(clippy::new_without_default, reason = "...")]`.
- [x] **7. Remove unused `impl Default for PtyOscProgressScanner`
      (`tui/src/core/ansi/osc/pty_osc_progress_scanner.rs`):** Delete
      `impl Default for PtyOscProgressScanner` and annotate `PtyOscProgressScanner::new()`
      with `#[allow(clippy::new_without_default, reason = "...")]` so
      `PtyOscProgressScanner::new()` is the sole constructor.
- [x] **8. Remove unused `impl Default for Lolcat` & seal `Lolcat` with `_witness`
      (`tui/src/core/color_wheel/lolcat.rs`):** Delete `impl Default for Lolcat`, add
      `_witness: Witness` + private `#[derive(Clone, Copy, PartialEq)] struct Witness;` to
      `Lolcat`, and initialize `_witness: Witness` in `LolcatBuilder::build()` to enforce
      its _"Please use `LolcatBuilder` ... do not use this struct directly"_ contract at
      compile time.
- [x] **9. Remove unused `impl Default` on `Prompt` & `History`
      (`tui/src/readline_async/readline_async_impl/line_state/prompt.rs` &
      `tui/src/readline_async/readline_async_impl/history.rs`):** Delete
      `impl Default for Prompt`, and move the struct literal in `History::default()`
      directly into `History::new()` (annotated with
      `#[allow(clippy::new_without_default, reason = "...")]`) while deleting
      `impl Default for History`.
- [x] **10. Update `Default` example in `design-philosophy` skill
      (`.agents/skills/design-philosophy/patterns.md`):** Update the custom `Default`
      delegation example from `DialogEngine` to `EditorEngine`, and note not to implement
      `Default` at all on fallible singletons or types with zero `Default` callers (nor
      use `..Default::default()` solely to fill `PhantomData`).
- [x] **11. Verification:** Run `./check.fish --quick`, `cargo check --all-targets`,
      `cargo fmt --all -- --check`, targeted `r3bl_tui` tests (87 passed), and audit
      `git diff` across all modified files.

---

### Phase 13: Harden `TempDir` & `TempDirChildPath` Against Path Leaks

Remove unvalidated path-joining backdoors from [`TempDir`] and [`TempDirChildPath`] so
callers cannot accidentally escape a disposable temporary directory via
`temp_dir.join("../escape")`, `child.join("../../escape")`, or Windows
rooted/drive-relative paths (`\foo`, `C:foo`).

#### Problem

Even with `TempDir::inner` private and `TempDirChildPath::try_new` hardened by a
`Component` allow-list (`Normal | CurDir`):

1. `TempDir::join(&self, path) -> PathBuf` forwards directly to `self.inner.join(path)`
   with no containment validation.
2. `impl Deref<Target = PathBuf> for TempDir` and
   `impl Deref<Target = PathBuf> for TempDirChildPath` expose `std::path::Path::join`
   directly on both types, allowing unvalidated `temp_dir.join(...)` and
   `child.join("../../escape")` calls.
3. `TempDir::try_create_subdir` returns `PathBuf` rather than `TempDirChildPath`, losing
   the containment type witness once created.
4. `try_create_temp_dir_and_cd!($sub_dir)` uses unvalidated
   `temp_dir_root.join($sub_dir)`.

#### Target Signatures

```rust
// Shared private validator in `tui/src/core/script/temp_dir.rs`:
fn validate_contained_relative_path(
    rel_path: &Path,
) -> Result<(), TempDirChildPathError> {
    let is_contained = rel_path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !is_contained {
        return Err(TempDirChildPathError {
            path: rel_path.to_path_buf(),
        });
    }
    Ok(())
}

// `TempDir` (NO `join`, NO `Deref<Target = PathBuf>`):
impl TempDir {
    pub fn try_join(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<TempDirChildPath, TempDirChildPathError>;

    pub fn try_create_subdir(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<TempDirChildPath, TempDirError>;

    #[must_use]
    pub fn as_path(&self) -> &Path;

    #[must_use]
    pub fn to_path_buf(&self) -> PathBuf;

    #[must_use]
    pub fn exists(&self) -> bool;
}
// Keeps `impl AsRef<Path>`, `impl Display`, `impl Drop`.

// `TempDirChildPath` (NO `Deref<Target = PathBuf>`):
impl TempDirChildPath {
    pub fn try_new(
        parent: &TempDir,
        arg_sub_dir: impl AsRef<Path>,
    ) -> Result<Self, TempDirChildPathError>;

    pub fn try_join(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<Self, TempDirChildPathError>;

    #[must_use]
    pub fn as_path(&self) -> &Path;

    #[must_use]
    pub fn as_path_buf(&self) -> PathBuf;

    #[must_use]
    pub fn into_path_buf(self) -> PathBuf;

    #[must_use]
    pub fn exists(&self) -> bool;

    #[must_use]
    pub fn is_dir(&self) -> bool;
}
// Keeps `impl AsRef<Path>`, adds `impl Display`.
```

#### Steps

- [x] **1. Harden `TempDir` & `TempDirChildPath` (`tui/src/core/script/temp_dir.rs`):**
      Extract `validate_contained_relative_path`, remove `TempDir::join` and
      `impl Deref<Target = PathBuf>` from both `TempDir` and `TempDirChildPath`, add
      `try_join`, explicit read-only helpers (`as_path`, `to_path_buf`, `into_path_buf`,
      `exists`, `is_dir`, `Display`), change `TempDir::try_create_subdir` to return
      `Result<TempDirChildPath, TempDirError>`, route `try_create_temp_dir_and_cd!`
      through `try_create_subdir`, and add unit tests covering `try_join` chaining and
      escape rejection on both types.
- [x] **2. Update `HermeticExecContext` & `ExecEnv`
      (`tui/src/core/script/hermetic_exec_context/{config.rs, context.rs}` &
      `tui/src/core/script/env_source/args.rs`):** Switch
      `HermeticExecContext::{current_working_dir, bin_dir}`,
      `ExecEnv::Hermetic { home_dir }`, and `try_write_exec_file`'s return type to
      `TempDirChildPath`, and update `args.rs` and `context.rs` tests to use
      `.try_join(...)`.
- [x] **3. Update `tui/src/core/script/` test call sites (5 files):** Migrate
      `permissions.rs`, `download.rs`, `fs_path.rs`, `package_manager.rs`, and
      `env_source/run_shell.rs` from `.join(...)` to `.try_join(...)` (and chained
      `TempDirChildPath::try_join`).
- [x] **4. Update remaining `tui/src/core/` test call sites (7 files):** Migrate
      `env_source/conformance_tests/test_fixtures.rs`,
      `env_source/conformance_tests/tests/test_subshell_unix.rs`,
      `env_source/conformance_tests/tests/test_subshell_windows.rs`,
      `log/rolling_file_appender_impl.rs`, `log/tracing_init.rs`,
      `stack_alloc_types/into_existing.rs`, and `storage/kv.rs` to `.try_join(...)`.
- [x] **5. Update `cmdr/src/self_upgrade/` production & fixture call sites (5 files):**
      Migrate `upgrade/perform_upgrade.rs`, `upgrade/download.rs`, `upgrade/swap.rs`,
      `check/remote_version_check_gate.rs`, and
      `upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs` to
      `.try_join(...)` / `.try_create_subdir(...)`.
- [x] **6. Update `cmdr/` integration test call sites (3 files):** Migrate
      `immediate_upgrade_happy_paths.rs`, `self_replace_happy_paths.rs`, and
      `self_replace_unhappy_paths.rs` from `.join(...)` to `.try_join(...)`.
- [x] **7. Verification:** Run `./check.fish --quick`, `cargo check --all-targets`,
      targeted `r3bl_tui` & `r3bl-cmdr` tests, and audit `git diff` across all modified
      files.

---

### Phase 14: Harden Self Re-Exec Test Helpers Against Fork-Bombs

Prevent unbounded recursive self-spawning across every test helper that re-executes
`std::env::current_exe()` (`Controller -> Controlled`).

#### Problem

During Phase 13, flattening `ExecEnv` into a single materialized `EnvVarTable` made
`HermeticExecContext::apply_env_to_std_command` unconditionally call
`Command::env_clear()` even for `env_policy::General::Inherit`. Because
`spawn_isolated_process_with` previously set `ENV_VAR_KEY_ISOLATED_PROCESS="1"` **before**
invoking `configure_cmd(&mut cmd)`, calling `exec_ctx.apply_env_to_std_command(cmd)`
inside `configure_cmd` silently wiped the sentinel — causing `r3bl-cmdr` and
`package_manager` tests to fork-bomb (~46,000 processes on `nazmul-desktop`).

#### Workspace-Wide Self Re-Exec Audit (5 Sites)

1. **`spawn_isolated_process_with`**
   (`tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`)
   — **Fixed**
    - Previously stamped sentinel before `configure_cmd` and lacked an entry recursion
      failsafe.
2. **`self_replace` integration tests**
   (`cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_{happy,unhappy}_paths.rs`)
   — **Fixed** (was high blast radius)
    - Previously hand-rolled self re-exec (`Command::new(&isolated_exe)`) with no entry
      recursion failsafe in `run_self_replace_*_coordinator`.
    - Now routed through closure-based dispatchers
      (`run_self_replace_{happy,unhappy}_test`) with entry recursion failsafes,
      `suppress_wer_dialogs()`, and nested-spawn regression tests.
3. **`spawn_controlled_in_pty`**
   (`tui/src/core/test_fixtures/pty_test_fixtures/spawn_controlled_in_pty.rs`) — **Fixed**
   (was medium)
    - Previously a public helper with no entry recursion failsafe.
    - Now asserts `std::env::var(env_var).is_err()` before spawning, documents
      `# Fork-Bomb Prevention`, and includes a nested-spawn regression test.
4. **`generate_pty_test!`**
   (`tui/src/core/test_fixtures/pty_test_fixtures/generate_pty_test.rs`) — **Low (safe)**
    - Macro controls both branches and ends the controlled branch with
      `std::process::exit(0)`; no `configure_cmd` closure can call `env_clear()`.
5. **`new_isolated_test_command`**
   (`tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`)
   — **Fixed** (was low)
    - Moved `new_isolated_test_command` (made private) and `suppress_wer_dialogs` (`pub`)
      into `generate_isolated_process_test.rs`, deleted `process_command_helpers.rs`, and
      updated doc links in `session_struct.rs` and `generate_isolated_process_test.rs`.

#### Steps

- [x] **1. Harden `spawn_isolated_process_with` & document `env_clear()` ordering
      (`tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`
      & `tui/src/core/script/hermetic_exec_context/context.rs`):** Add
      `if is_isolated_process() { panic!(...); }` entry failsafe, run `configure_cmd`
      first and stamp all runner invariants (`--test-threads 1 --nocapture`,
      `ENV_VAR_KEY_ISOLATED_PROCESS=1`, `RUST_BACKTRACE=1`, `test_filter`) last, add
      `# Fork-Bomb Prevention` rustdocs, add 2 regression tests
      (`test_spawn_isolated_process_with_survives_env_clear`,
      `test_spawn_isolated_process_with_panics_on_nested_spawn`), and document on
      `HermeticExecContext::apply_env_to_{std,tokio}_command` that `env_clear()` discards
      previously staged env vars.
- [x] **2. Add recursion failsafe to `self_replace` integration tests
      (`cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
      & `self_replace_unhappy_paths.rs`):** Routed both files through closure-based
      dispatchers (`run_self_replace_happy_test` / `run_self_replace_unhappy_test`) so
      missing `return` is structurally impossible, added defense-in-depth entry recursion
      failsafes + `suppress_wer_dialogs()` + `--test-threads 1` in both coordinators, and
      added nested-spawn regression tests.
- [x] **3. Add recursion failsafe to `spawn_controlled_in_pty`
      (`tui/src/core/test_fixtures/pty_test_fixtures/spawn_controlled_in_pty.rs`):** Added
      entry `assert!(std::env::var(env_var).is_err(), ...)` before spawning, added
      `# Fork-Bomb Prevention` / updated `# Panics` rustdocs, and added
      `test_spawn_controlled_in_pty_panics_on_nested_spawn`.
- [x] **4. Privatize `new_isolated_test_command` & fold `process_command_helpers.rs` into
      `generate_isolated_process_test.rs`:** Moved `new_isolated_test_command` (as private
      `fn`) and `suppress_wer_dialogs` (as `pub fn`) into
      `tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`,
      deleted `process_command_helpers.rs`, cleaned up `isolated_process_fixtures/mod.rs`,
      and updated `pub` doc links in `generate_isolated_process_test.rs` and
      `tui/src/core/pty/pty_session/session_struct.rs` to reference
      `spawn_isolated_process_with`.
- [x] **5. Verification:** Run
      `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p r3bl_tui`, targeted `r3bl_tui` &
      `r3bl-cmdr` test suites (bounded via `systemd-run --user --scope -p TasksMax=256` on
      Linux), and audit `git diff`.

---

### Phase 15: Linux `TasksMax` Fork-Bomb Containment in `check.fish`

Add OS-level fork-bomb containment to `check.fish` on Linux by bounding `cargo test` and
doctest runs inside a temporary user systemd cgroup (`TasksMax=1024`), so runaway
self-re-exec tests can never freeze a developer workstation, while gracefully passing
through on macOS and headless/container/sandboxed Linux environments without a user
systemd D-Bus session.

#### Architecture & Exact Design

- **`check_constants.fish`:**
    - Define `set -g CHECK_TEST_TASKS_MAX 1024`.
    - Why `1024` (not `256`): `TasksMax` counts **threads + processes**; full
      `cargo test --all-targets` compiles first (`rustc` + LLVM codegen threads) and then
      runs parallel test/Tokio/PTY threads (~150–400 peak on 24–32 thread workstations),
      whereas a fork-bomb spirals to tens of thousands. `1024` gives ample headroom while
      stopping a fork-bomb instantaneously.
- **`script_lib.fish`:**
    - Add `can_use_systemd_user_scope` (cached probe per process): checks
      `test (uname -s) = "Linux"`, `command -v systemd-run >/dev/null 2>&1`, and
      `systemd-run --user --scope --quiet true >/dev/null 2>&1` so macOS, Docker, CI, and
      sandboxes without a live user D-Bus session fall back transparently with zero
      errors.
    - Extend `ionice_wrapper` to accept an optional leading `--tasks-max <N>` flag. When
      set and `can_use_systemd_user_scope` succeeds, prepend
      `systemd-run --user --scope --quiet -p "TasksMax=$tasks_max" --` **before**
      `taskset` / `nice` / `ionice` / `$argv` (all external binaries;
      `systemd-run --scope` runs foreground in the caller's TTY/process group, preserving
      signals, exit codes, and `taskset`/`nice`/`ionice` priority settings inside the
      cgroup).
- **`check_cargo.fish`:**
    - Update `check_cargo_test` and `check_doctests` to invoke
      `ionice_wrapper --tasks-max $CHECK_TEST_TASKS_MAX timeout --foreground $CHECK_TIMEOUT_SECS cargo test ...`.
    - Document the Linux `TasksMax` cgroup containment in the file's top
      `# Design & Algorithm` comment.
- **`check_cli.fish` (`./check.fish --help`) & `README.md`:**
    - Add a bullet in `check_cli.fish` (`FEATURES:`) documenting Linux `systemd-run`
      `TasksMax=$CHECK_TEST_TASKS_MAX` fork-bomb containment for tests/doctests (with
      automatic macOS / non-systemd fallback).
    - Document the same Linux fork-bomb containment in `README.md` where `check.fish`
      capabilities are described.

#### Steps

- [ ] **1. Add `CHECK_TEST_TASKS_MAX` and Linux `systemd-run` scope support
      (`check_constants.fish`, `script_lib.fish`, `check_cargo.fish`):** Add
      `CHECK_TEST_TASKS_MAX=1024`, add `can_use_systemd_user_scope` and optional
      `--tasks-max <N>` support to `ionice_wrapper`, and wire `check_cargo_test` and
      `check_doctests` to pass `--tasks-max $CHECK_TEST_TASKS_MAX`.
- [ ] **2. Document Linux `TasksMax` containment in CLI help and README (`check_cli.fish`,
      `README.md`):** Update `./check.fish --help` (`FEATURES:` section) and the
      `check.fish` section of `README.md` to explain the Linux
      `systemd-run --user --scope -p TasksMax=1024` fork-bomb containment and automatic
      macOS / non-systemd fallback.
- [ ] **3. Verification:**
    - Run `./check.fish --help` and verify fish syntax
      (`fish -n check.fish check_constants.fish script_lib.fish check_cargo.fish check_cli.fish`).
    - Verify graceful fallback inside sandbox (no D-Bus) and active `TasksMax=1024`
      scoping on Linux with D-Bus (`./check.fish --quick`, bounded test run).
    - Audit `git diff`.

---

### Phase 16: Subprocess-Isolated `ETXTBSY` Hardening for Copying & Writing Executables

Extracted into standalone task plan
[`task_harden_exec_file_etxtbsy.md`](task_harden_exec_file_etxtbsy.md) (paired with
[`content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`](content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md)).

---

### Phase 17: Fix Windows `ConPTY` `WriteLine` Newlines, Silence Non-Linux Warning, & Harden PTY E2E Tests

Cross-platform fleet testing exposed two real cross-platform issues plus a subtle PTY test
false-positive pattern on Windows:

1. **Non-Linux compiler warning (`vt_100_terminal_input_parser/mod.rs`):** On macOS and
   Windows `cargo test`, `pub use chunk_framer::*;` emitted `unused_imports` because the
   sole code consumer (`mio_poll_worker.rs`) is Linux-only while
   `chunk_framer::unit_tests` imports via `super::*`. Silenced with
   `#[allow(unused_imports)]` matching all three sibling `mod.rs` files inside
   `vt_100_terminal_input_parser/`.
2. **Real Windows `ConPTY` bug in `PtyInputEvent::WriteLine` (`writer.rs`):** `WriteLine`
   appended bare `LINE_FEED_BYTE` (`\n`, `0x0A`) on all platforms. In Windows `ConPTY`,
   cooked-mode console programs like `cmd.exe` require carriage return (`\r`, `VK_RETURN`)
   to submit a line; bare `\n` left lines unsubmitted and concatenated subsequent commands
   onto the same line until `PtyInputEvent::Close` wrote `^Z\r\n`.
3. **False-positive & echo bugs in PTY e2e tests (`tui/src/core/pty/e2e_tests/`):**
    - `test_pty_resize` checked `output_str.contains("READY")` (matching PTY Line 1 input
      echo before execution) and `output_str.contains("100") && output_str.contains("50")`
      (falsely matching `ConPTY` `ESC [ ? 1004 h` and row-50 cursor moves even when
      PowerShell never executed).
    - `test_session_with_cat` and `test_async_session_with_cat` checked
      `output_str.contains("hello cat")` (which PTY input echo alone could satisfy) and
      relied on a Windows `findstr.exe "^"` workaround for `cat`.

#### Architecture & Exact Design

- **`tui/src/core/ansi/vt_100_terminal_input_parser/mod.rs`:**
    - Add
      `#[allow(unused_imports)] // Consumed by Linux mio_poller and cross-platform rustdoc links.`
      above `pub use chunk_framer::*;`.
- **`tui/src/core/pty/pty_session/threads/writer.rs` & `events/input.rs`:**
    - Emit `CRLF_BYTES` (`\r\n`) on `#[cfg(target_os = "windows")]` and `LINE_FEED_BYTE`
      (`\n`) on `#[cfg(not(target_os = "windows"))]` in `PtyInputEvent::WriteLine`.
    - Document platform line endings and the PTY input-echo caveat on
      `PtyInputEvent::WriteLine`.
- **`tui/src/core/pty/e2e_tests/cross_platform_commands.rs`:**
    - Remove `cat()` (eliminating the Windows `findstr.exe "^"` workaround).
    - Add centralized arithmetic probe helpers:
        - `ARITHMETIC_PROBE_EXPECTED = "333333"` (`111111 + 222222`, long enough not to
          collide with `ConPTY` VT escapes such as `ESC [ ? 9001 h` / `ESC [ ? 1004 h` or
          OS version banners).
        - `arithmetic_probe_cmd()` (`echo $((111111 + 222222))` on Unix;
          `set /a 111111+222222` on Windows).
        - `arithmetic_probe_bytes()` (with platform line ending, keeping the shell alive).
        - `arithmetic_probe_and_exit_bytes()` (chained with `&& exit\n` / `& exit\r\n` so
          interactive shells exit cleanly and let the orchestrator tear down the writer
          thread).
- **`tui/src/core/pty/e2e_tests/resize_test.rs`:**
    - Add module-level `//!` rustdocs explaining Line 1 (typed input echo) vs. Line 2
      (shell output) and why an arithmetic probe prevents echo false-triggers.
    - Switch readiness probe to `arithmetic_probe_cmd()` / `ARITHMETIC_PROBE_EXPECTED`.
    - Drop premature `PtyInputEvent::Close` (which injected `^Z\r\n` on Windows while
      PowerShell was still starting; `orchestrator.rs` handles teardown automatically).
    - Format Windows PowerShell output as `SIZE=100x50` and assert
      `output_str.contains("SIZE=100x50")`.
- **`tui/src/core/pty/e2e_tests/session_test.rs` & `async_session_test.rs`:**
    - Rename `test_session_with_cat` -> `test_session_with_shell` and
      `test_async_session_with_cat` -> `test_async_session_with_shell`.
    - Switch all three tests (`test_session_with_shell`, `test_async_session_with_shell`,
      `test_async_session_early_channel_drop`) from `cat()` to `sh()` + the shared
      arithmetic probe helpers, assert `status.success()`, and assert
      `ARITHMETIC_PROBE_EXPECTED`.

#### Steps

- [x] **1. Silence non-Linux `unused_imports` warning
      (`tui/src/core/ansi/vt_100_terminal_input_parser/mod.rs`):** Add
      `#[allow(unused_imports)]` above `pub use chunk_framer::*;`.
- [x] **2. Fix Windows `ConPTY` line ending in `PtyInputEvent::WriteLine` & document it
      (`writer.rs`, `events/input.rs`):** Emit `CRLF_BYTES` on Windows, `LINE_FEED_BYTE`
      elsewhere, and document both newline behavior and PTY input echo on
      `PtyInputEvent::WriteLine`.
- [x] **3. Centralize arithmetic probe & remove `cat()` workaround
      (`cross_platform_commands.rs`):** Delete `cat()` and add
      `ARITHMETIC_PROBE_EXPECTED`, `arithmetic_probe_cmd()`, `arithmetic_probe_bytes()`,
      and `arithmetic_probe_and_exit_bytes()`.
- [x] **4. Harden `resize_test.rs`, `session_test.rs`, and `async_session_test.rs`:**
      Adopt the shared arithmetic probe helpers, add module rustdocs on PTY input echo in
      `resize_test.rs`, assert `SIZE=100x50` on Windows, and remove premature
      `PtyInputEvent::Close` calls before shell exit.
- [x] **5. Verification:** - Run `./check.fish --quick`, `rustfmt --edition 2024 --check`,
      and `cargo rustdoc-fmt --check` on all modified files. - Run `/test-cross-platform`
      across Linux (`nazmul-mobile.local`), macOS (`nazmul-mac.local`), and Windows
      (`nazmul-win.local`) and confirm 0 failures and 0 warnings. - Audit `git diff`.

---

### Phase 18: Fix `readline_async` PTY Teardown `EIO` Race, Windows `ConPTY` `ClosePseudoConsole` / `STATUS_CONTROL_C_EXIT`, & macOS `maxfiles` Hardening

Repeated cross-platform stress runs (`10x` Linux, `10x` + CPU-saturated macOS, `10x`
Windows) surfaced four cross-platform PTY test issues plus a host-level file-descriptor
ceiling on `nazmul-mac.local`:

1. **macOS `test_pty_ctrl_d_eof` `EIO` teardown race (`readline_async_pty_test_fixtures.rs`):**
   `readline_async_controlled_loop()` breaks out immediately on `ReadlineEvent::Eof`
   (Ctrl+D on an empty line) and exits (`std::process::exit(0)`), closing the controlled
   PTY side. Meanwhile, `pty_ctrl_d_eof_test.rs` unconditionally called
   `readline_async_controller_exit(context)`, which wrote `CONTROL_C` (`0x03`) with
   `.expect("Failed to send Ctrl+C")`. Under heavy parallel CPU contention on macOS, the
   child occasionally exited first and BSD PTY `write()` returned `EIO` (`errno 5`).
2. **Windows `ConPTY` `STATUS_CONTROL_C_EXIT` (`0xC000_013A`) & `drain_and_wait()`
   `ClosePseudoConsole` teardown race (`readline_async_pty_test_fixtures.rs`,
   `pty_test_child_impl.rs`):**
   - Adding `assert_eq!(exit_code, 0)` after `drain_and_wait()` exposed (during the
     initial 10x Windows stress run) that writing `CONTROL_C` (`0x03`) to a Windows
     `ConPTY` causes `conhost` to deliver `CTRL_C_EVENT` and terminate the controlled
     process with `STATUS_CONTROL_C_EXIT` (`0xC000_013A` = `3221225786`) instead of
     exiting with `0` (all 6 `SendCtrlC` tests failed deterministically `0/10`, while
     `test_pty_ctrl_d_eof` (`AlreadyExiting`) passed `10/10` with exit code `0`).
   - Subsequent 10x Windows testing caught a deeper `ConPTY` bug in
     `PtyTestChild::drain_and_wait()`: `test_double_panic_prevention` (which never sends
     `0x03`) failed `2/10` runs with `0xC000_013A` because Step 1 ran `drop(pty_pair)`
     (`portable-pty` `PsuedoCon::drop` -> Win32 `ClosePseudoConsole()`) **before**
     `self.child.wait()`, killing still-exiting children during `std::process::exit(0)`
     teardown. Empirical re-testing confirmed **both** fixes are required on Windows:
     fixing `drain_and_wait()` eliminated all `test_double_panic_prevention` flakes
     (`10/10 PASS`), while `SendCtrlC` tests still receive `0xC000_013A` from `0x03`
     itself.
3. **Pure in-memory VT100 tests wrapped in unnecessary PTY subprocesses
   (`pty_multiline_output_test.rs`, `pty_shared_writer_no_blank_line_test.rs`):** Under
   10-core CPU saturation on macOS, Run 20 of Part A hit a `1/20` macOS BSD PTY
   close-before-read flake in `test_pty_multiline_output_starts_at_column_1` (child exited
   with code `0` in ~1ms before the controller's first `read()`). Auditing both files
   revealed neither touches real PTY I/O, raw mode, `Readline`, or global state — both
   already render `SharedWriter` -> `LineState::try_print_data_and_flush()` into an
   in-memory buffer fed to `OfsBufVT100`. Worse, `read_until_marker()` strips empty lines,
   silently neutering `pty_shared_writer_no_blank_line_test.rs`'s `current.is_empty()`
   blank-line assertion.
4. **macOS host (`nazmul-mac.local`) `ulimit -n` ceiling & host maintenance cleanup
   (host-only):** During the 10x macOS stress run, Run 6 hit an unrelated `1/10`
   `SpawnCommandFailed(ENOENT)` in `test_pty_spinner_no_color`. Auditing the host
   confirmed all CWD/env-mutating tests are already process-isolated (`TempDir` path
   anchoring is sound), revealed macOS's default soft `ulimit -n` was only `256` on a
   10-core Apple M5 running 35+ PTY tests + `ForkStorm` in one process, and surfaced
   leftover Insync artifacts plus daily/weekly `launchd` update jobs.

#### Architecture & Exact Design

- **`tui/src/readline_async/readline_async_impl/readline_async_integration_tests/readline_async_pty_test_fixtures.rs`:**
    - Add `pub enum ControlledExitMode { SendCtrlC, AlreadyExiting }` to pair explicitly
      with both exit paths of `readline_async_controlled_loop()`, and update
      `readline_async_controlled_loop()` rustdocs to document both `CONTROL_C` and
      `ReadlineEvent::Eof` exit triggers.
    - Update `readline_async_controller_exit(context, exit_mode)`:
        - `ControlledExitMode::AlreadyExiting`: skips `CONTROL_C`, drops `context.writer`,
          calls `drain_and_wait()`, and strictly asserts `exit_code == 0` on all platforms.
        - `ControlledExitMode::SendCtrlC`: sends `CONTROL_C` while tolerating `EIO`
          (`crate::EIO`) / `ErrorKind::BrokenPipe` via `is_pty_closed_error()` so
          `drain_and_wait()` + the exit-code assertion surface real child crashes instead
          of masking them behind write errors.
    - Add `#[cfg(target_os = "windows")] const WINDOWS_STATUS_CONTROL_C_EXIT: u32 = 0xC000_013A;`
      and `is_expected_exit_code(exit_code, exit_mode)` so `SendCtrlC` accepts `0` on Unix
      and `0 || 0xC000_013A` on Windows (still rejecting Rust panics `101` and other crash
      codes), while `AlreadyExiting` strictly requires `0` on all platforms.
- **All 7 PTY test callers in
  `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/`:**
    - `pty_ctrl_d_eof_test.rs` -> `ControlledExitMode::AlreadyExiting`.
    - `pty_ctrl_d_delete_test.rs`, `pty_ctrl_u_test.rs`, `pty_ctrl_w_test.rs`,
      `pty_ctrl_navigation_test.rs`, `pty_alt_navigation_test.rs`, and
      `test_pty_alt_word_deletion.rs` -> `ControlledExitMode::SendCtrlC`.
- **`tui/src/core/test_fixtures/pty_test_fixtures/pty_test_child/pty_test_child_impl.rs`:**
    - Require `R: Read + Send` on `PtyTestChild::drain_and_wait()` and split Windows
      into `#[cfg(target_os = "windows")] fn drain_and_wait_windows()` (leaving the Unix
      implementation unchanged): spawn a `std::thread::scope` drain thread on
      `buf_reader` so a full output pipe cannot block exit flush, call `self.child.wait()`
      **first** to reap the child's real exit code cleanly, and only **then** call
      `drop(pty_pair)` (`ClosePseudoConsole`) so `conhost.exe` closes the output pipe
      write end and the drain thread exits on EOF and joins cleanly.
- **Convert pure in-memory `OfsBufVT100` tests from PTY wrappers to unit tests:**
    - Move `test_multiline_shared_writer_output_starts_at_column_1` and
      `test_shared_writer_no_blank_line_before_prompt` (with shared helper
      `render_shared_writer_lines_to_vt100()`) into
      `tui/src/readline_async/readline_async_impl/line_state/output.rs` (`mod tests`),
      asserting directly on all 24 `OfsBufVT100` rows (restoring the real blank-line
      regression check and column-alignment check with zero PTY overhead).
    - Delete `pty_multiline_output_test.rs` and `pty_shared_writer_no_blank_line_test.rs`
      and remove their module declarations from
      `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/mod.rs`.
- **macOS host (`nazmul-mac.local`, outside git repo):**
    - Raised soft `maxfiles` from `256` to `4096` (hard `unlimited`):
        - OS-wide via `/Library/LaunchDaemons/limit.maxfiles.plist`
          (`launchctl limit maxfiles 4096 unlimited`, `RunAtLoad`, verified active).
        - Shell guard in `~/.config/fish/config.fish` (leaving repo `check_constants.fish`
          untouched).
    - Purged leftover Insync daemon (`/Library/LaunchDaemons/com.insynchq.insync.daemon.plist`)
      and all 8 leftover `~/Library/` Insync caches/preferences/containers.
    - Switched both `launchd` update jobs to monthly schedules (`com.user.updates` 1st at
      02:00, `com.user.softwareupdate` 1st at 03:00), unified `~/mac-upgrade.fish` to
      delegate to `~/.local/share/mac-ops/mac-upgrade.fish`, and created lean
      `~/AGENTS.md` (30 lines) and comprehensive `~/README.md` (123 lines).

#### Steps

- [x] **1. Add `ControlledExitMode` and fix `EIO` teardown race
      (`readline_async_pty_test_fixtures.rs`):** Add `pub enum ControlledExitMode`
      (`SendCtrlC`, `AlreadyExiting`), document both exit paths on
      `readline_async_controlled_loop()`, update
      `readline_async_controller_exit(context, exit_mode)` to skip `CONTROL_C` for
      `AlreadyExiting` and tolerate `EIO` / `ErrorKind::BrokenPipe` via
      `is_pty_closed_error()` for `SendCtrlC`, and assert expected exit status after
      `drain_and_wait()`.
- [x] **2. Update all 7 `readline_async` PTY test callers
      (`tui/src/readline_async/readline_async_impl/readline_async_integration_tests/`):**
      Pass `ControlledExitMode::AlreadyExiting` in `pty_ctrl_d_eof_test.rs` and
      `ControlledExitMode::SendCtrlC` in `pty_ctrl_d_delete_test.rs`, `pty_ctrl_u_test.rs`,
      `pty_ctrl_w_test.rs`, `pty_ctrl_navigation_test.rs`, `pty_alt_navigation_test.rs`,
      and `test_pty_alt_word_deletion.rs`.
- [x] **3. Handle Windows `ConPTY` `STATUS_CONTROL_C_EXIT`
      (`readline_async_pty_test_fixtures.rs`):** Add
      `#[cfg(target_os = "windows")] const WINDOWS_STATUS_CONTROL_C_EXIT: u32 = 0xC000_013A`
      and `is_expected_exit_code(exit_code, exit_mode)` so `SendCtrlC` accepts `0` on
      Unix and `0 || 0xC000_013A` on Windows while `AlreadyExiting` strictly requires `0`
      on all platforms.
- [x] **4. Fix Windows `ConPTY` `ClosePseudoConsole` ordering in
      `PtyTestChild::drain_and_wait()` (`pty_test_child_impl.rs`):** Add
      `#[cfg(target_os = "windows")] drain_and_wait_windows()` using `std::thread::scope`
      to drain `buf_reader` concurrently while waiting for `self.child.wait()` **before**
      `drop(pty_pair)` (`ClosePseudoConsole`), eliminating `0xC000_013A` kill races on
      self-exiting Windows PTY tests (such as `test_double_panic_prevention`).
- [x] **5. Convert pure in-memory VT100 tests to unit tests (`line_state/output.rs`,
      `readline_async_integration_tests/`):** Move both multi-line column-1 and
      no-blank-line tests into `line_state/output.rs` (`mod tests`) with direct
      `OfsBufVT100` row assertions (8/8 unit tests pass in 0.00s), delete
      `pty_multiline_output_test.rs` and `pty_shared_writer_no_blank_line_test.rs`, and
      remove them from `readline_async_integration_tests/mod.rs`.
- [x] **6. Harden & document `nazmul-mac.local` host ops (host-only):** Install
      `/Library/LaunchDaemons/limit.maxfiles.plist` (`4096 unlimited`), add shell guard
      in `~/.config/fish/config.fish`, purge Insync leftovers, switch `com.user.updates`
      and `com.user.softwareupdate` to monthly `launchd` schedules, unify
      `~/mac-upgrade.fish`, and create `~/AGENTS.md` and `~/README.md` on
      `nazmul-mac.local` (leaving repo `check_constants.fish` untouched).
- [x] **7. Cross-platform verification (all 3 fleet machines on final code):**
    - [x] **Linux (`nazmul-mobile.local`):** Initial `10x` `./check.fish --test`
          (**10/10 PASS**) + final `1x` + `3x` back-to-back `./check.fish --test` on
          final code (**14/14 PASS** total, 0 failures, ~20–21s/run).
    - [x] **macOS (`nazmul-mac.local`):** Initial `10x` `./check.fish --test`
          (`test_pty_ctrl_d_eof` 10/10 PASS) + 10-core CPU saturation stress test (20x
          `readline_async_integration_tests` + 5x full `cargo test -p r3bl_tui --lib`,
          peak loadavg `15.26`; `test_pty_ctrl_d_eof` 25/25 PASS) + final `3x`
          back-to-back `./check.fish --test` on final code with `ulimit -Sn 4096` and
          unit-test refactor (**3/3 PASS**, 0 failures, 28s/17s/17s; `test_pty_ctrl_d_eof`
          **38/38 PASS** total).
    - [x] **Windows (`nazmul-win.local`):** Final `10x` back-to-back run on final code
          (Run 1 full `cargo test` incl. doctests: **4,023 passed, 0 failed, 41 ignored**
          in 177s; Runs 2–10 `cargo test --all-targets`: **3,674 passed, 0 failed, 2
          ignored** in 52–61s each) — **10/10 PASS** (0 failures; `readline_async` 10/10
          PASS, `test_double_panic_prevention` 10/10 PASS).

- [ ] **Mandatory manual review (Phase 18):**
    - [ ] `tui/src/core/test_fixtures/pty_test_fixtures/pty_test_child/pty_test_child_impl.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/readline_async_pty_test_fixtures.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_d_eof_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_d_delete_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_u_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_w_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_navigation_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_alt_navigation_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/test_pty_alt_word_deletion.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/line_state/output.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/mod.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_multiline_output_test.rs`
          _(deleted)_
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_shared_writer_no_blank_line_test.rs`
          _(deleted)_
    - _Host-only changes on `nazmul-mac.local` (not in git):
      `/Library/LaunchDaemons/limit.maxfiles.plist`,
      `/Library/LaunchDaemons/com.user.softwareupdate.plist`,
      `~/Library/LaunchAgents/com.user.updates.plist`, `~/.config/fish/config.fish`,
      `~/mac-upgrade.fish`, `~/AGENTS.md`, `~/README.md`, Insync purged._

---

### Mandatory Manual Review

Verify every file modified across Phases 1 through 18 before moving this task file to
`task/done/`:

- [ ] **Script execution environment (`tui/` & `cmdr/`):**
    - [x] `tui/src/core/script/hermetic_exec_context/mod.rs`
    - [x] `tui/src/core/script/hermetic_exec_context/constants.rs`
    - [x] `tui/src/core/script/hermetic_exec_context/config.rs` _(renamed from
          `types.rs`)_
    - [x] `tui/src/core/script/mod.rs`
    - [x] `tui/src/core/script/environment.rs` _(deleted)_
    - [ ] `tui/src/core/script/hermetic_exec_context/env_helpers.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/context.rs`
    - [ ] `tui/src/core/script/temp_dir.rs`
    - [x] `tui/src/core/script/command_impl/command_run.rs`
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
- [ ] **Production code (`tui/`):**
    - [x] `tui/src/core/common/type_aliases.rs`
    - [x] `tui/src/core/common/os_string_ext.rs`
    - [ ] `tui/src/core/pty/pty_session/session_struct.rs` _(merged `session.rs` &
          `builder.rs`)_
    - [ ] `tui/src/core/terminal_io/capabilities/capabilities_impl.rs`
    - [x] `tui/src/tui/mod.rs`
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
    - [ ] `.agents/skills/concurrency-safety/SKILL.md`
    - [ ] `.agents/skills/concurrency-safety/patterns.md`
    - [ ] `.agents/skills/design-cli-args/SKILL.md`
    - [ ] `.agents/skills/design-philosophy/SKILL.md`
    - [ ] `.agents/skills/design-philosophy/patterns.md`
    - [ ] `.agents/skills/remove-crate-prefix/SKILL.md`
    - [ ] `.agents/skills/test-cross-platform/SKILL.md`
    - [ ] `.agents/skills/write-documentation/SKILL.md`
    - [ ] `task/task_prepare_v0_8_0_meta_task.md`
    - [ ] `task/task_fix_cross_platform_tests.md`
    - [ ] `task/content_const_expr_witness_token_article.md`
    - [ ] `task/content_error_design_pattern_article.md`
- [ ] **Phase 13 — Harden `TempDir` & `TempDirChildPath` against path leaks (`tui/` &
      `cmdr/`):**
    - [ ] `tui/src/core/script/temp_dir.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/mod.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/config.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/context.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/env_helpers.rs`
    - [ ] `tui/src/core/script/env_source/args.rs`
    - [ ] `tui/src/core/script/permissions.rs`
    - [ ] `tui/src/core/script/download.rs`
    - [ ] `tui/src/core/script/fs_path.rs`
    - [ ] `tui/src/core/script/package_manager.rs`
    - [ ] `tui/src/core/script/env_source/run_shell.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/test_fixtures.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/tests/test_subshell_unix.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/tests/test_subshell_windows.rs`
    - [ ] `tui/src/core/log/rolling_file_appender_impl.rs`
    - [ ] `tui/src/core/log/tracing_init.rs`
    - [ ] `tui/src/core/stack_alloc_types/into_existing.rs`
    - [ ] `tui/src/core/storage/kv.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade/perform_upgrade.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade/download.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade/swap.rs`
    - [ ] `cmdr/src/self_upgrade/check/remote_version_check_gate.rs`
    - [ ] `cmdr/src/self_upgrade/config/upgrade_config.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/typestates/checking.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/immediate_upgrade_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/immediate_upgrade_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/start_latch_and_disabled.rs`
- [ ] **Phase 14 — Harden self re-exec test helpers against fork-bombs (`tui/` &
      `cmdr/`):**
    - [ ] `tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`
    - [ ] `tui/src/core/test_fixtures/isolated_process_fixtures/mod.rs`
    - [ ] `tui/src/core/test_fixtures/isolated_process_fixtures/process_command_helpers.rs`
          _(deleted — folded into `generate_isolated_process_test.rs`)_
    - [ ] `tui/src/core/pty/pty_session/session_struct.rs` _(doc link updated to
          `spawn_isolated_process_with`)_
    - [ ] `tui/src/core/script/hermetic_exec_context/context.rs`
    - [ ] `tui/src/core/test_fixtures/pty_test_fixtures/spawn_controlled_in_pty.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_unhappy_paths.rs`
- [ ] **Phase 15 — Linux `TasksMax` containment in `check.fish` (`check*.fish`,
      `README.md`):**
    - [ ] `check_constants.fish`
    - [ ] `script_lib.fish`
    - [ ] `check_cargo.fish`
    - [ ] `check_cli.fish`
    - [ ] `README.md`
- **Phase 16 — Subprocess-isolated `ETXTBSY` hardening:** _Extracted to
  [`task_harden_exec_file_etxtbsy.md`](task_harden_exec_file_etxtbsy.md#mandatory-manual-review)._
- [ ] **Phase 17 — Windows `ConPTY` `WriteLine` fix, non-Linux warning fix, & PTY e2e test
      hardening (`tui/`):**
    - [ ] `tui/src/core/ansi/vt_100_terminal_input_parser/mod.rs`
    - [ ] `tui/src/core/pty/pty_session/threads/writer.rs`
    - [ ] `tui/src/core/pty/pty_session/events/input.rs`
    - [ ] `tui/src/core/pty/e2e_tests/cross_platform_commands.rs`
    - [ ] `tui/src/core/pty/e2e_tests/resize_test.rs`
    - [ ] `tui/src/core/pty/e2e_tests/session_test.rs`
    - [ ] `tui/src/core/pty/e2e_tests/async_session_test.rs`
- [ ] **Phase 18 — `readline_async` PTY teardown `EIO`, Windows `ConPTY`
      `ClosePseudoConsole` / `STATUS_CONTROL_C_EXIT`, & pure-VT100 unit-test refactor
      (`tui/`):**
    - [ ] `tui/src/core/test_fixtures/pty_test_fixtures/pty_test_child/pty_test_child_impl.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/readline_async_pty_test_fixtures.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_d_eof_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_d_delete_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_u_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_w_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_ctrl_navigation_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_alt_navigation_test.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/test_pty_alt_word_deletion.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/line_state/output.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/mod.rs`
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_multiline_output_test.rs`
          _(deleted)_
    - [ ] `tui/src/readline_async/readline_async_impl/readline_async_integration_tests/pty_shared_writer_no_blank_line_test.rs`
          _(deleted)_
    - _Host-only changes on `nazmul-mac.local` (not in git):
      `/Library/LaunchDaemons/limit.maxfiles.plist`,
      `/Library/LaunchDaemons/com.user.softwareupdate.plist`,
      `~/Library/LaunchAgents/com.user.updates.plist`, `~/.config/fish/config.fish`,
      `~/mac-upgrade.fish`, `~/AGENTS.md`, `~/README.md`, Insync purged._
- [x] **Phase 11 — Constructor witness & field encapsulation (`tui/`, `cmdr/`, etc):**
    - [x] `tui/src/core/ansi/terminal_raw_mode/raw_mode_core.rs`
    - [x] `tui/src/core/log/rolling_file_appender_impl.rs`
    - [x] `tui/src/core/log/tracing_config.rs`
    - [x] `tui/src/core/log/log_public_api.rs`
    - [x] `tui/src/core/log/tracing_init.rs`
    - [x] `tui/src/tui/terminal_lib_backends/direct_to_ansi/input/input_device_public_api.rs`
    - [x] `tui/src/core/pty/pty_session/session_struct.rs` _(merged `session.rs` &
          `builder.rs`)_
    - [x] `tui/src/readline_async/readline_async_api.rs`
    - [x] `tui/src/core/test_fixtures/pty_test_fixtures/pty_test_watchdog.rs`
    - [x] `tui/src/core/resilient_reactor_thread/rrt_subscriber_guard.rs`
    - [x] `tui/src/core/resilient_reactor_thread/rrt_termination_guard.rs`
    - [x] `tui/src/core/resilient_reactor_thread/rrt_engine.rs`
    - [x] `tui/src/core/resilient_reactor_thread/rrt.rs`
    - [x] `tui/src/core/resilient_reactor_thread/unit_tests/group_b_state_machine.rs`
    - [x] `tui/src/tui/editor/editor_engine/engine_struct.rs`
    - [x] `tui/src/tui/editor/test_fixtures_editor.rs`
    - [x] `tui/src/tui/editor/editor_engine/validate_scroll_on_resize.rs`
    - [x] `tui/src/tui/editor/editor_component/editor_event.rs`
    - [x] `tui/src/tui/dialog/dialog_engine/dialog_engine_struct.rs`
    - [x] `tui/src/tui/dialog/test_dialog.rs`
    - [x] `tui/src/tui/dialog/dialog_buffer/dialog_buffer_struct.rs`
    - [x] `tui/src/core/script/temp_dir.rs`
    - [x] `cmdr/src/self_upgrade/check/remote_version_check_gate.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/state_machine.rs` _(moved
          `Witness` from `typestates/mod.rs`)_
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/not_started.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/disabled.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/skipped.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/checking.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/up_to_date.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/upgrade_available.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/check_failed.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/upgrading.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/typestates/completed.rs`
    - [x] `cmdr/src/self_upgrade/upgrade_journey/upgrade_journey_macro.rs`
    - [x] `rust-analyzer-mcp-server/src/mcp/server.rs`
    - [x] `rust-analyzer-mcp-server/src/lsp/client.rs`
- [x] **Phase 12 — Eliminate unused & wasteful `Default` impls (`tui/` & skills):**
    - [x] `tui/src/tui/dialog/dialog_component/dialog_component_struct.rs` _(also removed
          redundant `_phantom`)_
    - [x] `tui/src/tui/editor/editor_component/editor_component_struct.rs`
    - [x] `tui/src/tui/dialog/dialog_engine/dialog_engine_struct.rs` _(also tightened
          constructor doc)_
    - [x] `tui/src/tui/dialog/test_dialog.rs`
    - [x] `tui/src/tui/terminal_lib_backends/direct_to_ansi/input/input_device_public_api.rs`
    - [x] `tui/src/core/resilient_reactor_thread/rrt.rs` _(kept `Default` for
          `clippy::new_without_default` & downstream ergonomics)_
    - [x] `tui/src/tui/terminal_lib_backends/direct_to_ansi/output/pixel_char_renderer.rs`
          _(kept `Default`; removed `test_default_implementation` bloat)_
    - [x] `tui/src/core/ansi/osc/pty_osc_progress_scanner.rs` _(kept `Default` for
          `clippy::new_without_default`)_
    - [x] `tui/src/core/color_wheel/lolcat.rs` _(also tightened constructor doc)_
    - [x] `tui/src/readline_async/readline_async_impl/line_state/prompt.rs`
    - [x] `tui/src/readline_async/readline_async_impl/history.rs` _(kept `Default`
          delegating to `Self::new()`)_
    - [x] `.agents/skills/design-philosophy/patterns.md`
    - [x] `tui/examples/tui_apps/ex_app_with_1col_layout/app_main.rs` _(removed redundant
          `PhantomData` & `Default`)_
    - [x] `tui/examples/tui_apps/ex_app_with_2col_layout/app_main.rs` _(removed redundant
          `PhantomData` & `Default`)_
    - [x] `tui/src/lib.rs` _(removed redundant `PhantomData` example comment)_
    - [x] `tui/README.md` _(removed redundant `PhantomData` example comment)_
    - [x] `tui/src/tui/dialog/dialog_buffer/dialog_buffer_struct.rs` _(tightened
          constructor doc)_
    - [x] `tui/src/tui/editor/editor_buffer/buffer_struct.rs` _(tightened constructor
          doc)_
