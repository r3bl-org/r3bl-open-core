Task: Harden `exec_file.rs` Against `ETXTBSY` & Concurrent Load Races

## Overview

Extracted from Phase 16 of
[`task_fix_cross_platform_windows_tests.md`](task_fix_cross_platform_windows_tests.md) and
paired with
[`content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`](content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md).

Eliminate Unix `ETXTBSY` (`ErrorKind::ExecutableFileBusy`) and concurrent executable
staging/overwrite races under multi-threaded load (both `cargo test` and production
callers) in `tui/src/core/script/exec_file.rs` (`try_copy_exec_file` and
`try_write_exec_file`), backed by collision-free UUID-v4 temporary directories
(`friendly_random_id.rs`, `temp_dir.rs`) and a self-verifying canary + adversarial stress
test suite that **empirically proves** the kernel races are triggered before proving our
helpers survive them.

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
3. **Minor preallocation bug (`friendly_random_id.rs`):**
    - `generate_friendly_random_id()` (the non-UUID variant) has a copy-pasted
      `+ 3 + 36 + 3` capacity reservation instead of `+ 3 + 2` (`3` digits + `2` dashes).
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
    - On the same mount (for example, `/tmp` -> `/tmp`, or `<sibling_tmp>` -> `<dst>`),
      `/bin/mv` simply invokes `rename(2)`, moving **that exact same poisoned `Inode A`**
      onto `<dst>`. Spawning `<dst>` immediately afterward checks `Inode A`'s
      `i_writecount` and fails with `ETXTBSY`.
    - `/bin/cp -pf -- <src_or_staging> <sibling_tmp>` is what **breaks inode identity**:
      single-threaded `/bin/cp` opens `<src_or_staging>` `O_RDONLY` and creates a
      **brand-new `Inode B`** at `<sibling_tmp>` that the parent never opened for writing,
      guaranteeing `Inode B`'s `i_writecount == 0` when `/bin/cp` exits. (And for
      `try_copy_exec_file`, `source_file_path` must remain intact anyway, so copying is
      mandatory.)
2. **Why `std::fs::rename(&sibling_tmp, &dst)` beats spawning `/bin/mv` after `/bin/cp`:**
    - Once `/bin/cp` exits, `<sibling_tmp>` (`Inode B`, `i_writecount == 0`) is already on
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

- **`tui/src/core/misc/friendly_random_id.rs` & `tui/src/core/script/temp_dir.rs`:**
    - `pub fn generate_friendly_strongly_random_id() -> InlineString` appends a v4 UUID
      (`{pet}-{fruit}-{number:03}-{uuid}`) with exact
      `pet.len() + fruit.len() + 3 + 36 + 3` capacity; restore
      `generate_friendly_random_id()`'s capacity to `pet.len() + fruit.len() + 3 + 2`.
    - `try_create_temp_dir()` uses `generate_friendly_strongly_random_id()` + atomic
      `std::fs::create_dir` so concurrent staging directories never collide.
- **`tui/src/core/script/exec_file.rs`** (attached and barrel-exported via
  `tui/src/core/script/mod.rs`):
    - **Private RAII cleanup guard (`#[cfg(unix)]`):**
        ```rust
        struct SiblingTempFileGuard {
            path: PathBuf,
            armed: bool,
        }
        ```
        Removes `self.path` on `Drop` when `self.armed` is `true` so failed `/bin/cp` or
        `fs::rename` calls never leak `.tmp` files; disarmed (`guard.armed = false`) after
        `fs::rename` succeeds.
    - **`pub fn try_copy_exec_file(source_file_path: impl AsRef<Path>, destination_file_path: impl AsRef<Path>) -> io::Result<()>`:**
        - On Unix (`#[cfg(unix)]`):
            1. Reject existing destination directories upfront via
               `destination_file_path.is_dir()` (`stat(2)`, opening zero fds) with
               `io::ErrorKind::IsADirectory`. Validate `destination_file_path.file_name()`
               (returning `io::ErrorKind::InvalidInput` if missing, e.g. `""`), and
               resolve `parent_dir` (normalizing empty `""` parent on bare relative paths
               like `"foo.sh"` to `Path::new(".")`).
            2. Construct a collision-free sibling staging path on the **same mount**
               inside `parent_dir`:
               `.{file_name}.{generate_friendly_strongly_random_id()}.tmp`, wrapped in
               `SiblingTempFileGuard`.
            3. Run `/bin/cp -pf -- <source_file_path> <sibling_tmp>` in a single-threaded
               subprocess, propagating spawn failures via
               `.map_err(|err| io::Error::new(err.kind(), format!("failed to spawn `/bin/cp`: {err}")))?`
               instead of panicking (removing `# Panics` from rustdocs).
            4. Once `.output()` returns (`inode->i_writecount == 0` on `<sibling_tmp>`,
               full payload and `-p` executable permissions persisted), atomically replace
               `destination_file_path` via
               `std::fs::rename(&guard.path, destination_file_path)?`, then disarm
               `guard`.
        - On Windows (`#[cfg(not(unix))]`): delegate directly to `std::fs::copy`.
    - **`pub fn try_write_exec_file(destination_file_path: impl AsRef<Path>, content_bytes: impl AsRef<[u8]>) -> io::Result<()>`:**
        - On Unix (`#[cfg(unix)]`):
            1. Create an exclusive RAII `TempDir` via `try_create_temp_dir()`, write
               `content_bytes` via `std::fs::write(&staging_file, content_bytes)` to an
               unexecuted staging inode, and pre-apply `0o755` executable mode bits via
               `std::fs::set_permissions(&staging_file, Permissions::from_mode(0o755))?`
               (`chmod(2)`, opening zero fds).
            2. Delegate to `try_copy_exec_file(&staging_file, destination_file_path)` so
               `/bin/cp -pf` preserves `0o755` onto `<sibling_tmp>` and `fs::rename`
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
          parent-poisoned inode (`Inode A`), how `/bin/cp` into `<sibling_tmp>` mints a
          clean `Inode B` (`i_writecount == 0`), and why in-process `std::fs::rename`
          swaps the directory entry with zero fds, `EISDIR` safety, and no second
          subprocess.
        - Replace `# Panics` sections with fallible `# Errors` documentation.
    - **Self-verifying canary & adversarial load test suite (`#[cfg(test)] mod tests` in
      `exec_file.rs`):**
        1. **Unit & overwrite hygiene (`test_try_copy_exec_file`,
           `test_try_write_exec_file`):** Verify immediate `0o755` permissions on Unix for
           both helpers, execution output, overwriting an existing executable, error
           branches (missing source, missing parent dir, `ErrorKind::IsADirectory`), and
           **zero leftover `.tmp` sibling files** on both success and error paths.
        2. **Shared true-`fork()` storm fixture (`ForkStorm`, `#[cfg(unix)]`, zero
           `unsafe`):** Spawns bare `"sh"` (`-c ":"`) with `.env("PATH", &storm_path)`
           (where `storm_path` prepends 16 dummy directories inside the storm `TempDir`
           before `/usr/bin:/bin`). In Rust's `std`,
           `env_saw_path() && !program_is_path()` bypasses `posix_spawnp` (`CLONE_VFORK`)
           and forces **true `fork()`**, while the 16 prefix directories stretch the
           child's post-`fork()` / pre-`O_CLOEXEC` `execve` search window; each of `8`
           storm threads maintains a FIFO batch of `4` in-flight `.spawn()`ed children so
           up to `32` forked children overlap inside `[fork() .. execve()]` simultaneously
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
           leftover `.tmp` files**.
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
           `EACCES`**, **0 `ENOEXEC` / torn outputs**, and **0 leftover `.tmp` files**.

---

## Implementation Plan

### Phase 1: Baseline Subprocess Wiring

- [x] Add `generate_friendly_strongly_random_id` (`friendly_random_id.rs`) and switch
      `try_create_temp_dir` to atomic `std::fs::create_dir` (`temp_dir.rs`).
- [x] Create `tui/src/core/script/exec_file.rs` unifying `try_copy_exec_file` and
      `try_write_exec_file` onto `/bin/cp -pf --` with `is_dir()` guards, attach via
      `tui/src/core/script/mod.rs`, clean up `crates_api.rs`, `github_api.rs`, and
      `permissions.rs`, and wire `HermeticExecContext::try_write_exec_file` plus
      `self_replace_{happy,unhappy}_paths.rs`.

### Phase 2: Atomic Sibling Staging

- [x] Add `SiblingTempFileGuard` + same-mount sibling temp staging
      (`.{file_name}.{random_id}.tmp`) + atomic `std::fs::rename` to `try_copy_exec_file`
      on Unix, and replace the `/bin/cp` spawn `panic!` with fallible `io::Result`
      propagation (`tui/src/core/script/exec_file.rs`).
- [x] Pre-apply `0o755` permissions on `staging_file` inside `try_write_exec_file` before
      delegating to `try_copy_exec_file` so `destination_file_path` never lands on disk
      without `+x` (`tui/src/core/script/exec_file.rs`).
- [x] Update module-level `//!` and function `///` rustdocs in `exec_file.rs` (including
      the full justification for `/bin/cp` + `std::fs::rename` over `mv` and forward vs.
      reverse `ETXTBSY`) and restore `pet.len() + fruit.len() + 3 + 2` capacity on
      `generate_friendly_random_id()` (`tui/src/core/misc/friendly_random_id.rs`).
- [x] Run `./check.fish --quick` and audit `git diff`.
- [ ] **Mandatory manual review (Phase 2):**
    - [ ] `tui/src/core/script/exec_file.rs`
    - [ ] `tui/src/core/misc/friendly_random_id.rs`

### Phase 3: Canary & Contention Tests

- [x] Build the shared true-`fork()` `ForkStorm` fixture (`env("PATH", ...)`, bare `"sh"`,
      and batched in-flight children) in `tui/src/core/script/exec_file.rs`.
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
      `.tmp` cleanup assertions across unit and stress tests.
- [x] Verify with `./check.fish --quick`, targeted test & soak runs of `exec_file`,
      `friendly_random_id`, `hermetic_exec_context`, and `self_replace`, `cargo clippy`,
      `cargo fmt`, `cargo rustdoc-fmt`, and `./check.fish --quick-doc`, then audit
      `git diff`.
- [ ] **Mandatory manual review (Phase 3):**
    - [ ] `tui/src/core/script/exec_file.rs`

### Phase 4: Rewrite Companion Tutorial

- [x] Rewrite Sections 2, 3, 4.1, 4.4, 5, and the Phase 4 video outline in
      `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md` to match our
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
    - **Section 4.1 & 4.4 (Primitives & Verification):** Update code walkthroughs for
      `SiblingTempFileGuard`, fallible `/bin/cp` spawn handling, pre-`chmod 0o755` on
      `staging_file`, and the dual-canary + contention test suite.
    - **Section 5 (Graveyard & Matrix):** Add "in-process temp write + `mv` /
      `fs::rename`" (empirically refuted by Canary #1) and "direct `/bin/cp -pf` onto
      `<dst>` without sibling staging + `rename(2)`" (refuted by Canary #2 / live-ELF
      overwrite) alongside `flock(2)`, `F_SETLEASE`, retry loops, global mutex, and
      `#[serial]`.
- [x] Remove the `mktoc` TOC block, run `prettier --write` on
      `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`, and audit
      `git diff`.
- [ ] **Mandatory manual review (Phase 4):**
    - [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md`

---

### Mandatory Manual Review

Verify every file modified across Phases 1 through 4 before moving this task file to
`task/done/`:

- [ ] `tui/src/core/misc/friendly_random_id.rs` _(added
      `generate_friendly_strongly_random_id` with UUID v4 & exact inline capacities)_
- [ ] `tui/src/core/script/temp_dir.rs` _(switched `try_create_temp_dir` to
      `generate_friendly_strongly_random_id` + atomic `fs::create_dir`)_
- [ ] `tui/src/core/script/exec_file.rs` _(new: subprocess-isolated `/bin/cp -pf --` copy
      & staged write helpers with same-mount sibling temp staging + atomic `fs::rename`,
      fallible spawn error propagation, module-level `//!` docs justifying `/bin/cp` +
      `fs::rename` over `mv`, & canary-verified forward/reverse `ETXTBSY` + same-path
      contention stress tests)_
- [ ] `tui/src/core/script/mod.rs` _(attach & barrel-export `exec_file`, remove
      `#![allow(clippy::literal_string_with_formatting_args)]`)_
- [ ] `tui/src/core/script/crates_api.rs` _(switch `{crate_name}` placeholder to
      `[[crate_name]]` after removing the module-wide clippy allow)_
- [ ] `tui/src/core/script/github_api.rs` _(switch `{org}`/`{repo}` placeholders to
      `[[org]]`/`[[repo]]` after removing the module-wide clippy allow)_
- [ ] `tui/src/core/script/permissions.rs` _(trimmed to `try_set_file_executable` &
      `FilePermissionsError`)_
- [ ] `tui/src/core/script/hermetic_exec_context/context.rs`
- [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_happy_paths.rs`
- [ ] `cmdr/src/self_upgrade/upgrade_journey/integration_tests/self_replace_unhappy_paths.rs`
- [ ] `task/content_etxtbsy_subprocess_and_replace_self_in_self_upgrade.md` _(rewritten
      for atomic sibling staging + `rename(2)`, `/bin/cp` vs. `mv` rationale, &
      canary-verified stress suite)_
