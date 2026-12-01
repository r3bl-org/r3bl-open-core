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

### Phase 4: Shared Hermetic Mock Toolchain Sandbox & Native Mock Binary (Fixes 5 Failures)

**Target files:**

- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mod.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/constants.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/sandbox.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mock_binary_compiler.rs`
  _(new)_
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mod.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`

**Root cause:** On Windows, `std::process::Command::new("rustup")` only searches `PATH`
for `.exe` binaries (ignoring `.cmd` scripts), and `CreateProcessW` in `portable_pty`
cannot directly execute `.cmd` files. Because the tests prepended `temp_dir/bin` onto the
host's `PATH`, execution fell through to the host's real `rustup.exe`.

**Design (`test_fixtures/mock_toolchain/`):**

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
}

#[derive(Debug)]
pub struct MockToolchainSandbox {
    _temp_dir: TempDir,
    bin_dir: PathBuf,
    rustup_home: PathBuf,
    cargo_home: PathBuf,
    invocations_log: PathBuf,
    maybe_toolchain: Option<MockToolchain>,
}
```

2. **3-Layer Host Isolation (`MockToolchainSandbox::run_controlled_process`):**
    - **Layer 1 — Hermetic `PATH` on ALL OSes (never inherits host `PATH` or
      `~/.cargo/bin`):**
        - Unix: `<bin_dir>` only
        - Windows: `<bin_dir>;<SystemRoot>\System32` (falling back to
          `C:\Windows\System32`)
    - **Layer 2 — Quarantined `RUSTUP_HOME` & `CARGO_HOME`:**
        - `.env("RUSTUP_HOME", &self.rustup_home)` (`<temp_dir>/rustup_home`)
        - `.env("CARGO_HOME", &self.cargo_home)` (`<temp_dir>/cargo_home`)
    - **Layer 3 — Single shared controller helper:**
        - Both `install_via_rustup_happy_paths.rs` and
          `install_via_rustup_unhappy_paths.rs` delegate subprocess spawning and
          `invocations.log` reading exclusively through `MockToolchainSandbox`.

3. **Single Cross-Platform Native Mock Binary (`mod constants`,
   `mod mock_binary_compiler`):**
    - Compiles a zero-dependency Rust mock source once per test binary via
      `env::var_os("RUSTC").unwrap_or_else(|| OsString::from("rustc"))` into a
      `OnceLock<Vec<u8>>` (compiling inside a disposable `try_create_temp_dir()` that
      drops immediately after `fs::read`, leaving zero leaked temp directories).
    - Each sandbox writes those cached bytes to `bin_dir/rustup{EXE_SUFFIX}` and
      `bin_dir/cargo{EXE_SUFFIX}` on **Linux, macOS, and Windows alike** (no shell-script
      vs `.exe` duplication). The mock binary inspects `argv[0]` (`file_stem` ->
      `"rustup"` or `"cargo"`), appends its invocation line to `R3BL_MOCK_LOG_PATH`,
      writes stdout / raw `OSC 9;4` sequences, flushes stdout, and exits with the
      behavior-appropriate code.

- [ ] **Mandatory manual review (Phase 4):**
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mod.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/constants.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/sandbox.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mock_binary_compiler.rs`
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

1. Run `./check.fish --check` locally and audit `git diff` across all modified files.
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
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mod.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/constants.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/sandbox.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mock_binary_compiler.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
- `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`
- `tui/src/core/script/package_manager.rs`

**Changes:**

1. **Shared `r3bl_tui` spawning primitive:** Renamed `ISOLATED_PROCESS_ENV_VAR` to
   `ENV_VAR_KEY_ISOLATED_PROCESS` (`"R3BL_ISOLATED_PROCESS"`) and added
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
3. **Align `mock_toolchain/` & `package_manager.rs`:** Migrated
   `MockToolchainSandbox::run_controlled_process` and both `package_manager.rs` isolated
   tests onto `spawn_isolated_process_with`, aligned all naming and docs to `r3bl_tui`'s
   **Controller / Controlled** terminology, standardized IPC env var constants
   (`ENV_VAR_KEY_ISOLATED_PROCESS`, `constants::ENV_VAR_KEY_MOCK_BEHAVIOR`,
   `constants::ENV_VAR_KEY_MOCK_LOG_PATH`), renamed `MockToolchainBehavior` to
   `MockToolchain` with `MockToolchain::as_str()` (modeling an empty `PATH` via
   `Option<MockToolchain>` in `MockToolchainSandbox::new`), exposed `mock_toolchain` to
   `cargo doc` via `#[cfg(any(test, doc))]`, folded `hermetic_env` into private methods on
   `MockToolchainSandbox`, and split `mock_toolchain.rs` into the `mock_toolchain/`
   subfolder (`mod.rs`, `constants.rs`, `sandbox.rs`, `mock_binary_compiler.rs`).

---

### Phase 8: Promote `HermeticExecContext` into `tui/src/core/script/`

Promote the general-purpose RAII directory (`cwd`, `bin/`, `home/`, `tmp/`) and
process-environment containment layer out of `MockToolchainSandbox` into `r3bl_tui`
(`tui/src/core/script/hermetic_exec_context/`), aligned directly with `env_source`'s
[`BaseEnv`] (`Hermetic` vs. `Inherit`) and `EnvMap`.

#### Exact Public Types & Signatures

**1. Shared `BaseEnv` command applicators (`tui/src/core/script/env_source/args.rs`):**

```rust
impl BaseEnv {
    /// Applies this base environment to a [`std::process::Command`] (`env_clear()` +
    /// `envs(map)` when [`BaseEnv::Hermetic`]; no-op when [`BaseEnv::Inherit`]).
    pub fn apply_to_std_command(&self, cmd: &mut std::process::Command);

    /// Applies this base environment to a [`TokioCommand`] (`env_clear()` + `envs(map)`
    /// when [`BaseEnv::Hermetic`]; no-op when [`BaseEnv::Inherit`]).
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand);
}
```

**2. `HermeticExecContext` (`tui/src/core/script/hermetic_exec_context/`):**

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnvScope {
    /// Clears ambient host env (`BaseEnv::Hermetic`) and seeds a deterministic OS
    /// baseline pointing into `<root>/{home,tmp}`:
    /// - Unix: `HOME`, `TMPDIR`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`,
    ///   `USER="hermetic"`, `LOGNAME="hermetic"`, `PATH`
    /// - Windows: `USERPROFILE`, `TEMP`, `TMP`, `USERNAME="hermetic"`, `SystemRoot`,
    ///   `ComSpec`, `PATHEXT`, `PATH`
    #[default]
    Hermetic,

    /// Inherits the ambient parent process environment (`BaseEnv::Inherit`), overriding
    /// `PATH` (per [`PathScope`]) and any explicit `.env_var(...)` keys.
    Inherit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PathScope {
    /// `<root>/bin` + minimal OS system dirs (`/usr/bin:/bin` on Unix;
    /// `<SystemRoot>\System32;<SystemRoot>` on Windows).
    #[default]
    SystemBaseline,

    /// `<root>/bin` alone on Unix; `<root>/bin;<SystemRoot>\System32` on Windows
    /// (`System32` provides `conhost.exe` for Windows `ConPTY`).
    BinDirOnly,

    /// Prepends `<root>/bin` onto the host's `PATH`.
    PrependToHost,

    /// Leaves the host's `PATH` unchanged.
    InheritHost,
}

#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum HermeticExecContextError {
    #[error("Failed to create hermetic execution context root directory")]
    CreateRootTempDir(#[source] TempDirError),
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
        src_err: FsOpError,
    },
    #[error("Failed to join PATH entries for hermetic execution context")]
    JoinPaths(#[source] std::env::JoinPathsError),
}

#[derive(Debug, Clone, Default)]
pub struct HermeticExecContextBuilder { /* env_scope, path_scope, env_overrides: EnvMap */ }

impl HermeticExecContextBuilder {
    #[must_use] pub fn env_scope(self, scope: EnvScope) -> Self;
    #[must_use] pub fn path_scope(self, scope: PathScope) -> Self;
    #[must_use] pub fn env_var(self, key: impl Into<String>, val: impl Into<String>) -> Self;
    pub fn try_build(self) -> Result<HermeticExecContext, HermeticExecContextError>;
}

#[derive(Debug)]
pub struct HermeticExecContext { /* temp_dir, work_dir, bin_dir, maybe_home_dir, base_env: BaseEnv, inherit_overrides: EnvMap */ }

impl HermeticExecContext {
    #[must_use] pub fn builder() -> HermeticExecContextBuilder;

    #[must_use] pub fn root_dir(&self) -> &Path;
    #[must_use] pub fn work_dir(&self) -> &Path;
    #[must_use] pub fn bin_dir(&self) -> &Path;
    #[must_use] pub fn maybe_home_dir(&self) -> Option<&Path>;
    #[must_use] pub fn as_base_env(&self) -> &BaseEnv;

    pub fn try_create_subdir(&self, rel_path: impl AsRef<Path>) -> Result<PathBuf, HermeticExecContextError>;
    pub fn try_install_native_binary(&self, stem: &str, exe_bytes: &[u8]) -> Result<PathBuf, HermeticExecContextError>;
    pub fn try_install_script(&self, file_name: &str, content: &str) -> Result<PathBuf, HermeticExecContextError>;

    #[must_use] pub fn tokio_command(&self, program: impl AsRef<OsStr>) -> TokioCommand;
    #[must_use] pub fn std_command(&self, program: impl AsRef<OsStr>) -> std::process::Command;
    pub fn apply_to_tokio_command(&self, cmd: &mut TokioCommand);
    pub fn apply_to_std_command(&self, cmd: &mut std::process::Command);
    pub fn apply_env_to_std_command(&self, cmd: &mut std::process::Command);
}
```

#### Steps

- [ ] Add `BaseEnv::apply_to_std_command` and `BaseEnv::apply_to_tokio_command` in
      `tui/src/core/script/env_source/args.rs`, cross-link `HermeticExecContext` in
      `BaseEnv`'s rustdocs, and reuse `base_env.apply_to_std_command(&mut cmd)` inside
      `tui/src/core/script/env_source/run_shell.rs`.
- [ ] Create
      `tui/src/core/script/hermetic_exec_context/{mod.rs, types.rs, hermetic_exec_context_impl.rs}`
      and wire `mod hermetic_exec_context; pub use hermetic_exec_context::*;` into
      `tui/src/core/script/mod.rs`.
- [ ] Cross-reference `HermeticExecContext` from the `# Warning` doc section on
      `try_create_temp_dir_and_cd!` in `tui/src/core/script/temp_dir.rs` as the
      thread-safe / async-safe alternative.
- [ ] Add unit and async command-execution tests covering `EnvScope` (`Hermetic` vs.
      `Inherit`), `PathScope` variants (including Windows `SystemRoot` / `ComSpec` /
      `PATHEXT` baseline), `as_base_env()` interop with `try_env_source`, concurrent
      `work_dir` isolation without process `cwd` mutation, and staged binary execution.
- [ ] Migrate `MockToolchainSandbox`
      (`cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/`)
      and `tui/src/core/script/package_manager.rs`'s isolated tests onto
      `HermeticExecContext`, removing duplicated `TempDir`, `bin_dir`,
      `build_hermetic_path`, and `chmod` logic.

---

### Mandatory Manual Review

Verify every file modified across Phases 1 through 8 before moving this task file to
`task/done/`:

- [ ] **Production code (`tui/`):**
    - [ ] `tui/src/core/pty/pty_session/builder.rs`
    - [ ] `tui/src/core/terminal_io/capabilities/capabilities_impl.rs`
- [ ] **Script execution environment (`tui/src/core/script/`):**
    - [ ] `tui/src/core/script/mod.rs`
    - [ ] `tui/src/core/script/temp_dir.rs`
    - [ ] `tui/src/core/script/env_source/args.rs`
    - [ ] `tui/src/core/script/env_source/run_shell.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/mod.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/types.rs`
    - [ ] `tui/src/core/script/hermetic_exec_context/hermetic_exec_context_impl.rs`
- [ ] **Shared test fixtures (`tui/` & `cmdr/`):**
    - [ ] `tui/src/core/test_fixtures/isolated_process_fixtures/generate_isolated_process_test.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mod.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mod.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/constants.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/sandbox.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain/mock_binary_compiler.rs`
- [ ] **Integration & unit tests (`tui/` & `cmdr/`):**
    - [ ] `tui/src/core/script/package_manager.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/tests/test_subshell_windows.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`
- [ ] **Skills & task docs:**
    - [ ] `.agents/skills/test-cross-platform/SKILL.md`
    - [ ] `task/task_fix_cross_platform_windows_tests.md`
