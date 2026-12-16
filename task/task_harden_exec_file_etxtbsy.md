Task: Harden `exec_file.rs` Against `ETXTBSY` & Concurrent Load Races

## Overview

Extracted from Phase 16 of
[`task_fix_cross_platform_tests.md`](task_fix_cross_platform_tests.md) and
paired with
[`content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`](content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md).

Eliminate Unix `ETXTBSY` (`ErrorKind::ExecutableFileBusy`) and concurrent executable
staging/overwrite races under multi-threaded load (both `cargo test` and production
callers) in `tui/src/core/script/exec_file.rs` (`try_copy_exec_file` and
`try_write_exec_file`), backed by collision-free `{name}-{fruit}-{id:016x}` temporary
directories (`friendly_random_id.rs`, `temp_dir.rs`) and a self-verifying canary +
adversarial stress test suite that **empirically proves** the kernel races are triggered
before proving our helpers survive them.

### Why `flock(2)` Failed

An initial `flock(2)` read-only lock barrier reduced `ETXTBSY` by ~6,600x in our
fork-storm stress test (from 66/400 on plain `fs::copy`/`fs::write` down to 1/40,000
isolated), yet still flaked under 16-core full-suite CPU saturation (2 hits on Run 1 of
full `r3bl_tui`). In Linux `fs/file_table.c`, `__fput()` executes
`locks_remove_file(file)` **before** `ima_file_free()`, `f_op->release()`, and
`put_write_access(inode)`, leaving a residual multi-core preemption window where
`ro_file.lock()` wakes while `inode->i_writecount` is still `1`. Moving destination inode
creation into a single-threaded `/bin/cp` subprocess leverages Linux `kernel/exit.c`
`do_exit()` ordering (`exit_files()` -> `__fput()` -> `put_write_access(inode)` before
`exit_notify()` wakes `waitpid()`), eliminating that window with zero `unsafe` and zero
retries.

### Remaining Gaps Fixed

1. **Production Hazard 1: Non-atomic in-place `/bin/cp -pf -- <src> <dst>` & reverse
   `ETXTBSY` / torn-binary races (`exec_file.rs`):**
    - `ETXTBSY` works in **both** directions on Linux:
        - **Forward `ETXTBSY` (`i_writecount > 0`):** `execve()` fails if any process
          (such as a sibling `fork()` child before its own `execve()`) holds a writable fd
          to the target inode.
        - **Reverse `ETXTBSY` (`i_writecount < 0`, `MAP_DENYWRITE`):** Opening an actively
          executing ELF binary for writing (`O_WRONLY | O_TRUNC`) fails with `ETXTBSY`.
    - Running `/bin/cp -pf -- <src> <dst>` directly against `<dst>` modifies `<dst>`
      non-atomically: when `<dst>` already exists, is actively executing, or is targeted
      by concurrent writers/executors, direct `/bin/cp -pf` either truncates `<dst>` in
      place or unlinks-then-recreates `<dst>` mid-stream, exposing `ENOENT`, `0`-byte or
      half-written executables (`ENOEXEC` / torn scripts), transient `EACCES` windows
      before `fchmod`, or `cp -f` races between concurrent writers.
    - In `try_write_exec_file`, `staging_file` is currently written with default non-exec
      mode (`0o644`) before delegating to `try_copy_exec_file`, so `<dst>` appears on disk
      without `+x` until a caller invokes `try_set_file_executable` afterward (an `EACCES`
      race window when overwriting an executable under concurrent load).
2. **Production Hazard 2: Process-crashing `panic!` under OS resource pressure
   (`exec_file.rs`):**
    - `try_copy_exec_file` returns `io::Result<()>` yet calls
      `.unwrap_or_else(|err| panic!(...))` on `Command::new("/bin/cp")...output()`. Under
      process or fd exhaustion (`EAGAIN` when hitting `RLIMIT_NPROC` or `TasksMax=1024`,
      `EMFILE`/`ENFILE`) or non-FHS containers, it panics and crashes the process instead
      of returning `Err(io::Error)`.
3. **Fragmented / low-entropy ID generation (`friendly_random_id.rs`):**
    - Unified the prior split between low-entropy 3-digit `generate_friendly_random_id()`
      and under-allocated `generate_friendly_strongly_random_id()` (which depended on
      `uuid` and `InlineString`) into a single
      `pub fn generate_friendly_random_id() -> String` formatting
      `{name}-{fruit}-{id:016x}` (`25..=36` lowercase ASCII bytes, `20 × 20 × 2^64`
      keyspace / ~72.6 bits of entropy), preallocated once with exact capacity
      `String::with_capacity(name.len() + fruit.len() + 16 + 2)`.
4. **Test-Suite Gap 1: No negative-control ("canary") proof & `posix_spawnp` bypass
   (`exec_file.rs`):**
    - `test_subprocess_prevents_etxtbsy_under_concurrent_fork_storm` only runs the
      hardened helpers and has **no negative-control assertion** proving the storm
      actually triggers `ErrorKind::ExecutableFileBusy` (`ETXTBSY`) with unhardened
      `std::fs` operations.
    - Worse, `Command::new("/bin/sh").current_dir(&cwd).status()` does **not** force
      `fork()` on modern Linux (`glibc >= 2.29` / `musl`): Rust's `std`
      (`library/std/src/sys/process/unix/unix.rs`) resolves
      `posix_spawn_file_actions_addchdir_np` and takes the `posix_spawnp`
      (`CLONE_VM | CLONE_VFORK`) fast path, while `.status()` spends >99% of wall-clock
      time waiting in `waitpid()` for `/bin/sh` startup/teardown. Real workloads in our
      codebase (`HermeticExecContext` overriding `PATH` with bare command names, and
      `portable-pty` `forkpty()`) hit `std`'s `env_saw_path() && !program_is_path()`
      fallback, which executes **true `fork()`** and walks `PATH` entries via `execve()`
      in the child before `O_CLOEXEC` fires.
5. **Test-Suite Gap 2: No live-ELF reverse-`ETXTBSY` (`MAP_DENYWRITE`) or concurrent
   same-path contention tests (`exec_file.rs`):**
    - Existing stress iterations only target unique `copied_{tid}_{iter}.sh` /
      `written_{tid}_{iter}.sh` paths (`64 KiB`) and never test overwriting a live
      executing ELF binary or concurrent multi-writer + multi-executor contention on a
      shared destination path.

### Why `cp` Plus `rename` (Not `mv`)

We **cannot** replace `/bin/cp` + `std::fs::rename` with `mv`. Both pieces perform
distinct kernel jobs; this rationale **must** be summarized in `exec_file.rs`'s
module-level `//!` rustdocs and empirically verified by our Linux canary test:

1. **Why `fs::write(tmp)` + `/bin/mv tmp dst` (or `fs::rename(tmp, dst)` without
   `/bin/cp`) reintroduces forward `ETXTBSY`:**
    - When `try_write_exec_file` writes `staging_file` in-process via `std::fs::write`,
      the multi-threaded parent briefly holds a writable fd to that staging inode
      (`Inode A`), so a concurrent `fork()` (`Child B`) can inherit that writable fd
      (`Inode A`'s `i_writecount > 0`).
    - On the same mount (for example, `/tmp` -> `/tmp`, or `<staged_exec>` -> `<dst>`),
      `/bin/mv` simply invokes `rename(2)`, moving **that exact same poisoned `Inode A`**
      onto `<dst>`. Spawning `<dst>` immediately afterward checks `Inode A`'s
      `i_writecount` and fails with `ETXTBSY`.
    - `/bin/cp -pf -- <src_or_staging> <staged_exec>` is what **breaks inode identity**:
      single-threaded `/bin/cp` opens `<src_or_staging>` `O_RDONLY` and creates a
      **brand-new `Inode B`** at `<staged_exec>` (inside a same-mount `TempDir` created in
      `dst`'s parent directory via `try_create_temp_dir_in_base_dir`) that the parent
      never opened for writing, guaranteeing `Inode B`'s `i_writecount == 0` when
      `/bin/cp` exits. (And for `try_copy_exec_file`, `source_file_path` must remain
      intact anyway, so copying is mandatory.)
2. **Why `std::fs::rename(&staged_exec, &dst)` beats spawning `/bin/mv` after `/bin/cp`:**
    - Once `/bin/cp` exits, `<staged_exec>` (`Inode B`, `i_writecount == 0`) is already on
      the exact same mount as `<dst>`.
    - `std::fs::rename` invokes the single `rename(2)` VFS metadata syscall in-process,
      **opening zero file descriptors** (nothing for a concurrent `fork()` to inherit).
    - Spawning `/bin/mv` after `/bin/cp` would double subprocess `fork`/`exec` overhead on
      every call purely to execute the same `rename(2)` syscall, and
      `/bin/mv -f file existing_dir` silently moves `file` _inside_ `existing_dir`,
      whereas `std::fs::rename(file, existing_dir)` atomically fails in the kernel with
      `EISDIR`.

---

## Architecture & Exact Design

- **`tui/src/core/misc/friendly_random_id.rs` & `tui/src/core/script/temp_dir/`:**
    - Unified into a single `pub fn generate_friendly_random_id() -> String` (removing
      `generate_friendly_strongly_random_id`, `uuid`, and `InlineString`) that formats
      `{name}-{fruit}-{16_hex_digits}` (`25..=36` lowercase ASCII bytes, 64-bit random
      `u64` formatted as 16 lowercase hex digits, ~72.6 bits of entropy), preallocated
      once with exact capacity `String::with_capacity(name.len() + fruit.len() + 16 + 2)`
      and `mod constants` placed below the public function.
    - `TempDir::try_new(maybe_base_dir: Option<&Path>) -> Result<TempDir, TempDirError>`
      serves as the sole `TempDir` constructor chokepoint: it lexically rejects empty
      `""`, any `Component::ParentDir` (`..`), and ambiguous Windows half-relative paths
      (`try_validate_base_dir`), anchors relative paths via `std::path::absolute` so
      `TempDir.inner` is always absolute (`try_cd`-safe `Drop` `remove_dir_all`), and
      atomically creates the uniquely named directory via `std::fs::create_dir` (requiring
      the resolved base directory to already exist on disk).
    - Top-level
      `pub fn try_create_temp_dir_in_base_dir(arg_base_dir: impl AsRef<Path>) -> Result<TempDir, TempDirError>`
      delegates to `TempDir::try_new(Some(arg_base_dir.as_ref()))`, creating the directory
      atomically via `std::fs::create_dir` (never creating missing ancestor directories)
      on the exact same mount as `arg_base_dir`.
    - `try_create_temp_dir()` delegates to `TempDir::try_new(None)`, validating
      `std::env::temp_dir()` and atomically creating the uniquely named child directory.
    - `temp_dir/` is split into a focused folder module (`mod.rs`,
      `temp_dir_public_api.rs`, `temp_dir_struct.rs`, `child_path.rs`, and `errors.rs`)
      with flat barrel re-exports (eliminating the outlier `pub mod temp_dir_errors`
      sub-namespace) and a 2-tier error hierarchy of 3 atomic 1-mode leaf structs
      (`TempDirBaseDirError`, `TempDirChildPathError`, `TempDirIoError`) under 2 flat
      transparent union enums (`TempDirError`, `TempDirCreateSubdirError`) with zero
      nested enums or unreachable variants.
- **`tui/src/core/script/exec_file.rs`** (attached and barrel-exported via
  `tui/src/core/script/mod.rs`):
    - **Same-mount `TempDir` staging (`#[cfg(unix)] mod unix_impl`):**
        - Reuses `try_create_temp_dir_in_base_dir(parent_dir)` + `TempDirChildPath`
          (`staged_exec`) and `TempDir::drop` (`remove_dir_all`) for automatic RAII
          cleanup on both success (deleting the emptied staging directory after
          `fs::rename` moves `staged_exec` onto `dst`) and error/unwind — eliminating any
          custom file-guard struct or manual `disarm()`.
    - **`pub fn try_copy_exec_file(source_file_path: impl AsRef<Path>, destination_file_path: impl AsRef<Path>) -> io::Result<()>`:**
        - On Unix (`#[cfg(unix)]`):
            1. Reject existing destination directories upfront via
               `destination_file_path.is_dir()` (`stat(2)`, opening zero fds) with
               `io::ErrorKind::IsADirectory`. Validate `destination_file_path.file_name()`
               via `resolve_destination_parent_dir` (returning
               `io::ErrorKind::InvalidInput` if missing, e.g. `""`), and resolve
               `parent_dir` (normalizing empty `""` parent on bare relative paths like
               `"foo.sh"` to `Path::new(".")`).
            2. Create an exclusive staging `TempDir` on the **same mount** inside
               `parent_dir` via `try_create_temp_dir_in_base_dir(parent_dir)` (failing
               fast with `io::ErrorKind::NotFound` if `parent_dir` does not exist) and
               join `staging_dir.try_join("staged_exec")` (`TempDirChildPath`).
            3. Run `/bin/cp -pf -- <source_file_path> <staged_exec>` in a single-threaded
               subprocess, propagating spawn failures via
               `.map_err(|err| io::Error::new(err.kind(), format!("failed to spawn `/bin/cp`: {err}")))?`
               instead of panicking (removing `# Panics` from rustdocs).
            4. Once `.output()` returns (`inode->i_writecount == 0` on `<staged_exec>`,
               full payload and `-p` executable permissions persisted), atomically replace
               `destination_file_path` via
               `std::fs::rename(&staged_file, destination_file_path)?`; `TempDir::drop`
               then removes the emptied staging directory automatically.
        - On Windows (`#[cfg(not(unix))]`): delegate directly to `std::fs::copy`.
    - **`pub fn try_write_exec_file(destination_file_path: impl AsRef<Path>, content_bytes: impl AsRef<[u8]>) -> io::Result<()>`:**
        - On Unix (`#[cfg(unix)]`):
            1. Create an exclusive RAII `TempDir` via `try_create_temp_dir()`, write
               `content_bytes` via `std::fs::write(&staging_file, content_bytes)` to an
               unexecuted staging inode, and pre-apply `0o755` executable mode bits via
               `std::fs::set_permissions(&staging_file, Permissions::from_mode(0o755))?`
               (`chmod(2)`, opening zero fds).
            2. Delegate to `try_copy_exec_file(&staging_file, destination_file_path)` so
               `/bin/cp -pf` preserves `0o755` onto `<staged_exec>` and `fs::rename`
               publishes `destination_file_path` **already executable** at the atomic
               instant it appears (zero `0o644` `EACCES` window on creation or overwrite;
               callers like `HermeticExecContext::try_write_exec_file` that still call
               `try_set_file_executable` afterward remain idempotent and preserve
               `HermeticExecContextError::SetExecutable` separation).
        - On Windows (`#[cfg(not(unix))]`): delegate directly to `std::fs::write`.
    - **Module-level `//!` & function-level `///` rustdocs (`exec_file.rs`):**
        - Document **both** forward `ETXTBSY` (`fork()` fd inheritance,
          `i_writecount > 0`) and reverse `ETXTBSY` / torn-binary overwrite hazards
          (`MAP_DENYWRITE`, `i_writecount < 0`).
        - Explicitly summarize the two-part **`/bin/cp` + `std::fs::rename` (and not
          `mv`)** design justification: why `fs::write(tmp)` + `mv`/`rename` preserves the
          parent-poisoned inode (`Inode A`), how `/bin/cp` into `<staged_exec>` mints a
          clean `Inode B` (`i_writecount == 0`), and why in-process `std::fs::rename`
          swaps the directory entry with zero fds, `EISDIR` safety, and no second
          subprocess.
        - Document all three Linux negative-control canaries in
          `# Canary Verification Suite` as a compact nested list (and cross-reference them
          from `# Rejected Alternatives`), showing how Canaries #1, #2, and #3
          symmetrically prove both halves of `/bin/cp` + `std::fs::rename` are necessary.
        - Replace `# Panics` sections with fallible `# Errors` documentation.
    - **Self-verifying canary & adversarial load test suite (`#[cfg(test)] mod tests` in
      `exec_file.rs`):**
        1. **Unit & overwrite hygiene (`test_try_copy_exec_file`,
           `test_try_write_exec_file`):** Verify immediate `0o755` permissions on Unix for
           both helpers, execution output, overwriting an existing executable, error
           branches (missing source, `ErrorKind::NotFound` on missing parent dir across
           all platforms, `ErrorKind::IsADirectory`), and **zero leftover staging
           directories** (`assert_no_leftover_staging_dirs`) on both success and error
           paths.
        2. **Shared true-`fork()` storm fixture (`ForkStorm`, `#[cfg(unix)]`, zero
           `unsafe`):** Spawns bare `"sh"` (`-c ":"`) with `.env("PATH", &storm_path)`
           (where `storm_path` prepends `768` dummy directories on Linux / `32` on macOS
           inside the storm `TempDir` before `/usr/bin:/bin`). In Rust's `std`,
           `env_saw_path() && !program_is_path()` bypasses `posix_spawnp` (`CLONE_VFORK`)
           and forces **true `fork()`**, while the dummy prefix directories stretch the
           child's post-`fork()` / pre-`O_CLOEXEC` `execve` search window; each of `12`
           storm threads maintains a FIFO batch of `2` in-flight `.spawn()`ed children so
           up to `24` forked children overlap inside `[fork() .. execve()]` simultaneously
           within `TasksMax=1024`.
        3. **Canary #1 (Linux forward-`ETXTBSY` & `write + rename/mv` refutation,
           `test_fork_storm_canary_triggers_etxtbsy_with_unhardened_std_fs`,
           `#[cfg(target_os = "linux")]`):** Runs **three** unhardened strategies
           (`256 KiB` script payload + immediate `Command::new(&dst).output()`) under
           `ForkStorm` with early exit:
            - Plain `std::fs::copy(&src, &dst)`
            - Plain `std::fs::write(&dst, ...)` + `chmod 0o755`
            - Staged in-process `std::fs::write(&sibling_tmp, ...)` + `chmod 0o755` +
              `std::fs::rename(&sibling_tmp, &dst)` (the exact same-mount `rename(2)` that
              `/bin/mv` performs without `/bin/cp`!)

            **Asserts that `ErrorKind::ExecutableFileBusy` (`ETXTBSY`) IS reproduced on
            all three.** This guarantees `ForkStorm` never passes vacuously AND
            empirically proves in CI why `write(tmp) + mv/rename` fails without `/bin/cp`
            breaking inode identity.

        4. **Proof #1 (Unix forward-`ETXTBSY` stress test,
           `test_subprocess_prevents_forward_etxtbsy_under_verified_fork_storm`,
           `#[cfg(unix)]`):** Runs `4` writer threads × `50` copy + `50` write cycles
           (`400` immediate spawns of a `256 KiB` multi-page script) under the exact
           `ForkStorm` verified lethal by Canary #1, asserting **0 errors** and **0
           leftover staging directories**.
        5. **Canary #2 + Proof #2a (Deterministic Linux live-ELF reverse-`ETXTBSY`,
           `MAP_DENYWRITE`,
           `test_atomic_overwrite_of_running_elf_prevents_reverse_etxtbsy`,
           `#[cfg(target_os = "linux")]`):** Copies `/bin/sh` (a native ELF binary mapped
           `MAP_DENYWRITE` / `i_writecount < 0` by `fs/binfmt_elf.c`, unlike `#!` scripts)
           to `running_elf`, spawns `-c "echo ready; read _ || true"` with piped
           `stdin`/`stdout`, waits for `"ready\n"` (zero `sleep` calls), **asserts as a
           canary** that in-place `OpenOptions::new().write(true).open(&running_elf)`
           fails with `ErrorKind::ExecutableFileBusy`, and **then proves** both
           `try_copy_exec_file` and `try_write_exec_file` overwrite `running_elf` while it
           is actively executing (`Ok(())`), the running child exits `0` cleanly when
           `stdin` closes, and spawning the overwritten `running_elf` succeeds.
        6. **Proof #2b (Unix concurrent same-path multi-writer + multi-executor contention
           stress test, `test_concurrent_same_path_overwrites_and_executions_never_flake`,
           `#[cfg(unix)]`):** `4` executor threads continuously spawn a shared
           `shared_target.sh` (`256 KiB` outputting `"v1"` or `"v2"`) while `4` writer
           threads (`2` `try_copy_exec_file`, `2` `try_write_exec_file`) concurrently
           overwrite **that exact same `shared_target.sh` path** between `"v1"` and `"v2"`
           under `ForkStorm` load, asserting **0 `ETXTBSY`**, **0 `ENOENT`**, **0
           `EACCES`**, **0 `ENOEXEC` / torn outputs**, and **0 leftover staging
           directories**.
        7. **Canary #3 (Linux direct-`/bin/cp -pf` negative control,
           `test_direct_cp_canary_fails_under_concurrent_same_path_execution`,
           `#[cfg(target_os = "linux")]`):** Runs `4` writer threads executing direct
           `/bin/cp -pf -- <src> <shared_target>` (omitting same-mount staging +
           `std::fs::rename`, matching our discarded Phase 1 implementation) against `4`
           concurrent executor threads invoking `Command::new(&shared_target).output()` on
           a `256 KiB` script alternating `"v1"` and `"v2"`, using bounded loops and an
           `AtomicBool` early-exit short-circuit. Asserts that executors reproducibly
           observe a non-atomic overwrite failure (`ETXTBSY`, `ENOENT`, `EACCES`,
           `ENOEXEC`, non-zero exit status, or torn/empty `stdout`), symmetrically proving
           with Canary #1 that omitting `/bin/cp` breaks forward `fork()` isolation and
           omitting same-mount `rename(2)` breaks concurrent same-path overwrites.

---

## Implementation Plan

### [x] Phase 1: Baseline Subprocess Wiring & Unified Friendly Random IDs

- [x] Unify `friendly_random_id.rs` into a single
      `pub fn generate_friendly_random_id() -> String` (`{name}-{fruit}-{id:016x}`, 64-bit
      random hex suffix, exact `name.len() + fruit.len() + 16 + 2` capacity,
      `mod constants` below the public function; removing
      `generate_friendly_strongly_random_id`, `uuid`, and `InlineString`).
- [x] Create `tui/src/core/script/exec_file.rs` unifying `try_copy_exec_file` and
      `try_write_exec_file` onto `/bin/cp -pf --` with `is_dir()` guards, attach via
      `tui/src/core/script/mod.rs`, clean up `crates_api.rs`, `github_api.rs`, and
      `permissions.rs`, and wire `HermeticExecContext::try_write_exec_file` plus
      `self_replace_{happy,unhappy}_paths.rs`.

### [x] Phase 2: Atomic Same-Mount `TempDir` Staging & `temp_dir.rs` Organization

- [x] Add top-level
      `pub fn try_create_temp_dir_in_base_dir(arg_base_dir: impl AsRef<Path>) -> Result<TempDir, TempDirError>`
      using `generate_friendly_random_id()` and atomic `std::fs::create_dir` (never
      creating missing ancestor directories), move `validate_contained_relative_path` into
      `impl TempDirChildPath`, and organize `tui/src/core/script/temp_dir.rs`
      top-to-bottom in progressive-disclosure order (top-level public API entry points →
      structs & `impl` blocks → error types → unit tests).
- [x] Implement same-mount `TempDir` staging (`resolve_destination_parent_dir(dst)` +
      `try_create_temp_dir_in_base_dir(parent_dir)` + `TempDirChildPath` `staged_exec`) +
      single-threaded `/bin/cp -pf --` + atomic `std::fs::rename` + automatic
      `TempDir::drop` RAII cleanup in `try_copy_exec_file` on Unix, replacing the
      `/bin/cp` spawn `panic!` with fallible `io::Result` propagation
      (`tui/src/core/script/exec_file.rs`).
- [x] Pre-apply `0o755` permissions on `staging_file` inside `try_write_exec_file` before
      delegating to `try_copy_exec_file` so `destination_file_path` never lands on disk
      without `+x` (`tui/src/core/script/exec_file.rs`).
- [x] Update module-level `//!` and function `///` rustdocs across `exec_file.rs` (full
      justification for `/bin/cp` + `std::fs::rename` over `mv`, forward vs. reverse
      `ETXTBSY`, and fallible `# Errors`), `temp_dir.rs` (including
      `# Concurrency and Stress Testing` cross-referencing `exec_file`), and
      `friendly_random_id.rs` (exact capacity, collision headroom, and
      `try_create_temp_dir_in_base_dir()` links).

### [x] Phase 3: 3-Canary & Contention Stress Suite

- [x] Build the shared true-`fork()` `ForkStorm` fixture (`env("PATH", ...)`, bare `"sh"`,
      `768` Linux / `32` macOS dummy prefix dirs, and `12` threads × `2` batched in-flight
      children) in `tui/src/core/script/exec_file.rs`.
- [x] Implement Canary #1
      (`test_fork_storm_canary_triggers_etxtbsy_with_unhardened_std_fs` on Linux, proving
      plain `fs::copy`, plain `fs::write`, and `fs::write(sibling_tmp) + fs::rename` all
      hit `ExecutableFileBusy`) and Proof #1
      (`test_subprocess_prevents_forward_etxtbsy_under_verified_fork_storm` on Unix with
      `256 KiB` payloads).
- [x] Implement Canary #2 + Proof #2a
      (`test_atomic_overwrite_of_running_elf_prevents_reverse_etxtbsy` on Linux, zero
      `sleep` calls) and Proof #2b
      (`test_concurrent_same_path_overwrites_and_executions_never_flake` on Unix), plus
      `assert_no_leftover_staging_dirs` and unified `io::ErrorKind::NotFound` assertions
      across Unix and Windows.
- [x] Implement Canary #3
      (`test_direct_cp_canary_fails_under_concurrent_same_path_execution` +
      `is_direct_cp_race_error`) in `linux_tests` with bounded writer/executor loops,
      `Barrier` synchronization, and an `AtomicBool` early-exit short-circuit asserting
      non-atomic overwrite failure (`ETXTBSY`, `ENOENT`, `EACCES`, `ENOEXEC`, non-zero
      exit status, or torn/empty `stdout`), and document `# Canary Verification Suite`
      (compact nested list) in `exec_file.rs`.

### [x] Phase 4: Rewrite Companion Tutorial

- [x] Rewrite Sections 2, 3, 4.1, 4.4, 5, and the Phase 4 video outline in
      `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md` to match the
      final architecture and empirical proofs:
    - **Section 2 (Minimal Reproducer):** Replace the
      `Command::new("/bin/sh").current_dir(...)` storm (`posix_spawnp` / `CLONE_VFORK` on
      `glibc >= 2.29`) with the safe-Rust true-`fork()` pattern (`Command::new("sh")` +
      `.env("PATH", ...)` hitting `std`'s `env_saw_path() && !program_is_path()`
      fallback + batched spawns).
    - **Section 3 (Mental Model):** Cover **both** forward `ETXTBSY` (`i_writecount > 0`)
      and reverse `ETXTBSY` / torn-binary overwrites (`MAP_DENYWRITE`,
      `i_writecount < 0`), and explain the two distinct kernel jobs of `/bin/cp -pf --`
      (breaking inode identity into clean `Inode B`) + `std::fs::rename` (zero-fd atomic
      directory-entry swap) vs. why `mv` cannot replace them.
    - **Section 4.1 & 4.4 (Primitives & Verification):** Walk through
      `try_create_temp_dir_in_base_dir`, `TempDir::try_new`, `TempDirChildPath`,
      `resolve_destination_parent_dir`, fallible `/bin/cp` spawn handling,
      pre-`chmod 0o755` on `staging_file`, and all 3 canaries plus the contention stress
      suite.
    - **Section 5 (Graveyard & Matrix):** Document "in-process temp write + `mv` /
      `fs::rename`" (empirically refuted by Canary #1) and "direct `/bin/cp -pf` onto
      `<dst>` without same-mount staging + `rename(2)`" (refuted by Canary #2 & Canary #3)
      alongside `flock(2)`, `F_SETLEASE`, retry loops, global mutex, and `#[serial]`.
- [x] Remove the `mktoc` TOC block, run `prettier --write` on
      `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`, and audit
      `git diff`.

### [x] Phase 5: Group Platform-Gated `#[cfg(...)]` Items into Inner Submodules

Motivated by cross-platform fleet testing (`/test-cross-platform` — all 3 hosts passed:
Linux `nazmul-mobile.local` in 33s, macOS `nazmul-mac.local` in 30s, and Windows
`nazmul-win.local` with 4,022 passed / 41 ignored in 2m57s), which flagged two
platform-gated unused-import warnings in `tui/src/core/script/exec_file.rs` (`TempDir` on
Windows and `BufRead`/`BufReader` on macOS).

- [x] Fix the two platform-gated unused-import warnings and refactor repeated item-level
      `#[cfg(...)]` attributes across `tui/src/core/script/` into private inner
      `#[cfg(...)] mod` submodules (barrel re-exporting via `pub use *;` to preserve flat
      caller paths where needed, and scoping imports to the narrowest platform module):
    - `tui/src/core/script/exec_file.rs`: grouped production Unix imports and helpers
      (`resolve_destination_parent_dir`, `try_copy_exec_file`, `try_write_exec_file`) into
      `#[cfg(unix)] mod unix_impl`, and grouped `mod tests` into cross-platform tests,
      `#[cfg(unix)] mod unix_tests`, and nested
      `#[cfg(target_os = "linux")] mod linux_tests`.
    - `tui/src/core/script/hermetic_exec_context/constants.rs`: collapsed 22 repeated
      `#[cfg(unix)]` / `#[cfg(windows)]` gates into `mod unix_constants` and
      `mod windows_constants` with `pub use *;`.
    - `tui/src/core/script/env_source/conformance_tests/test_data/mod.rs`: grouped
      `INPUT_*_SH` into `#[cfg(unix)] mod unix_inputs` and `INPUT_*_BAT` into
      `#[cfg(windows)] mod windows_inputs` with `pub use *;`, leaving shared
      cross-platform `EXPECTED_*` golden constants ungated.
    - `tui/src/core/script/env_source/conformance_tests/test_fixtures.rs`: grouped
      interleaved Unix/Windows fixture helpers and scoped imports into `mod unix_fixtures`
      and `mod windows_fixtures` with `pub use *;`.
    - `tui/src/core/script/env_source/parser.rs`: grouped the 3 `#[cfg(windows)]` unit
      tests into `#[cfg(windows)] mod windows_tests`.
    - `tui/src/core/script/command_impl/command_run.rs`: grouped the 3 Unix tests into
      `#[cfg(unix)] mod unix_tests` and the Windows `test_run` variant into
      `#[cfg(windows)] mod windows_tests`.
    - `tui/src/core/script/fs_path.rs`: moved `PermissionsExt` and all 6 Unix sequential
      test helpers into `#[cfg(unix)] mod unix_tests` behind a single
      `pub(in crate::core::script::fs_path::tests) fn run_all()` call.
    - Intentionally left untouched: `env_source/run_shell.rs` (already uses
      `#[cfg(all(test, unix))]` / `#[cfg(all(test, windows))]` submodules), plus files
      with only isolated or inline statement-level `#[cfg(...)]` branches (`args.rs`,
      `process_execution_outcome.rs`, `permissions.rs`, `temp_dir.rs`, `env_helpers.rs`,
      `context.rs`, and `package_manager.rs`, which also hardcodes subprocess filter
      strings).
- [x] Capture this convention in workspace agent skills:
    - `.agents/skills/organize-modules/SKILL.md`: added _Grouping Platform-Gated Items
      (Inner `#[cfg(...)] mod`)_ (why bare `#[cfg(...)] { ... }` fails at item scope,
      barrel re-export vs. `unix_impl` vs. nested `unix_tests` → `linux_tests`,
      non-transitive `use super::*;` glob scoping, and when to skip).
    - `.agents/skills/organize-tests/SKILL.md`: added section _9. Group Platform-Gated
      Unit Tests in Nested Submodules_ cross-referencing `organize-modules`, noting the
      single `run_all()` dispatcher pattern and hardcoded subprocess filter caveat.
- [x] Verify with `./check.fish --quick`, `rustfmt --edition 2024`, `git diff` audit, and
      zero-warning `cargo check -q --message-format=short --tests -p r3bl_tui` across
      Linux, macOS (`nazmul-mac.local`), and Windows (`nazmul-win.local`).

### [x] Phase 6: Validate Base Directory Paths (`TempDir::try_new` & `TempDirCreateSubdirError`)

Validate and anchor base directory inputs directly inside `TempDir`'s sole constructor
chokepoint
(`TempDir::try_new(maybe_base_dir: Option<&Path>) -> Result<Self, TempDirError>`) so
constructing a `TempDir` from an unvalidated or relative path is impossible and
`TempDir::drop` (`remove_dir_all`) is immune to later `try_cd` working-directory changes.

- [x] Add `pub struct TempDirBaseDirError { pub path: PathBuf }` and lexical base-dir
      validation (`try_validate_base_dir`) + `TempDir::try_new(Option<&Path>)`:
    - Lexically rejects empty `""`, any `Component::ParentDir` (`..`), and ambiguous
      Windows half-relative paths (`!is_absolute()` with `Component::Prefix` or
      `Component::RootDir`) before resolving an absolute `PathBuf` via
      `std::path::absolute`.
    - Requires the resolved base directory (whether `None` / `std::env::temp_dir()` or
      caller-supplied `Some(path)`) to already exist on disk (never creating missing
      ancestor directories).
- [x] Funnel both `try_create_temp_dir()` and
      `try_create_temp_dir_in_base_dir(arg_base_dir: impl AsRef<Path>)` directly into
      `TempDir::try_new` as the sole `TempDir` constructor chokepoint.
- [x] Upgrade `TempDirError` from a single-mode struct to a 2-variant
      `#[derive(Debug, thiserror::Error, miette::Diagnostic)]` enum
      (`InvalidBaseDir(TempDirBaseDirError)` with `#[error(transparent)]` /
      `#[diagnostic(transparent)]`, and
      `CreateDirFailed { path: PathBuf, #[source] src_err: std::io::Error }`) with
      `pub fn into_io_error(self) -> std::io::Error` (`CreateDirFailed` unwraps `src_err`;
      `InvalidBaseDir` maps to `io::ErrorKind::InvalidInput`), and name the
      `TempDir::try_create_subdir` error `TempDirCreateSubdirError` across `temp_dir.rs`,
      `tui/src/core/script/hermetic_exec_context/context.rs`, and
      `cmdr/src/self_upgrade/upgrade/perform_upgrade.rs`.
- [x] Wire `TempDirError::into_io_error` in `tui/src/core/script/exec_file.rs`, update
      `# Errors` rustdocs, and add Unix unit test assertions in `test_try_copy_exec_file`
      and `test_try_write_exec_file` verifying `"../escape.sh"` returns
      `io::ErrorKind::InvalidInput`.
- [x] Expand unit tests (`test_temp_dir_try_new_valid_and_invalid` and
      `test_try_create_temp_dir_in_base_dir_and_error_branches`) to cover empty `""`,
      `".."`, `"../escape"`, `/tmp/.../../escape`, Windows `"C:drive_rel"` / `r"\rooted"`,
      and relative `"."` absolute anchoring (`child.as_path().is_absolute()`), alongside
      missing-base (`ErrorKind::NotFound`) and blocking-file branches.
- [x] Document the _"Parse, Don't Validate at Input Boundaries"_ rule and transparent
      delegation (`TempDirCreateSubdirError`) in `design-philosophy` (`SKILL.md`,
      `patterns.md`) and `task/content_error_design_pattern_article.md`.

### [x] Phase 7: Workspace `TempDir` Adoption

Complete workspace adoption of `TempDir` and `TempDirChildPath` by dropping the
third-party `tempfile` dev-dependency from `build-infra`, replacing hardcoded `/tmp` test
paths in `cmdr`, cleaning up bypassed `.as_path().join(...)` / `fs_paths!` call sites in
`tui`, and hardening `self_upgrade` archive/sibling staging end-to-end.

- [x] **Migrate `build-infra` tests off `tempfile::TempDir` and drop `tempfile`:**
    - `build-infra/Cargo.toml`: remove `tempfile = "3.23"` from `[dev-dependencies]`
      (`r3bl_tui` is already a regular dependency); update `Cargo.lock`.
    - `build-infra/src/cargo_rustdoc_fmt/processor.rs`: replace `use tempfile::TempDir;`
      with `use r3bl_tui::try_create_temp_dir;` and update all 6 tests (`L241`, `L267`,
      `L297`, `L331`, `L360`, `L405`) to use `try_create_temp_dir()` + `try_join(...)`,
      passing `test_file.as_path()` to `FileProcessor::process_file(&self, path: &Path)`.
    - `build-infra/src/cargo_rustdoc_fmt/cli_arg.rs`: replace `use tempfile::TempDir;`
      with `try_create_temp_dir` in `test_cli_validate_lines` (`L474` to `L510`), using
      `temp_dir.to_path_buf()`, `temp_dir.try_join("notes.txt")` (`as_path_buf()`), and
      `temp_dir.try_join("valid.rs")` (`into_path_buf()`).
    - `build-infra/src/common/workspace_utils.rs`: replace `use tempfile::TempDir;` with
      `use r3bl_tui::try_create_temp_dir;` in `test_find_workspace_root_codepaths` (`L255`
      to `L300`), using `try_create_subdir(...)` and `try_join(...)` with `.as_path()` /
      `.as_path_buf()` for `try_find_workspace_root_from(&Path)` and assertions.
    - `build-infra/src/cargo_rustdoc_fmt/validation_tests/complete_file_tests.rs`: replace
      `use tempfile::TempDir;` with `use r3bl_tui::try_create_temp_dir;` in
      `test_file_processor_end_to_end_on_disk` (`L1189` to `L1198`), passing
      `&[test_file.as_path_buf()]` to `FileProcessor::process_files(&[PathBuf])`.
    - `build-infra/src/cargo_rustdoc_fmt/formatters/technical_term/technical_term_dictionary.rs`:
      import `r3bl_tui::try_create_temp_dir` in `mod tests` and update
      `test_try_from_seed_file_custom_file_and_error_branches` (`L187` to `L208`) to use
      `try_create_temp_dir()` + `try_join(...)`, passing `Some(path.as_path())` to
      `TechnicalTermDictionary::try_from_seed_file(Option<&Path>)`.
- [x] **Replace hardcoded `/tmp` test paths in `cmdr/src/edi/state.rs`:**
    - Update `test_read_file_content` (`L303` to `L317`) and
      `test_state_constructor_with_file` (`L320` to `L368`) to use
      `try_create_temp_dir().unwrap()` + `temp_dir.try_join("file.md").unwrap()`, passing
      `file_path.to_string_lossy()` (`&str`) to `read_file_into_storage` and
      `constructor::new`, and remove the manual `std::fs::remove_file` calls and unused
      `generate_friendly_random_id` test import (cross-platform Windows-safe and
      panic-safe RAII cleanup).
- [x] **Clean up bypassed `TempDir::try_join` call sites in `tui`:**
    - `tui/src/core/stack_alloc_types/into_existing.rs`: widen
      `pub fn try_write_str_to_file(path: impl AsRef<Path>, contents: &str) -> Result<(), InlineStringFileError>`
      (replacing `path: &PathBuf`; existing `cmdr` caller `proxy_machine_id.rs` keeps
      compiling unchanged), pass `&file_path` directly in
      `test_try_write_file_contents_success` (`L445`), and replace
      `temp_dir.as_path().join("non_existent_sub_dir").join("test_output.txt")` in
      `test_try_write_file_contents_invalid_path` (`L465` to `L468`) with
      `temp_dir.try_join("non_existent_sub_dir/test_output.txt").unwrap()`.
    - `tui/src/core/script/exec_file.rs`: replace `root.as_path().join(non_utf8_name)` in
      `test_try_copy_exec_file` (`L652`) with
      `root.try_join(&non_utf8_name).expect("valid child")`; in
      `test_subprocess_prevents_forward_etxtbsy_under_verified_fork_storm` (`L1010` to
      `L1027`), pass a cloned `TempDirChildPath`
      (`root.try_join("").expect("valid child")`) and `source_file.clone()` into worker
      threads and call `dir.try_join(...)` instead of `root.as_path().to_path_buf()` +
      `.join(...)`.
    - `tui/src/core/script/fs_path.rs`: update the `fs_paths_exist!` doctest (`L75` to
      `L83`) to build `path_1` and `path_2` with `temp_dir.try_join(...)` instead of
      `fs_paths![with_root: temp_dir => ...]`, and drop the unused `fs_paths` import from
      that doctest.
- [x] **Harden sibling binary staging in `cmdr/src/self_upgrade/upgrade/swap.rs`:**
    - Replace the ad-hoc `.{file_name}.upgrade.tmp` (`fs::copy`,
      `try_set_file_executable`, `fs::rename`) block in
      `binary_replacement::try_apply_extracted_binaries` (`L164` to `L174`) with a private
      helper
      `fn try_replace_sibling_binary(extracted_file: &TempDirChildPath, install_dir: &Path, file_name: &str) -> io::Result<()>`:
        - `#[cfg(unix)]`: delegate directly to
          `r3bl_tui::try_copy_exec_file(extracted_file, &install_dir.join(file_name))`
          (stages inside a same-mount `try_create_temp_dir_in_base_dir(install_dir)` via
          `/bin/cp -pf --` and publishes via atomic `fs::rename`, providing RAII cleanup
          and forward/reverse `ETXTBSY` immunity).
        - `#[cfg(not(unix))]`: create a same-mount `TempDir` via
          `try_create_temp_dir_in_base_dir(install_dir).map_err(TempDirError::into_io_error)?`,
          stage via `staging_dir.try_join(file_name)` + `fs::copy`, and publish via
          `fs::rename` with `fs::copy` fallback so `TempDir::drop` always cleans up staged
          files on failure or panic.
    - Remove the now-unused `archive::UPGRADE_TMP_SUFFIX` constant in
      `cmdr/src/self_upgrade/constants.rs` (`L198`).
- [x] **Preserve `TempDirChildPath` across `perform_upgrade` -> `download` / `swap`:**
    - `cmdr/src/self_upgrade/upgrade/download.rs`: tighten parameter types from `&Path` to
      `&TempDirChildPath` on:
        - `pub async fn try_download_and_verify_archive(..., archive_path: &TempDirChildPath, maybe_spinner: Option<&Spinner>) -> Result<(), UpgradeError>`
        - `sha256_checksum::try_verify_file_sha256(file_path: &TempDirChildPath, expected: Sha256Digest) -> Result<(), UpgradeError>`
        - `archive_stream::try_stream_archive_to_disk(..., archive_path: &TempDirChildPath, ...) -> Result<(), UpgradeError>`
        - Update unit tests in `download.rs` (`L240`, `L248`, `L261`) to pass `&file_path`
          / `&nonexistent` directly (removing `.as_path()`).
    - `cmdr/src/self_upgrade/upgrade/swap.rs`: tighten signatures to preserve
      `TempDirChildPath` end-to-end:
        - `pub fn try_extract_and_apply_archive(archive_path: &TempDirChildPath, extract_dir: &TempDirChildPath) -> Result<(), UpgradeError>`
        - `archive_extraction::try_extract_archive_files(archive_path: &TempDirChildPath, extract_dir: &TempDirChildPath) -> Result<Vec<TempDirChildPath>, UpgradeError>`
          (use
          `extract_dir.try_join(base_name).map_err(UpgradeError::InvalidTempDirPath)?`
          instead of raw `extract_dir.join(base_name)`).
        - `binary_replacement::try_apply_extracted_binaries(extracted_files: &[TempDirChildPath]) -> Result<(), UpgradeError>`
        - Update unit tests in `swap.rs` (`L214` to `L221`, `L268` to `L275`) to pass
          `&archive_path` and `&extract_dir` directly.
    - `cmdr/src/self_upgrade/upgrade/perform_upgrade.rs`: pass `&archive_path` and
      `&extract_dir` directly (dropping `.as_path()` at `L297` and `L305`), and create
      `extract_dir` via `temp_dir.try_create_subdir(archive::EXTRACTED_DIR_NAME)` mapping
      `TempDirCreateSubdirError::InvalidChildPath` to `UpgradeError::InvalidTempDirPath`
      and `TempDirCreateSubdirError::CreateDir` to `UpgradeError::TempDirCreateFailed`.
- [x] **Verify Phase 7:**
    - Run `./check.fish --fmt`, Windows metadata check
      (`cargo rustc -p r3bl-cmdr --lib --target x86_64-pc-windows-gnu -- --emit=metadata`),
      `./check.fish --full` (typecheck, build, clippy, formatting, tests, doctests, doc
      build, windows build, star-history, lychee), and `git diff` audit.
    - Verify `build-infra` no longer pulls `tempfile` directly.

### [x] Phase 8: Flat `TempDir` Error Hierarchy & Folder Module Split

Eliminate unreachable nested error variants (`TempDirCreateSubdirError` wrapping the
2-variant `TempDirError` enum), fix the misleading `CreateDirFailed` message on
`std::path::absolute` failures, flatten the outlier `pub mod temp_dir_errors`
sub-namespace into standard barrel re-exports, drop the unused intermediate
`TempDirBaseDir` wrapper in favor of a single `TempDir::try_new(Option<&Path>)`
chokepoint, and split the 1,085-line `temp_dir.rs` monolith into a focused
`tui/src/core/script/temp_dir/` folder module.

- [x] **Split `tui/src/core/script/temp_dir.rs` into `tui/src/core/script/temp_dir/`:**
    - `mod.rs`: Coordinator attaching `#[macro_use] mod temp_dir_public_api;` (preserving
      upward `#[macro_use] mod temp_dir;` propagation in `tui/src/core/script/mod.rs`) and
      private submodules (`child_path`, `errors`, `temp_dir_struct`), with flat
      `pub use *;` barrel re-exports.
    - `temp_dir_public_api.rs`: Top-level entry points (`try_create_temp_dir`,
      `try_create_temp_dir_in_base_dir` as 1-line delegations to `TempDir::try_new`),
      `try_create_temp_dir_and_cd!` macro, and co-located `mod tests`.
    - `temp_dir_struct.rs`: `TempDir` RAII guard + `Drop`, `Display`, and `AsRef` impls,
      single validated `TempDir::try_new(Option<&Path>) -> Result<Self, TempDirError>`
      chokepoint, co-located `try_validate_base_dir`, `TempDir::try_create_subdir`
      wrapping `TempDirIoError` directly in `TempDirCreateSubdirError::Io`, and co-located
      `mod tests`.
    - `child_path.rs`: `TempDirChildPath` + co-located lexical child-path validation
      (`TempDirChildPathError`) and co-located `mod tests`.
    - `errors.rs`: **2 flat `#[error(transparent)]` / `#[diagnostic(transparent)]` union
      enums** (`TempDirError` with `InvalidBaseDir` | `Io` + `into_io_error`, and
      `TempDirCreateSubdirError` with `InvalidChildPath` | `Io`) and **3 atomic 1-mode
      leaf structs** (`TempDirBaseDirError`, `TempDirChildPathError`, `TempDirIoError`)
      with co-located `mod tests`.
- [x] **Flatten downstream error imports & clean up `perform_upgrade.rs`:**
    - Replace `temp_dir_errors::*` imports with flat `crate::*` / `r3bl_tui::*` error
      imports across `tui/src/core/script/exec_file.rs`,
      `tui/src/core/script/hermetic_exec_context/context.rs`,
      `cmdr/src/self_upgrade/upgrade/swap.rs`, and
      `cmdr/src/self_upgrade/upgrade/perform_upgrade.rs`.
    - In `cmdr/src/self_upgrade/upgrade/perform_upgrade.rs`, replace the manual 2-arm
      `TempDirCreateSubdirError` destructuring match with transparent delegation on
      `UpgradeError` (matching `HermeticExecContextError::CreateSubdir`).
- [x] **Sync skills & companion articles:**
    - Update `TempDirCreateSubdirError` / `TempDirIoError` / `temp_dir/` references in
      `.agents/skills/design-philosophy/SKILL.md`,
      `.agents/skills/design-philosophy/patterns.md`, and
      `task/content_error_design_pattern_article.md`.
- [x] **Verify Phase 8:**
    - Run `./check.fish --quick` and targeted `temp_dir` / `exec_file` / `self_upgrade`
      unit tests, plus `git diff` audit.

### [x] Phase 9: Split `TempDir::try_new` / `try_new_in` & Delete `temp_dir_public_api.rs`

Eliminate redundant free-function constructor wrappers (`try_create_temp_dir`,
`try_create_temp_dir_in_base_dir`) and the `try_create_temp_dir_and_cd!` macro (zero
production callers; only 5 `tui/src/core/script/git/` test sites), split
`TempDir::try_new(Option<&Path>)` into ergonomic type-centric constructors
`TempDir::try_new()` and `TempDir::try_new_in(impl AsRef<Path>)` backed by a single
private chokepoint `try_new_impl(Option<&Path>)`, remove `temp_dir_public_api.rs` and its
`#[macro_use]` propagation, and preserve all rustdocs and unique test coverage.

- [x] **Split `TempDir` constructors & preserve rustdocs/tests in
      `tui/src/core/script/temp_dir/`:**
    - `temp_dir_struct.rs`:
        - Replace `pub fn try_new(maybe_base_dir_path: Option<&Path>)` with
          `pub fn try_new() -> Result<Self, TempDirError>` and
          `pub fn try_new_in(arg_base_dir_path: impl AsRef<Path>) -> Result<Self, TempDirError>`,
          both delegating to private
          `fn try_new_impl(maybe_base_dir_path: Option<&Path>) -> Result<Self, TempDirError>`.
        - **Preserve rustdocs verbatim-in-spirit (zero loss):**
            - Migrate rustdocs from `temp_dir_public_api.rs:6-19` (`try_create_temp_dir`)
              onto `TempDir::try_new()` (OS `std::env::temp_dir()`, `# Returns` RAII drop
              guard with `[RAII]` link, lexical validation + `std::path::absolute()` +
              atomic `create_dir()`, and `# Errors`).
            - Migrate rustdocs from `temp_dir_public_api.rs:21-48`
              (`try_create_temp_dir_in_base_dir`) onto `TempDir::try_new_in()` (direct
              placement inside `arg_base_dir_path`, lexical validation +
              `std::path::absolute()` anchoring, `Drop` safety across CWD changes,
              contrast vs `Self::try_new()`, never creates missing ancestors, same-mount
              guarantee preventing `EXDEV` for atomic `std::fs::rename()`, cross-reference
              to `try_copy_exec_file()` and `exec_file` stress tests, `# Errors`, and all
              reference-style intra-doc links).
            - Update `TempDir` struct-level rustdocs to reference `Self::try_new()` and
              `Self::try_new_in()` and drop deleted free-function/macro links.
        - **Preserve unique test coverage from `temp_dir_public_api.rs:97-296`:**
            - Move isolated-process CWD anchoring test (`generate_isolated_process_test!`)
              covering Unix deleted-CWD `TempDir::try_new_in(".")` → `TempDirError::Io`
              (`NotFound`) and relative `"."` anchoring surviving `try_cd` + `Drop`.
            - Move `try_new_in` child-only drop test (dropping child leaves parent intact)
              and regular-file-as-`base_dir` `TempDirError::Io` test.
            - Tighten `mod tests` and `#[cfg(windows)] fn wait_for_deletion` to private.
    - `errors.rs`: Update `TempDirError` and `TempDirBaseDirError` doc links to
      `TempDir::try_new()` and `TempDir::try_new_in()`.
    - `child_path.rs`: Replace `try_create_temp_dir()` in `mod tests` with
      `TempDir::try_new()`.
    - `temp_dir/mod.rs`: Remove `#[macro_use] mod temp_dir_public_api;` and
      `pub use temp_dir_public_api::*;`.
    - `script/mod.rs`: Move `mod temp_dir;` out of the upward `#[macro_use]` propagation
      block into the regular `// Attach.` block.
    - Delete `tui/src/core/script/temp_dir/temp_dir_public_api.rs`.
- [x] **Migrate `tui` callers & rustdoc links (18 files):**
    - Replace the 5 `try_create_temp_dir_and_cd!` test sites across
      `tui/src/core/script/git/` (`git_test_fixtures.rs`, `status_ops.rs`, `file_ops.rs`,
      `branch_ops.rs`) with explicit `TempDir::try_new()?`, optional
      `.try_create_subdir(...)?`, and `try_cd(&...)?`.
    - Migrate production callers, doctests, and rustdoc links in `exec_file.rs`
      (`TempDir::try_new_in` + `TempDir::try_new`), `hermetic_exec_context/context.rs`
      (`TempDir::try_new` + replace `try_create_temp_dir_and_cd!` link with `try_cd()`),
      `friendly_random_id.rs` (doc links), and `fs_path.rs` (`fs_paths_exist!` doctest +
      tests).
    - Migrate remaining `tui` unit/conformance tests (`rolling_file_appender_impl.rs`,
      `tracing_init.rs`, `download.rs`, `permissions.rs`, `env_source/run_shell.rs`,
      `env_source/conformance_tests/test_fixtures.rs`, `test_subshell_unix.rs`,
      `test_subshell_windows.rs`, `into_existing.rs`, `kv.rs`).
- [x] **Migrate `cmdr` & `build-infra` callers & rustdoc links (22 files):**
    - Migrate `cmdr` production, unit tests, and rustdoc links (`upgrade/swap.rs` using
      `TempDir::try_new_in`, `upgrade/perform_upgrade.rs`, `upgrade/download.rs`,
      `check/remote_version_check_gate.rs`, `config/upgrade_config.rs`,
      `upgrade_journey/typestates/checking.rs`, `edi/state.rs`).
    - Migrate all 10 `cmdr/src/self_upgrade/upgrade_journey/integration_tests/` files
      (including `//!` doc link in `self_replace_happy_paths.rs`).
    - Migrate all 5 `build-infra` test files (`workspace_utils.rs`, `processor.rs`,
      `cli_arg.rs`, `complete_file_tests.rs`, `technical_term_dictionary.rs`).
- [x] **Sync skills & companion docs:**
    - Update `~/.gemini/antigravity-cli/skills/design-philosophy/SKILL.md` (Tier 2 global
      skill: replace `TempDir::try_new(maybe_base_dir: Option<&Path>)` /
      `try_create_temp_dir_in_base_dir` example with `TempDir::try_new()` /
      `TempDir::try_new_in(...)` delegating to private `try_new_impl(Option<&Path>)`).
    - Update `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`
      references from `try_create_temp_dir*` to `TempDir::try_new()` /
      `TempDir::try_new_in(...)`.
- [x] **Verify Phase 9:**
    - Confirm `rg` shows zero remaining references to `try_create_temp_dir`,
      `try_create_temp_dir_in_base_dir`, `try_create_temp_dir_and_cd`, or
      `temp_dir_public_api` outside historical `CHANGELOG.md` / `task/done/`.
    - Run `./check.fish --quick`, `./check.fish --quick-doc` (verify zero broken intra-doc
      links after rustdoc migration), and targeted `temp_dir` / `git` / `exec_file` tests,
      plus `git diff` audit.

### [x] Phase 10: Inline Single-Purpose `TempDirBaseDirError` & `TempDirIoError` Variants

Remove the two wrapper structs that are never returned standalone by any public API
(`TempDirBaseDirError` and `TempDirIoError`), keeping `TempDirChildPathError` as the sole
standalone leaf struct (returned directly by `TempDir::try_join()`,
`TempDirChildPath::try_new()`, and `TempDirChildPath::try_join()`, and reused across
`TempDirCreateSubdirError`, `HermeticExecContextError`, and `UpgradeError`).

- [x] **`tui/src/core/script/temp_dir/`:**
    - `errors.rs`:
        - Delete `pub struct TempDirBaseDirError` and `pub struct TempDirIoError`.
        - On `TempDirError`:
            - Replace `InvalidBaseDir` with direct tuple variant `InvalidBaseDir(PathBuf)`
              and `#[error("base_dir must be non-empty and not contain parent ('..') components: {}", .0.display())]`
              (dropping `#[error(transparent)]` / `#[diagnostic(transparent)]`).
            - Replace `Io` with inline struct variant
              `Io { path: PathBuf, #[source] src_err: std::io::Error }` and
              `#[error("Failed to resolve or create temporary directory '{}'", path.display())]`.
            - Update `TempDirError::into_io_error` to match
              `err @ Self::InvalidBaseDir(_) => std::io::Error::new(std::io::ErrorKind::InvalidInput, err)`
              and `Self::Io { src_err, .. } => src_err`.
        - On `TempDirCreateSubdirError`:
            - Keep `InvalidChildPath(TempDirChildPathError)` with `#[error(transparent)]`
              and `#[diagnostic(transparent)]`.
            - Replace `Io` with inline struct variant
              `Io { path: PathBuf, #[source] src_err: std::io::Error }` and exact message
              `#[error("Failed to create subdirectory '{}'", path.display())]`.
        - Update `mod tests` in `errors.rs`.
    - `validate.rs`:
        - Change private `try_validate_base_dir` to return
          `Result<Cow<'_, Path>, PathBuf>`, update its `# Errors` rustdoc, and update
          `mod tests`.
    - `temp_dir_struct.rs`:
        - Remove the `TempDirIoError` import and the test-only `TempDirBaseDirError`
          import.
        - Construct inline `TempDirError::Io { path, src_err }` in `try_new_impl` and
          `TempDirCreateSubdirError::Io { path, src_err }` in `try_create_subdir`.
        - Simplify test pattern matches (`TempDirError::InvalidBaseDir(ref path)`,
          `TempDirError::Io { ref src_err, .. }`,
          `TempDirCreateSubdirError::Io { ref path, .. }`).
- [x] **Sync skills & companion docs:**
    - Update `~/.gemini/antigravity-cli/skills/design-philosophy/SKILL.md` and
      `~/.gemini/antigravity-cli/skills/design-philosophy/patterns.md` (Tier 2 global
      skill: drop `TempDirBaseDirError` / `TempDirIoError` examples, document that
      standalone leaf structs are only extracted when returned standalone by a public API
      like `TempDirChildPathError`, while enum-only variants stay inline; remind user to
      run `agent-backup` / `agent-restore`).
    - Update `task/content_error_design_pattern_article.md` Subsection 4.2 to match the
      simplified `TempDirError` / `TempDirCreateSubdirError` / `TempDirChildPathError`
      design.
- [x] **Verify Phase 10:**
    - Confirm `rg` shows zero remaining references to `TempDirBaseDirError` or
      `TempDirIoError` across Rust sources, skills, and companion articles (outside
      historical phase notes).
    - Run `./check.fish --quick`, `./check.fish --quick-doc`, targeted `temp_dir` unit
      tests, and `git diff` audit.

---

## Mandatory Manual Review

Verify every file modified across Phases 1 through 10 before moving this task file to
`task/done/`:

- [ ] **Core primitives (`tui/src/core/misc/`, `tui/src/core/script/`, &
      `tui/src/core/stack_alloc_types/`):**
    - [x] `tui/src/core/misc/friendly_random_id.rs`
    - [x] `tui/src/core/script/temp_dir/mod.rs`
    - [x] `tui/src/core/script/temp_dir/temp_dir_public_api.rs` _(deleted)_
    - [x] `tui/src/core/script/temp_dir/temp_dir_struct.rs`
    - [ ] `tui/src/core/script/temp_dir/child_path.rs`
    - [ ] `tui/src/core/script/temp_dir/errors.rs`
    - [ ] `tui/src/core/script/temp_dir/validate.rs`
    - [ ] `tui/src/core/script/exec_file.rs`
    - [ ] `tui/src/core/script/mod.rs`
    - [ ] `tui/src/core/script/crates_api.rs`
    - [ ] `tui/src/core/script/github_api.rs`
    - [ ] `tui/src/core/script/permissions.rs`
    - [ ] `tui/src/core/stack_alloc_types/into_existing.rs`
- [ ] **Downstream callers & integration tests (`tui/` & `cmdr/`):**
    - [ ] `tui/src/core/script/hermetic_exec_context/context.rs`
    - [ ] `tui/src/core/script/git/git_test_fixtures.rs`
    - [ ] `tui/src/core/script/git/status_ops.rs`
    - [ ] `tui/src/core/script/git/file_ops.rs`
    - [ ] `tui/src/core/script/git/branch_ops.rs`
    - [ ] `tui/src/core/log/rolling_file_appender_impl.rs`
    - [ ] `tui/src/core/log/tracing_init.rs`
    - [ ] `tui/src/core/script/download.rs`
    - [ ] `tui/src/core/script/env_source/run_shell.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/tests/test_subshell_unix.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/tests/test_subshell_windows.rs`
    - [ ] `tui/src/core/storage/kv.rs`
    - [ ] `cmdr/src/edi/state.rs`
    - [ ] `cmdr/src/self_upgrade/constants.rs`
    - [ ] `cmdr/src/self_upgrade/check/remote_version_check_gate.rs`
    - [ ] `cmdr/src/self_upgrade/config/upgrade_config.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade/download.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade/swap.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade/perform_upgrade.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/typestates/checking.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/deferred_upgrade_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/immediate_upgrade_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/immediate_upgrade_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_happy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/install_via_rustup_unhappy_paths.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/start_latch_and_disabled.rs`
    - [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/test_fixtures/mock_toolchain.rs`
- [ ] **Build-infra `tempfile` migration (`build-infra/` & workspace lockfile):**
    - [ ] `build-infra/Cargo.toml`
    - [ ] `Cargo.lock`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/processor.rs`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/cli_arg.rs`
    - [ ] `build-infra/src/common/workspace_utils.rs`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/validation_tests/complete_file_tests.rs`
    - [ ] `build-infra/src/cargo_rustdoc_fmt/formatters/technical_term/technical_term_dictionary.rs`
- [ ] **Platform-gated inner submodule cleanup (`tui/src/core/script/`):**
    - [ ] `tui/src/core/script/hermetic_exec_context/constants.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/test_data/mod.rs`
    - [ ] `tui/src/core/script/env_source/conformance_tests/test_fixtures.rs`
    - [ ] `tui/src/core/script/env_source/parser.rs`
    - [ ] `tui/src/core/script/command_impl/command_run.rs`
    - [ ] `tui/src/core/script/fs_path.rs`
- [ ] **Skills & documentation (`~/.gemini/antigravity-cli/skills/` & `task/`):**
    - [ ] `~/.gemini/antigravity-cli/skills/design-philosophy/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/design-philosophy/patterns.md`
    - [ ] `~/.gemini/antigravity-cli/skills/organize-modules/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/organize-tests/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/write-documentation/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/check-code-quality/SKILL.md`
    - [ ] `~/.gemini/antigravity-cli/skills/code-review/SKILL.md`
    - [ ] `task/content_error_design_pattern_article.md`
    - [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`
    - [ ] `task/task_harden_exec_file_etxtbsy.md`
