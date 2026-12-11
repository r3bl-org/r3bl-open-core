// Copyright (c) 2024-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Executable file copying and writing hardened against Unix [`ETXTBSY`]
//! ([`ErrorKind::ExecutableFileBusy`]) and live-overwrite races using single-threaded
//! subprocess isolation plus atomic same-mount sibling staging.
//!
//! This module provides [`try_copy_exec_file`] and [`try_write_exec_file`]. On Unix, both
//! functions delegate destination inode creation to a short-lived, single-threaded
//! `/bin/cp` child subprocess targeting a collision-free sibling temporary file on the
//! same mount, then atomically publish the destination via [`fs::rename`]. Callers can
//! immediately spawn or concurrently overwrite executables with zero `unsafe`, zero
//! sleeps, and zero retry loops.
//!
//! # Why Our Codebase Hits This
//!
//! On Linux, any multi-threaded process that creates, overwrites, or copies an executable
//! file and spawns it under concurrent load can hit [`ETXTBSY`] (`"Text file busy"`) or
//! torn-file failures. Under `cargo test`, many tests run concurrently as threads inside
//! a single OS process, and our codebase hits these races in two places:
//!
//! 1. **Testing [`self_replace`] in isolation:**
//!    - Test code in `r3bl-cmdr`'s `self_upgrade` module exercises in-place binary
//!      replacement. Because [`self_replace`] overwrites the currently running binary on
//!      disk, the test cannot let it clobber `cargo test`'s own test runner inside
//!      `target/debug/deps/`. Instead, the coordinator copies `env::current_exe()` into a
//!      [`TempDir`] folder as `isolated_exe` and immediately calls
//!      `Command::new(&isolated_exe)` to run the destructive swap in isolation.
//!    - Once the copy completes, even before `isolated_exe` ever starts (long before it
//!      could enter or invoke [`self_replace`]), `Command::new(&isolated_exe)` can fail
//!      to launch with [`ETXTBSY`], causing flaky tests.
//! 2. **Staging mock executables ([`HermeticExecContext::try_write_exec_file`][hec]):**
//!    - Integration tests in `r3bl_tui` (`package_manager`, `hermetic_exec_context`) and
//!      `r3bl-cmdr` (`self_upgrade` `mock_toolchain`) write mock scripts or binaries
//!      (`cargo`, `rustup`, `sudo`, etc.) into a temp `PATH` directory and immediately
//!      execute or overwrite them, hitting the exact same kernel races.
//!
//! In both cases, the bug lives outside our application logic: it is an OS-level hazard
//! caused by multi-threaded execution interacting with Linux `fork()`, `execve()`, and
//! binary mapping rules, unrelated to how [`self_replace`] swaps a binary at runtime.
//!
//! # Underlying Root Causes (Forward & Reverse `ETXTBSY`)
//!
//! `ETXTBSY` works in **both** directions on Linux, and direct in-place overwrites add
//! torn-binary hazards:
//!
//! 1. **Forward [`ETXTBSY`] (`inode->i_writecount > 0` via `fork()` fd inheritance):**
//!    - **The `execve()` rule:** The kernel refuses to execute any file that *any*
//!      process currently has open for writing (`inode->i_writecount > 0`), returning
//!      [`ETXTBSY`].
//!    - **Two-step process spawning (`fork()` then `execve()`):** On Linux, spawning a
//!      command (even an unrelated parallel test running `Command::new("sh")` with a
//!      custom `PATH` or `portable-pty` `forkpty()`) happens in two syscalls: `fork()`
//!      clones the multi-threaded parent (and blindly copies every open fd in its fd
//!      table) into a new child (`Child B`), and only later does `Child B` call
//!      `execve()` to replace itself with the target binary.
//!    - **Why [`O_CLOEXEC`] does not close the gap:** Rust's `std::fs` automatically sets
//!      [`O_CLOEXEC`] ("close on `execve()`") on every opened file, but Linux has no
//!      `O_CLOFK` ("close on `fork()`") flag. [`ETXTBSY`] therefore happens **despite**
//!      [`O_CLOEXEC`]: during the window between `fork()` and `execve()`, `Child B`
//!      accidentally holds every writable fd that was open in the parent at the moment of
//!      `fork()` until `Child B` finishes post-fork setup (`chdir`, pipes, `PATH` search)
//!      and reaches `execve()`.
//!    - **The thread collision:** `Thread A` runs [`fs::copy`] or [`fs::write`], opening
//!      `fd #76` for writing; `Thread B` calls `fork()`, copying `fd #76` into `Child B`;
//!      `Thread A` closes *its* copy of `fd #76` and spawns `Child A` on the target,
//!      which hits [`ETXTBSY`] because `Child B` has not reached `execve()` yet.
//! 2. **Reverse [`ETXTBSY`] (`inode->i_writecount < 0`, `MAP_DENYWRITE`) & torn
//!    overwrites:**
//!    - When Linux executes a native ELF binary, `fs/binfmt_elf.c` maps it with
//!      `MAP_DENYWRITE` (decrementing `inode->i_writecount < 0`). Opening that actively
//!      executing binary for writing (`O_WRONLY | O_TRUNC`) fails with [`ETXTBSY`].
//!    - Even for `#!` scripts, running `/bin/cp -pf -- <src> <dst>` directly onto `<dst>`
//!      is non-atomic: when `<dst>` already exists, is actively executing, or is targeted
//!      by concurrent writers and executors, direct `/bin/cp -pf` truncates or
//!      unlinks-then-recreates `<dst>` mid-stream, exposing `ENOENT`, half-written
//!      executables (`ENOEXEC` or torn [`stdout`]), or transient `0o644` `EACCES` windows
//!      before permissions are applied.
//!
//! ```text
//! t = 0 us   Thread A (in cargo test):
//!              fs::copy() opens /tmp/isolated_exe for WRITING
//!              -> opens writable fd (say, fd #76, O_CLOEXEC)
//!
//! t = 10 us  Thread B (another parallel test in cargo test):
//!              Command::new("sh").spawn() calls fork() -> creates Child B.
//!              Kernel copies ALL fds into Child B, INCLUDING writable fd #76!
//!              (O_CLOEXEC does NOT close it yet; it fires only at execve().)
//!
//! t = 15 us  Thread A:
//!              Finishes fs::copy() and closes fd #76 in cargo test.
//!              cargo test holds ZERO writable fds now.
//!              Child B is still walking PATH entries or preempted by the scheduler,
//!              so Child B STILL holds writable fd #76!
//!
//! t = 16 us  Thread A:
//!              Calls Command::new("/tmp/isolated_exe").output() -> forks Child A ->
//!              Child A calls execve("/tmp/isolated_exe").
//!              Kernel checks inode->i_writecount: "Does ANY process hold a writable fd?"
//!              YES, Child B still holds fd #76 -> Kernel returns ETXTBSY!
//!
//! t = 30 us  Child B:
//!              Finally calls execve("sh") -> O_CLOEXEC fires and closes fd #76
//!              (14 us too late).
//! ```
//!
//! Upstream tracking:
//! - [`rust-lang/rust#114554`]: `Command::spawn` on a newly written file racing with
//!   itself ([`ETXTBSY`]) on Unix.
//! - [`golang/go#22315`]: Go counterpart for the same Linux multi-threaded `fork()` and
//!   [`ETXTBSY`] kernel behavior.
//!
//! # How Subprocess Isolation + Sibling Staging Solves Both
//!
//! On Unix, [`try_copy_exec_file`] and [`try_write_exec_file`] combine single-threaded
//! `/bin/cp -pf --` inode creation with same-mount sibling staging and atomic
//! [`fs::rename`]:
//!
//! 1. **Stage onto a fresh sibling inode via `/bin/cp -pf --`:**
//!    - [`try_copy_exec_file`] rejects existing directories via `is_dir()` (`stat(2)`,
//!      zero fds) with [`ErrorKind::IsADirectory`], validates `file_name()`, and builds a
//!      collision-free sibling path on the **same mount**:
//!      `.{file_name}.{random_id}.tmp`, guarded by a private [RAII] cleanup guard.
//!    - It invokes `/bin/cp -pf -- <src> <sibling_tmp>` (hardcoded canonical path so a
//!      mutated `PATH` cannot shadow it) in a single-threaded subprocess.
//!    - In [`try_write_exec_file`], `content_bytes` is first written via [`fs::write`] to
//!      an unexecuted staging file inside an exclusive [`TempDir`] (via
//!      [`try_create_temp_dir`]), pre-marked `0o755` via [`fs::set_permissions`]
//!      (`chmod(2)`, zero fds), and passed to [`try_copy_exec_file`].
//! 2. **Kernel exit ordering guarantees `i_writecount == 0`:**
//!    - Because `/bin/cp` is strictly single-threaded, no concurrent `fork()` can ever
//!      inherit its writable descriptor for `<sibling_tmp>`.
//!    - In Linux `kernel/exit.c`, `do_exit()` runs `exit_files()` (closing every open fd
//!      and executing `__fput()` through `put_write_access(inode)`) and
//!      `exit_task_work()` **before** `exit_notify()` wakes `waitpid()`. By the instant
//!      `.output()` returns, `inode->i_writecount == 0` on `<sibling_tmp>`, full payload
//!      and `0o755` permissions are already intact.
//! 3. **Publish atomically via [`fs::rename`]:**
//!    - Calling [`fs::rename`] on `(<sibling_tmp>, <dst>)` swaps the directory entry in a
//!      single VFS metadata syscall without opening any file descriptors, eliminating
//!      reverse [`ETXTBSY`] on actively executing ELF binaries (`MAP_DENYWRITE` only
//!      blocks opening the old inode for writing, never unlinking its directory entry),
//!      torn reads, `ENOENT` gaps, and transient `0o644` `EACCES` windows.
//!
//! **Why `/bin/cp` plus [`fs::rename`] (and not `mv`):**
//!
//! 1. **Why `fs::write(tmp)` plus `/bin/mv tmp dst` (or `fs::rename(tmp, dst)` without
//!    `/bin/cp`) reintroduces forward [`ETXTBSY`]:** When [`fs::write`] opens `Inode A`
//!    in the multi-threaded parent, a concurrent `fork()` can inherit a writable fd to
//!    `Inode A`. Same-mount `mv` (`rename(2)`) moves **that exact poisoned `Inode A`**
//!    onto `<dst>`, so spawning `<dst>` still hits [`ETXTBSY`]. Single-threaded `/bin/cp
//!    -pf -- <src_or_staging> <sibling_tmp>` breaks inode identity by reading
//!    `<src_or_staging>` `O_RDONLY` and minting a brand-new `Inode B` (`i_writecount ==
//!    0` on exit), while also keeping `source_file_path` intact for
//!    [`try_copy_exec_file`].
//! 2. **Why in-process [`fs::rename`] beats spawning `/bin/mv` after `/bin/cp`:** Once
//!    `/bin/cp` exits, `<sibling_tmp>` (`Inode B`) is already on `<dst>`'s mount.
//!    In-process [`fs::rename`] executes the single `rename(2)` syscall opening zero fds
//!    (nothing for `fork()` to inherit), avoids doubling subprocess `fork`/`exec` cost,
//!    and fails atomically with `EISDIR` if `<dst>` concurrently became a directory
//!    (whereas `/bin/mv -f file existing_dir` silently moves `file` inside
//!    `existing_dir`).
//!
//! Replaying the same race with subprocess isolation plus atomic sibling staging:
//!
//! ```text
//! t = 0 us   Thread A (in cargo test):
//!              (try_write_exec_file only) Writes + chmods 0o755 unexecuted staging file.
//!              Spawns single-threaded /bin/cp to mint Inode B at <sibling_tmp>.
//!              Parent holds ZERO writable fds to Inode B or <dst>.
//!
//! t = 10 us  Thread B (another parallel test in cargo test):
//!              Command::new("sh").spawn() calls fork() -> creates Child B.
//!              Child B inherits parent fds (NONE point to Inode B; any inherited staging
//!              fd points to an unexecuted temporary inode).
//!
//! t = 15 us  /bin/cp subprocess (single-threaded):
//!              Reads staging/source O_RDONLY, writes Inode B (<sibling_tmp>) with mode
//!              0o755, closes its fd, and exits. Linux do_exit() runs exit_files() ->
//!              __fput() -> put_write_access(Inode B) (i_writecount 1 -> 0), THEN
//!              exit_notify().
//!
//! t = 16 us  Thread A:
//!              waitpid() returns. Calls std::fs::rename(<sibling_tmp>, <dst>) (zero fds).
//!              <dst> atomically switches to Inode B (0o755, i_writecount == 0).
//!              Command::new(<dst>).output() -> execve() SUCCEEDS!
//! ```
//!
//! This eliminates forward and reverse [`ETXTBSY`] and concurrent overwrite races with
//! zero `unsafe`, zero sleeps or retries, and zero filesystem-specific quirks (working
//! across `tmpfs`, `ext4`, `btrfs`, `FUSE`, `NFS`, and containers). It protects every
//! downstream caller automatically, including indirect `PATH` lookups and third-party
//! `portable-pty` (`forkpty()`) spawns via
//! [`HermeticExecContext::try_write_exec_file`][hec]. On Windows (`#[cfg(not(unix))]`),
//! there is no `fork()`, so both helpers delegate directly to plain [`fs::copy`] and
//! [`fs::write`].
//!
//! # Rejected Alternatives
//!
//! - **In-process `fs::write(tmp)` + `mv` or `fs::rename(tmp, dst)` (empirically refuted
//!   by Linux canary):** Same-mount `rename(2)` preserves the parent-opened `Inode A`, so
//!   inherited fds still trigger forward [`ETXTBSY`].
//! - **Direct `/bin/cp -pf -- <src> <dst>` without sibling staging + `rename(2)`
//!   (empirically refuted by live-ELF canary and contention tests):** Overwriting an
//!   existing or actively executing executable directly truncates or unlinks `<dst>`
//!   non-atomically, causing torn executables, `ENOENT`, or `0o644` `EACCES` windows.
//! - **[`flock(2)`] read-only lock barrier (previously tried and empirically refuted):**
//!   Reduced [`ETXTBSY`] dramatically (~6,600x in our fork-storm benchmark), yet still
//!   flaked under multi-core Linux CPU saturation. In Linux `fs/file_table.c`, `__fput()`
//!   calls `locks_remove_file(file)` **before** `ima_file_free()`, `f_op->release()`, and
//!   `put_write_access(inode)`. When `Child B` releases the `flock(2)` lock on CPU 2 and
//!   is preempted before `put_write_access(inode)`, `Thread A` wakes on CPU 1 and calls
//!   `execve()` while `inode->i_writecount` is still `1`.
//! - **`flock(2)` + Linux `fcntl(F_SETLEASE, F_RDLCK)` probe:** Closes the `__fput()`
//!   tail by probing `i_writecount` directly, but requires Linux-only `unsafe` FFI and
//!   depends on filesystem lease support (unavailable on some `FUSE`/`NFS`/sandboxed
//!   mounts).
//! - **Bounded [`ErrorKind::ExecutableFileBusy`] busy-retry + timeout loop (at
//!   `copy`/`write` or `spawn` sites):** Fails across four distinct Unix mechanics:
//!   1. *Causal inversion on forward [`ETXTBSY`] (`copy`/`write` retries never trigger):*
//!      Creating a new executable via [`fs::copy`] or [`fs::write`] succeeds 100% of the
//!      time with `Ok(())` and never returns [`ETXTBSY`]. It silently returns an inode
//!      poisoned by a concurrent `fork()` (`inode->i_writecount > 0` held by `Child B`),
//!      and [`ETXTBSY`] only fires later at `execve()`. Retrying `copy` or `write`
//!      returns `Ok(())` on attempt #1 and catches zero forward [`ETXTBSY`] races.
//!   2. *Uncontrolled indirect `execve()` sites (`spawn` retries miss external callers):*
//!      Moving the retry loop to `Command::spawn` cannot protect executables staged into
//!      `PATH` (such as mock `cargo`, `rustup`, or `sudo` binaries via
//!      [`HermeticExecContext::try_write_exec_file`][hec]) when `execve()` happens inside
//!      a child shell (`/bin/sh` immediately aborts with exit status `126`), a child
//!      process walking `PATH`, or third-party `portable-pty` (`forkpty()`).
//!   3. *Process-lifetime lockouts on reverse [`ETXTBSY`] (`copy`/`write` retries time
//!      out or deadlock):* The only case where `copy` or `write` itself receives
//!      [`ETXTBSY`] is overwriting an actively executing native ELF binary in place
//!      (`MAP_DENYWRITE`, `inode->i_writecount < 0`). That kernel lock persists for the
//!      entire lifetime of the running process rather than clearing in microseconds, so a
//!      bounded retry loop spins until timeout and fails (or deadlocks if the running
//!      process awaits the writer). Sibling staging plus [`fs::rename`] succeeds
//!      immediately in zero retries because `rename(2)` swaps the directory entry without
//!      opening the running inode for writing.
//!   4. *Silent torn execution on `#!` scripts (no [`ETXTBSY`] returned to retry):* Linux
//!      applies `MAP_DENYWRITE` to native ELF binaries (`fs/binfmt_elf.c`), not `#!`
//!      scripts (`fs/binfmt_script.c`). Overwriting a `#!` script in place (`O_TRUNC`,
//!      multi-page writes, then `chmod`) never raises [`ETXTBSY`]; concurrent executors
//!      instead silently execute a `0`-byte truncated script ([`EOF`], empty [`stdout`]),
//!      hit half-written commands (`ENOEXEC`), or fail with `0o644` `EACCES`.
//! - **Global spawn `Mutex` around `Command`:** Fragile because any single unwrapped
//!   `Command::spawn` or `portable-pty` `forkpty()` reintroduces the race.
//! - **`#[serial]` on tests that copy executables:** Does not stop unrelated non-serial
//!   tests in the same binary from calling `fork()`.
//!
//! [`EOF`]: https://en.wikipedia.org/wiki/End-of-file
//! [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
//! [`ErrorKind::IsADirectory`]: std::io::ErrorKind::IsADirectory
//! [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
//! [`flock(2)`]: https://man7.org/linux/man-pages/man2/flock.2.html
//! [`fs::copy`]: std::fs::copy
//! [`fs::rename`]: std::fs::rename
//! [`fs::set_permissions`]: std::fs::set_permissions
//! [`fs::write`]: std::fs::write
//! [`golang/go#22315`]: https://github.com/golang/go/issues/22315
//! [`O_CLOEXEC`]: https://man7.org/linux/man-pages/man2/open.2.html
//! [`rust-lang/rust#114554`]: https://github.com/rust-lang/rust/issues/114554
//! [`self_replace`]: https://docs.rs/self-replace
//! [`stdout`]: std::io::stdout
//! [`TempDir`]: crate::TempDir
//! [`try_copy_exec_file`]: crate::try_copy_exec_file
//! [`try_create_temp_dir`]: crate::try_create_temp_dir
//! [`try_write_exec_file`]: crate::try_write_exec_file
//! [hec]: crate::HermeticExecContext::try_write_exec_file
//! [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization

#[cfg(unix)]
use crate::{generate_friendly_strongly_random_id, try_create_temp_dir};
#[cfg(unix)]
use std::{ffi::OsString, fs::Permissions, os::unix::fs::PermissionsExt, path::PathBuf,
          process::Command};
use std::{io, path::Path};

/// [RAII] guard that removes a sibling `.tmp` staging file on drop unless disarmed
/// after [`std::fs::rename`] succeeds.
///
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
#[cfg(unix)]
#[derive(Debug)]
struct SiblingTempFileGuard {
    path: PathBuf,
    armed: bool,
}

#[cfg(unix)]
impl SiblingTempFileGuard {
    fn new(path: PathBuf) -> Self { Self { path, armed: true } }

    fn disarm(&mut self) { self.armed = false; }
}

#[cfg(unix)]
impl Drop for SiblingTempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            std::fs::remove_file(&self.path).ok();
        }
    }
}

/// Resolves a collision-free sibling staging path in the same directory and mount as
/// `destination_file_path` (`.{file_name}.{random_id}.tmp`).
#[cfg(unix)]
fn resolve_sibling_staging_path(destination_file_path: &Path) -> io::Result<PathBuf> {
    let maybe_file_name = destination_file_path.file_name();
    let Some(file_name) = maybe_file_name else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "destination path has no file name: {}",
                destination_file_path.display()
            ),
        ));
    };

    // Normalize `None` or empty `""` parent (such as bare relative `"foo.sh"`) to `.`.
    let parent_dir = match destination_file_path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };

    let random_id = generate_friendly_strongly_random_id();
    let mut sibling_name =
        OsString::with_capacity(1 + file_name.len() + 1 + random_id.len() + 4);
    sibling_name.push(".");
    sibling_name.push(file_name);
    sibling_name.push(".");
    sibling_name.push(random_id.as_str());
    sibling_name.push(".tmp");

    Ok(parent_dir.join(sibling_name))
}

/// Copies an executable file from `source_file_path` to `destination_file_path` so the
/// caller can immediately spawn or concurrently overwrite `destination_file_path` without
/// hitting Unix [`ETXTBSY`] ([`ErrorKind::ExecutableFileBusy`]).
///
/// See the [module-level documentation] for the full root-cause analysis, kernel exit
/// ordering proof, design choices, and upstream issue links.
///
/// # Cross-Platform Behavior
///
/// - 🐧 **Linux** & 🍎 **macOS**: Checks `destination_file_path.is_dir()` first (via
///   `stat(2)`, opening zero descriptors) and rejects existing directories with
///   [`ErrorKind::IsADirectory`]. Validates `destination_file_path.file_name()`, stages
///   the copy via `/bin/cp -pf --` into a collision-free same-mount sibling file
///   (`.{file_name}.{random_id}.tmp`, cleaned up by an [RAII] guard on error) so
///   `inode->i_writecount == 0` when `waitpid()` returns, and atomically publishes
///   `destination_file_path` via [`fs::rename`]. The canonical `/bin/cp` path is
///   hardcoded so a mutated or corrupted `PATH` cannot shadow the system binary.
/// - 🪟 **Windows**: Delegates directly to [`fs::copy`], as Windows does not use `fork()`
///   and does not exhibit the Unix [`ETXTBSY`] fd-inheritance race.
///
/// # Errors
///
/// Returns:
/// - [`ErrorKind::IsADirectory`] on Unix when `destination_file_path` is an existing
///   directory.
/// - [`ErrorKind::InvalidInput`] on Unix when `destination_file_path` has no terminal
///   file name (for example, `""` or `".."`).
/// - An [`io::Error`] if spawning `/bin/cp` fails, if `/bin/cp` exits non-zero (for
///   example, missing source or missing parent directory), or if [`fs::rename`] fails on
///   Unix.
/// - Any [`io::Error`] produced by [`fs::copy`] on Windows.
///
/// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
/// [`ErrorKind::InvalidInput`]: std::io::ErrorKind::InvalidInput
/// [`ErrorKind::IsADirectory`]: std::io::ErrorKind::IsADirectory
/// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
/// [`fs::copy`]: std::fs::copy
/// [`fs::rename`]: std::fs::rename
/// [module-level documentation]: mod@self
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
pub fn try_copy_exec_file(
    source_file_path: impl AsRef<Path>,
    destination_file_path: impl AsRef<Path>,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        let dst = destination_file_path.as_ref();

        // Guard against `/bin/cp -pf -- <src> <existing_dir>` or directory overwrites.
        // `is_dir()` uses `stat(2)` and opens zero file descriptors.
        if dst.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                format!("destination path is a directory: {}", dst.display()),
            ));
        }

        let sibling_tmp_path = resolve_sibling_staging_path(dst)?;
        let mut sibling_guard = SiblingTempFileGuard::new(sibling_tmp_path);

        // Flags:
        // - `-p`: preserve file mode bits so the copy stays executable.
        // - `-f`: force-replace an existing sibling staging target if ever needed.
        // - `--`: end option parsing so paths starting with `-` are treated as filenames.
        //
        // Why this eliminates forward and reverse ETXTBSY: the multi-threaded parent
        // never opens `sibling_guard.path` for writing (so concurrent `fork()`s cannot
        // inherit a writable fd), `/bin/cp` is single-threaded, and `.output()`
        // (`waitpid()`) returns only after Linux `do_exit()` finishes `exit_files()` ->
        // `__fput()` -> `put_write_access(inode)` (`i_writecount == 0`). Then
        // `std::fs::rename` swaps the directory entry atomically with zero open fds.
        let output = Command::new("/bin/cp")
            .args(["-pf", "--"])
            .arg(source_file_path.as_ref())
            .arg(&sibling_guard.path)
            .output()
            .map_err(|err| {
                io::Error::new(err.kind(), format!("failed to spawn `/bin/cp`: {err}"))
            })?;

        if !output.status.success() {
            return Err(io::Error::other(format!(
                "/bin/cp failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }

        std::fs::rename(&sibling_guard.path, dst)?;
        sibling_guard.disarm();

        ok!()
    }

    #[cfg(not(unix))]
    {
        std::fs::copy(source_file_path.as_ref(), destination_file_path.as_ref())?;
        ok!()
    }
}

/// Writes executable `content_bytes` to `destination_file_path` so the caller can
/// immediately spawn or concurrently overwrite `destination_file_path` without hitting
/// Unix [`ETXTBSY`] ([`ErrorKind::ExecutableFileBusy`]).
///
/// See the [module-level documentation] for the full root-cause analysis, kernel exit
/// ordering proof, design choices, and upstream issue links. On Unix,
/// `destination_file_path` is published atomically already marked `0o755` executable.
/// Callers that subsequently invoke [`try_set_file_executable`] remain idempotent.
///
/// # Cross-Platform Behavior
///
/// - 🐧 **Linux** & 🍎 **macOS**: Stages `content_bytes` via [`fs::write`] into an
///   unexecuted temporary file inside a disposable [`TempDir`] (created via
///   [`try_create_temp_dir`] and cleaned up automatically on drop), pre-applies `0o755`
///   executable permissions on that staging file via [`fs::set_permissions`] (`chmod(2)`,
///   opening zero descriptors), and delegates to [`try_copy_exec_file`]. Because `/bin/cp
///   -pf` preserves `0o755` onto the same-mount sibling file and [`fs::rename`] swaps the
///   directory entry atomically, `destination_file_path` lands on disk already executable
///   with `inode->i_writecount == 0`.
/// - 🪟 **Windows**: Delegates directly to [`fs::write`].
///
/// # Errors
///
/// Returns any [`io::Error`] produced while creating the staging [`TempDir`], writing the
/// staging file, setting `0o755` permissions on the staging file, or delegating to
/// [`try_copy_exec_file`] on Unix (for example, [`ErrorKind::IsADirectory`],
/// [`ErrorKind::InvalidInput`], `/bin/cp` spawn or exit failures, or [`fs::rename`]
/// errors), or any [`io::Error`] produced by [`fs::write`] on Windows.
///
/// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
/// [`ErrorKind::InvalidInput`]: std::io::ErrorKind::InvalidInput
/// [`ErrorKind::IsADirectory`]: std::io::ErrorKind::IsADirectory
/// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
/// [`fs::rename`]: std::fs::rename
/// [`fs::set_permissions`]: std::fs::set_permissions
/// [`fs::write`]: std::fs::write
/// [`TempDir`]: crate::TempDir
/// [`try_copy_exec_file`]: crate::try_copy_exec_file
/// [`try_create_temp_dir`]: crate::try_create_temp_dir
/// [`try_set_file_executable`]: crate::try_set_file_executable
/// [module-level documentation]: mod@self
pub fn try_write_exec_file(
    destination_file_path: impl AsRef<Path>,
    content_bytes: impl AsRef<[u8]>,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        // Stage `content_bytes` inside an exclusive `TempDir` (cleaned up via RAII on
        // drop), pre-apply `0o755` via `chmod(2)` (opening zero fds), and delegate to
        // `try_copy_exec_file`. Even if a concurrent `fork()` inherited a writable fd to
        // `staging_file`, that staging inode is never executed, and `/bin/cp -pf` opens
        // it `O_RDONLY`, minting a clean `0o755` sibling inode before `fs::rename`.
        let staging_dir = try_create_temp_dir().map_err(|err| err.src_err)?;
        let staging_file = staging_dir
            .try_join("staged_exec")
            .map_err(io::Error::other)?;
        std::fs::write(&staging_file, content_bytes.as_ref())?;
        std::fs::set_permissions(&staging_file, Permissions::from_mode(0o755))?;
        try_copy_exec_file(&staging_file, destination_file_path.as_ref())?;
        ok!()
    }

    #[cfg(not(unix))]
    {
        std::fs::write(destination_file_path.as_ref(), content_bytes.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::TempDir;
    use crate::{try_create_temp_dir, try_set_file_executable};
    use std::{assert_matches, fs};
    #[cfg(unix)]
    use std::{collections::VecDeque,
              process::{Child, Command, Stdio},
              sync::{Arc, Barrier,
                     atomic::{AtomicBool, AtomicUsize, Ordering}},
              thread::{self, JoinHandle}};
    #[cfg(target_os = "linux")]
    use std::{io::{BufRead, BufReader},
              os::unix::ffi::OsStringExt};

    #[cfg(unix)]
    const PAYLOAD_BYTES: usize = 256 * 1024;

    /// Builds a ~256 KiB `#!` shell script outputting `output_line` so file copies and
    /// writes span multiple OS memory pages.
    #[cfg(unix)]
    fn build_script_payload(output_line: &str) -> Vec<u8> {
        let mut payload = Vec::with_capacity(PAYLOAD_BYTES + 64);
        payload.extend_from_slice(b"#!/bin/sh\n");
        payload.extend_from_slice(format!("echo {output_line}\nexit 0\n").as_bytes());
        let comment_line =
            b"# padding padding padding padding padding padding padding padding\n";
        while payload.len() < PAYLOAD_BYTES {
            payload.extend_from_slice(comment_line);
        }
        payload
    }

    /// Asserts that `dir` contains zero leftover `.tmp` sibling staging files.
    fn assert_no_leftover_tmp_files(dir: &Path) {
        let entries = fs::read_dir(dir).expect("read directory for .tmp check");
        for res_entry in entries {
            let entry = res_entry.expect("read directory entry");
            let name = entry.file_name();
            assert!(
                !name.as_encoded_bytes().ends_with(b".tmp"),
                "unexpected leftover .tmp file: {}",
                entry.path().display()
            );
        }
    }

    #[cfg(unix)]
    fn assert_exec_outputs(path: impl AsRef<Path>, expected_stdout: &str, context: &str) {
        let output = Command::new(path.as_ref()).output().unwrap_or_else(|err| {
            panic!("spawn failed ({context}, kind={:?}): {err}", err.kind())
        });
        assert!(
            output.status.success(),
            "non-zero exit ({context}): {}",
            output.status
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            expected_stdout,
            "unexpected stdout ({context})"
        );
    }

    /// Background true-`fork()` storm fixture using bare `"sh"` with a multi-hundred
    /// dummy `PATH` prefix and batched in-flight children.
    ///
    /// In Rust's `std` (`library/std/src/sys/process/unix/unix.rs`), spawning a bare
    /// program name (`!program_is_path()`) with a custom `PATH` (`env_saw_path()`)
    /// bypasses `posix_spawnp` (`CLONE_VFORK`) and executes true `fork()`. Walking
    /// [`Self::DUMMY_PATH_DIR_COUNT`] dummy prefix directories before `/usr/bin:/bin`
    /// stretches each child's `[fork() .. execve()]` window before `O_CLOEXEC` closes
    /// inherited descriptors.
    #[cfg(unix)]
    struct ForkStorm {
        _storm_dir: TempDir,
        stop: Arc<AtomicBool>,
        total_spawns: Arc<AtomicUsize>,
        handles: Vec<JoinHandle<()>>,
    }

    #[cfg(unix)]
    impl ForkStorm {
        const FORK_STORM_THREADS: usize = 12;
        const IN_FLIGHT_CHILDREN_PER_THREAD: usize = 2;
        #[cfg(target_os = "linux")]
        const DUMMY_PATH_DIR_COUNT: usize = 768;
        #[cfg(not(target_os = "linux"))]
        const DUMMY_PATH_DIR_COUNT: usize = 32;

        fn start() -> Self {
            let storm_dir = try_create_temp_dir().expect("create storm temp dir");
            let mut path_entries = Vec::with_capacity(Self::DUMMY_PATH_DIR_COUNT + 2);
            for idx in 0..Self::DUMMY_PATH_DIR_COUNT {
                let subdir = storm_dir
                    .try_create_subdir(format!("d_{idx:02}"))
                    .expect("create storm PATH subdir");
                path_entries.push(subdir.as_path_buf());
            }
            path_entries.push(PathBuf::from("/usr/bin"));
            path_entries.push(PathBuf::from("/bin"));
            let storm_path =
                Arc::new(std::env::join_paths(path_entries).expect("join storm PATH"));

            let stop = Arc::new(AtomicBool::new(false));
            let total_spawns = Arc::new(AtomicUsize::new(0));
            let start_barrier = Arc::new(Barrier::new(Self::FORK_STORM_THREADS + 1));

            let handles = (0..Self::FORK_STORM_THREADS)
                .map(|_| {
                    let (stop_flag, spawns, barrier, path_env) = (
                        Arc::clone(&stop),
                        Arc::clone(&total_spawns),
                        Arc::clone(&start_barrier),
                        Arc::clone(&storm_path),
                    );
                    thread::spawn(move || {
                        Self::storm_worker(
                            &stop_flag,
                            &spawns,
                            &barrier,
                            path_env.as_os_str(),
                        );
                    })
                })
                .collect();

            start_barrier.wait();

            Self {
                _storm_dir: storm_dir,
                stop,
                total_spawns,
                handles,
            }
        }

        fn storm_worker(
            stop: &AtomicBool,
            spawns: &AtomicUsize,
            barrier: &Barrier,
            storm_path: &std::ffi::OsStr,
        ) {
            barrier.wait();
            let mut in_flight: VecDeque<Child> =
                VecDeque::with_capacity(Self::IN_FLIGHT_CHILDREN_PER_THREAD);

            while !stop.load(Ordering::Relaxed) {
                if in_flight.len() == Self::IN_FLIGHT_CHILDREN_PER_THREAD
                    && let Some(mut oldest) = in_flight.pop_front()
                {
                    let status = oldest.wait().expect("wait storm child");
                    assert!(status.success());
                    spawns.fetch_add(1, Ordering::Relaxed);
                }

                let child = Command::new("sh")
                    .args(["-c", ":"])
                    .env("PATH", storm_path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .expect("spawn sh in fork storm");
                in_flight.push_back(child);
            }

            while let Some(mut child) = in_flight.pop_front() {
                let status = child.wait().expect("drain storm child");
                assert!(status.success());
                spawns.fetch_add(1, Ordering::Relaxed);
            }
        }

        fn stop_and_join(&mut self) -> usize {
            self.stop.store(true, Ordering::Relaxed);
            for handle in self.handles.drain(..) {
                handle.join().expect("storm thread panicked");
            }
            self.total_spawns.load(Ordering::Relaxed)
        }

        fn stop(mut self) -> usize {
            let spawns = self.stop_and_join();
            assert!(
                spawns > 0,
                "fork storm must execute at least one subprocess"
            );
            spawns
        }
    }

    #[cfg(unix)]
    impl Drop for ForkStorm {
        fn drop(&mut self) {
            if !self.handles.is_empty() {
                let _unused = self.stop_and_join();
            }
        }
    }

    #[test]
    fn test_try_copy_exec_file() {
        let root = try_create_temp_dir().expect("create temp dir");
        let source_file = root.try_join("source_script.sh").expect("valid child");
        let destination_file = root.try_join("copied_script.sh").expect("valid child");
        let payload = b"#!/bin/sh\necho copied-ok\n";

        fs::write(&source_file, payload).expect("write source");
        try_set_file_executable(&source_file).expect("chmod source");

        try_copy_exec_file(&source_file, &destination_file)
            .expect("copy executable via subprocess");
        assert_eq!(fs::read(&destination_file).expect("read dst"), payload);

        #[cfg(unix)]
        {
            let perms = fs::metadata(&destination_file)
                .expect("metadata dst")
                .permissions();
            assert_eq!(perms.mode() & 0o777, 0o755);
            assert_exec_outputs(&destination_file, "copied-ok", "initial copy");

            // Overwrite an existing executable with new contents.
            let v2_source = root.try_join("source_v2.sh").expect("valid child");
            let v2_payload = b"#!/bin/sh\necho copied-v2\n";
            fs::write(&v2_source, v2_payload).expect("write v2 source");
            try_set_file_executable(&v2_source).expect("chmod v2 source");

            try_copy_exec_file(&v2_source, &destination_file)
                .expect("overwrite existing executable");
            assert_eq!(fs::read(&destination_file).expect("read v2"), v2_payload);
            assert_exec_outputs(&destination_file, "copied-v2", "overwrite copy");

            // Non-UTF-8 destination filename must work losslessly on Linux (macOS APFS
            // rejects non-UTF-8 filenames at the VFS layer with `EILSEQ`).
            #[cfg(target_os = "linux")]
            {
                let non_utf8_name = OsString::from_vec(b"non_utf8_\xff.sh".to_vec());
                let non_utf8_dst = root.as_path().join(non_utf8_name);
                try_copy_exec_file(&v2_source, &non_utf8_dst)
                    .expect("copy non-UTF-8 destination filename");
                assert_exec_outputs(&non_utf8_dst, "copied-v2", "non-UTF-8 copy");
            }

            // Bare relative path normalizes empty parent to `.`.
            let bare_sibling = resolve_sibling_staging_path(Path::new("foo.sh"))
                .expect("resolve bare relative sibling");
            assert_eq!(bare_sibling.parent(), Some(Path::new(".")));
            let bare_name = bare_sibling
                .file_name()
                .expect("sibling file_name")
                .to_string_lossy();
            assert!(bare_name.starts_with(".foo.sh."));
            assert!(bare_name.ends_with(".tmp"));
        }

        // Missing source file must return an error.
        let missing_src = root.try_join("does_not_exist.sh").expect("valid child");
        let unused_dst = root.try_join("unused_dst.sh").expect("valid child");
        let res_missing_src = try_copy_exec_file(&missing_src, &unused_dst);
        #[cfg(unix)]
        assert_matches!(
            res_missing_src,
            Err(err)
                if err.kind() == io::ErrorKind::Other
                    && err.to_string().starts_with("/bin/cp failed")
        );
        #[cfg(not(unix))]
        assert_matches!(
            res_missing_src,
            Err(err) if err.kind() == io::ErrorKind::NotFound
        );

        // Missing destination parent directory must return an error.
        let missing_parent_dst = root
            .try_join("missing_parent/copied.sh")
            .expect("valid child");
        let res_missing_parent = try_copy_exec_file(&source_file, &missing_parent_dst);
        #[cfg(unix)]
        assert_matches!(
            res_missing_parent,
            Err(err)
                if err.kind() == io::ErrorKind::Other
                    && err.to_string().starts_with("/bin/cp failed")
        );
        #[cfg(not(unix))]
        assert_matches!(
            res_missing_parent,
            Err(err) if err.kind() == io::ErrorKind::NotFound
        );

        // Existing destination directory must return an error (not copy inside it).
        let existing_dir = root.try_join("existing_dir").expect("valid child");
        fs::create_dir(&existing_dir).expect("create existing dir");
        let res_dir = try_copy_exec_file(&source_file, &existing_dir);
        #[cfg(unix)]
        assert_matches!(res_dir, Err(err) if err.kind() == io::ErrorKind::IsADirectory);
        #[cfg(not(unix))]
        assert!(res_dir.is_err());
        assert!(
            !existing_dir
                .try_join("source_script.sh")
                .expect("valid child")
                .exists(),
            "must not copy source into existing destination directory"
        );

        // Empty destination path must return InvalidInput on Unix.
        let res_empty = try_copy_exec_file(&source_file, "");
        #[cfg(unix)]
        assert_matches!(res_empty, Err(err) if err.kind() == io::ErrorKind::InvalidInput);
        #[cfg(not(unix))]
        assert!(res_empty.is_err());

        assert_no_leftover_tmp_files(root.as_path());
    }

    #[test]
    fn test_try_write_exec_file() {
        let root = try_create_temp_dir().expect("create temp dir");
        let destination_file = root.try_join("written_script.sh").expect("valid child");
        let payload = b"#!/bin/sh\necho written-ok\n";

        try_write_exec_file(&destination_file, payload)
            .expect("write executable via subprocess");
        assert_eq!(fs::read(&destination_file).expect("read dst"), payload);

        // Do NOT call `try_set_file_executable` here: `try_write_exec_file` must
        // publish the file on disk already marked `0o755` executable.
        #[cfg(unix)]
        {
            let perms = fs::metadata(&destination_file)
                .expect("metadata dst")
                .permissions();
            assert_eq!(perms.mode() & 0o777, 0o755);
            assert_exec_outputs(&destination_file, "written-ok", "initial write");

            // Overwrite an existing executable with new contents.
            let v2_payload = b"#!/bin/sh\necho written-v2\n";
            try_write_exec_file(&destination_file, v2_payload)
                .expect("overwrite written executable");
            let v2_perms = fs::metadata(&destination_file)
                .expect("metadata v2 dst")
                .permissions();
            assert_eq!(v2_perms.mode() & 0o777, 0o755);
            assert_eq!(fs::read(&destination_file).expect("read v2"), v2_payload);
            assert_exec_outputs(&destination_file, "written-v2", "overwrite write");
        }

        // Writing into a nonexistent parent directory must return an error.
        let missing_dir_dst = root
            .try_join("missing_parent/script.sh")
            .expect("valid child");
        let res_missing_parent = try_write_exec_file(&missing_dir_dst, payload);
        #[cfg(unix)]
        assert_matches!(
            res_missing_parent,
            Err(err)
                if err.kind() == io::ErrorKind::Other
                    && err.to_string().starts_with("/bin/cp failed")
        );
        #[cfg(not(unix))]
        assert_matches!(
            res_missing_parent,
            Err(err) if err.kind() == io::ErrorKind::NotFound
        );

        // Writing to an existing directory must return an error.
        let existing_dir = root.try_join("existing_dir").expect("valid child");
        fs::create_dir(&existing_dir).expect("create existing dir");
        let res_dir = try_write_exec_file(&existing_dir, payload);
        #[cfg(unix)]
        assert_matches!(res_dir, Err(err) if err.kind() == io::ErrorKind::IsADirectory);
        #[cfg(not(unix))]
        assert!(res_dir.is_err());

        // Empty destination path must return InvalidInput on Unix.
        let res_empty = try_write_exec_file("", payload);
        #[cfg(unix)]
        assert_matches!(res_empty, Err(err) if err.kind() == io::ErrorKind::InvalidInput);
        #[cfg(not(unix))]
        assert!(res_empty.is_err());

        assert_no_leftover_tmp_files(root.as_path());
    }

    #[cfg(target_os = "linux")]
    fn run_canary_strategy(
        dir: &Path,
        label: &str,
        stage_fn: impl Fn(&Path, usize, usize) -> io::Result<PathBuf> + Sync,
    ) {
        const WORKER_THREADS: usize = 8;
        const ATTEMPTS_PER_THREAD: usize = 800;

        let hit_etxtbsy = AtomicBool::new(false);

        thread::scope(|scope| {
            for tid in 0..WORKER_THREADS {
                let hit_ref = &hit_etxtbsy;
                let stage_ref = &stage_fn;
                scope.spawn(move || {
                    for iter in 0..ATTEMPTS_PER_THREAD {
                        if hit_ref.load(Ordering::Relaxed) {
                            break;
                        }
                        let dst = stage_ref(dir, tid, iter)
                            .expect("stage unhardened canary executable");
                        let res_output = Command::new(&dst).output();
                        let _unused = fs::remove_file(&dst);

                        match res_output {
                            Ok(output) => assert!(output.status.success()),
                            Err(err)
                                if err.kind() == io::ErrorKind::ExecutableFileBusy =>
                            {
                                hit_ref.store(true, Ordering::Relaxed);
                                break;
                            }
                            Err(err) => panic!(
                                "unexpected spawn error in canary '{label}' \
                                 (tid={tid}, iter={iter}): {err}"
                            ),
                        }
                    }
                });
            }
        });

        assert!(
            hit_etxtbsy.load(Ordering::Relaxed),
            "expected ForkStorm canary '{label}' to reproduce ErrorKind::ExecutableFileBusy"
        );
    }

    /// Canary #1 (Linux negative control): proves [`ForkStorm`] reliably triggers
    /// [`ETXTBSY`] ([`ErrorKind::ExecutableFileBusy`]) across all three unhardened
    /// `std::fs` strategies: plain [`fs::copy`], plain [`fs::write`], and in-process
    /// staged [`fs::write`] + [`fs::rename`] (which preserves the parent-opened inode,
    /// matching `/bin/mv` without `/bin/cp`).
    ///
    /// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
    /// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
    /// [`fs::copy`]: std::fs::copy
    /// [`fs::rename`]: std::fs::rename
    /// [`fs::write`]: std::fs::write
    #[cfg(target_os = "linux")]
    #[test]
    fn test_fork_storm_canary_triggers_etxtbsy_with_unhardened_std_fs() {
        let root = try_create_temp_dir().expect("create canary temp dir");
        let payload = build_script_payload("canary");
        let src_file = root.try_join("canary_src.sh").expect("valid child");
        fs::write(&src_file, &payload).expect("write canary source");
        try_set_file_executable(&src_file).expect("chmod canary source");

        let storm = ForkStorm::start();

        run_canary_strategy(root.as_path(), "fs::copy", |dir, tid, iter| {
            let dst = dir.join(format!("canary_copy_{tid}_{iter}.sh"));
            fs::copy(&src_file, &dst)?;
            Ok(dst)
        });

        run_canary_strategy(root.as_path(), "fs::write", |dir, tid, iter| {
            let dst = dir.join(format!("canary_write_{tid}_{iter}.sh"));
            fs::write(&dst, &payload)?;
            fs::set_permissions(&dst, Permissions::from_mode(0o755))?;
            Ok(dst)
        });

        run_canary_strategy(
            root.as_path(),
            "fs::write + fs::rename (no /bin/cp)",
            |dir, tid, iter| {
                let sibling_tmp = dir.join(format!(".canary_mv_{tid}_{iter}.tmp"));
                let dst = dir.join(format!("canary_mv_{tid}_{iter}.sh"));
                fs::write(&sibling_tmp, &payload)?;
                fs::set_permissions(&sibling_tmp, Permissions::from_mode(0o755))?;
                fs::rename(&sibling_tmp, &dst)?;
                Ok(dst)
            },
        );

        storm.stop();
    }

    /// Proof #1 (Unix forward-[`ETXTBSY`] stress test): hammers true `fork()`/`execve()`
    /// via [`ForkStorm`] while `4` writer threads perform `50` [`try_copy_exec_file`] +
    /// `50` [`try_write_exec_file`] cycles (`400` immediate spawns of a `256 KiB` script)
    /// and asserts `0` errors and `0` leftover `.tmp` files.
    ///
    /// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
    #[cfg(unix)]
    #[test]
    fn test_subprocess_prevents_forward_etxtbsy_under_verified_fork_storm() {
        const WRITER_THREADS: usize = 4;
        const ITERATIONS_PER_WORKER: usize = 50;

        let root = try_create_temp_dir().expect("create temp dir");
        let payload = Arc::new(build_script_payload("ok"));

        let source_file = root.try_join("storm_source.sh").expect("valid child");
        fs::write(&source_file, payload.as_slice()).expect("write source");
        try_set_file_executable(&source_file).expect("chmod source");

        let storm = ForkStorm::start();

        let writer_handles: Vec<_> = (0..WRITER_THREADS)
            .map(|tid| {
                let (dir, src, bytes) = (
                    root.as_path().to_path_buf(),
                    source_file.as_path_buf(),
                    Arc::clone(&payload),
                );
                thread::spawn(move || {
                    for iter in 0..ITERATIONS_PER_WORKER {
                        let copied = dir.join(format!("copied_{tid}_{iter}.sh"));
                        try_copy_exec_file(&src, &copied)
                            .expect("copy executable via subprocess");
                        assert_exec_outputs(
                            &copied,
                            "ok",
                            &format!("copied tid={tid} iter={iter}"),
                        );
                        fs::remove_file(&copied).expect("remove copied executable");

                        let written = dir.join(format!("written_{tid}_{iter}.sh"));
                        try_write_exec_file(&written, bytes.as_slice())
                            .expect("write executable via subprocess");
                        assert_exec_outputs(
                            &written,
                            "ok",
                            &format!("written tid={tid} iter={iter}"),
                        );
                        fs::remove_file(&written).expect("remove written executable");
                    }
                })
            })
            .collect();

        for handle in writer_handles {
            handle.join().expect("writer thread panicked");
        }

        storm.stop();
        assert_no_leftover_tmp_files(root.as_path());
    }

    #[cfg(target_os = "linux")]
    fn verify_live_elf_overwrite(
        dir: &Path,
        elf_name: &str,
        expected_stdout: &str,
        overwrite_fn: impl FnOnce(&Path) -> io::Result<()>,
    ) {
        use std::fs::OpenOptions;

        let running_elf = dir.join(elf_name);
        try_copy_exec_file("/bin/sh", &running_elf).expect("copy /bin/sh ELF");
        try_set_file_executable(&running_elf).expect("ensure 0o755 on ELF copy");

        let mut child = Command::new(&running_elf)
            .args(["-c", "echo ready; read _ || true"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn running ELF");

        let child_stdout = child.stdout.take().expect("take child stdout");
        let mut reader = BufReader::new(child_stdout);
        let mut ready_line = String::new();
        reader.read_line(&mut ready_line).expect("read ready line");
        assert_eq!(ready_line.trim(), "ready");

        // Canary: opening the actively executing ELF binary for writing must fail with
        // reverse ETXTBSY (`MAP_DENYWRITE`, `i_writecount < 0`).
        let res_open = OpenOptions::new().write(true).open(&running_elf);
        assert_matches!(
            res_open,
            Err(err) if err.kind() == io::ErrorKind::ExecutableFileBusy
        );

        // Atomic sibling staging + rename(2) must overwrite the path cleanly while the
        // original ELF process continues running on its unlinked inode.
        overwrite_fn(&running_elf).expect("atomic overwrite of live ELF must succeed");

        drop(child.stdin.take());
        let status = child.wait().expect("wait running ELF child");
        assert!(status.success());

        assert_exec_outputs(&running_elf, expected_stdout, elf_name);
        assert_no_leftover_tmp_files(dir);
    }

    /// Canary #2 + Proof #2a (Linux live-ELF reverse-[`ETXTBSY`] test): verifies an
    /// actively executing native ELF binary rejects in-place `O_WRONLY` opens with
    /// [`ErrorKind::ExecutableFileBusy`] (`MAP_DENYWRITE`, `i_writecount < 0`), then
    /// proves both [`try_copy_exec_file`] and [`try_write_exec_file`] atomically replace
    /// it with zero errors and zero leftover `.tmp` files.
    ///
    /// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
    /// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
    #[cfg(target_os = "linux")]
    #[test]
    fn test_atomic_overwrite_of_running_elf_prevents_reverse_etxtbsy() {
        let root = try_create_temp_dir().expect("create ELF canary temp dir");
        let replacement_src = root.try_join("replacement_src.sh").expect("valid child");
        fs::write(&replacement_src, b"#!/bin/sh\necho replaced-via-copy\n")
            .expect("write replacement src");
        try_set_file_executable(&replacement_src).expect("chmod replacement src");

        verify_live_elf_overwrite(
            root.as_path(),
            "running_elf_copy",
            "replaced-via-copy",
            |target| try_copy_exec_file(&replacement_src, target),
        );

        verify_live_elf_overwrite(
            root.as_path(),
            "running_elf_write",
            "replaced-via-write",
            |target| try_write_exec_file(target, b"#!/bin/sh\necho replaced-via-write\n"),
        );
    }

    /// Proof #2b (Unix same-path contention stress test): `4` writer threads (`2`
    /// [`try_copy_exec_file`] and `2` [`try_write_exec_file`]) concurrently overwrite the
    /// exact same `shared_target.sh` path between `"v1"` and `"v2"` (`256 KiB` scripts)
    /// while `4` executor threads continuously spawn it under [`ForkStorm`] load.
    #[cfg(unix)]
    #[test]
    fn test_concurrent_same_path_overwrites_and_executions_never_flake() {
        const WRITERS_PER_MODE: usize = 2;
        const EXECUTOR_THREADS: usize = 4;
        const OVERWRITES_PER_WRITER: usize = 50;

        let root = try_create_temp_dir().expect("create contention temp dir");
        let v1_payload = Arc::new(build_script_payload("v1"));
        let v2_payload = Arc::new(build_script_payload("v2"));

        let v1_src = root.try_join("v1_src.sh").expect("valid child");
        let v2_src = root.try_join("v2_src.sh").expect("valid child");
        fs::write(&v1_src, v1_payload.as_slice()).expect("write v1 src");
        fs::write(&v2_src, v2_payload.as_slice()).expect("write v2 src");
        try_set_file_executable(&v1_src).expect("chmod v1 src");
        try_set_file_executable(&v2_src).expect("chmod v2 src");

        let shared_target = root.try_join("shared_target.sh").expect("valid child");
        try_write_exec_file(&shared_target, v1_payload.as_slice())
            .expect("seed shared target");

        let storm = ForkStorm::start();
        let writers_done = Arc::new(AtomicBool::new(false));
        let execution_count = Arc::new(AtomicUsize::new(0));
        let start_barrier =
            Arc::new(Barrier::new(WRITERS_PER_MODE * 2 + EXECUTOR_THREADS + 1));

        let mut writer_handles = Vec::with_capacity(WRITERS_PER_MODE * 2);
        for _ in 0..WRITERS_PER_MODE {
            let (dst, s1, s2, barrier) = (
                shared_target.as_path_buf(),
                v1_src.as_path_buf(),
                v2_src.as_path_buf(),
                Arc::clone(&start_barrier),
            );
            writer_handles.push(thread::spawn(move || {
                barrier.wait();
                for iter in 0..OVERWRITES_PER_WRITER {
                    let src = if iter % 2 == 0 { &s1 } else { &s2 };
                    try_copy_exec_file(src, &dst)
                        .expect("concurrent same-path copy overwrite");
                }
            }));

            let (dst, b1, b2, barrier) = (
                shared_target.as_path_buf(),
                Arc::clone(&v1_payload),
                Arc::clone(&v2_payload),
                Arc::clone(&start_barrier),
            );
            writer_handles.push(thread::spawn(move || {
                barrier.wait();
                for iter in 0..OVERWRITES_PER_WRITER {
                    let bytes = if iter % 2 == 0 { &b1 } else { &b2 };
                    try_write_exec_file(&dst, bytes.as_slice())
                        .expect("concurrent same-path write overwrite");
                }
            }));
        }

        let executor_handles: Vec<_> = (0..EXECUTOR_THREADS)
            .map(|_| {
                let (dst, done, count, barrier) = (
                    shared_target.as_path_buf(),
                    Arc::clone(&writers_done),
                    Arc::clone(&execution_count),
                    Arc::clone(&start_barrier),
                );
                thread::spawn(move || {
                    barrier.wait();
                    while !done.load(Ordering::Relaxed) {
                        let output = Command::new(&dst)
                            .output()
                            .expect("concurrent same-path execution must never fail");
                        assert!(output.status.success());
                        let stdout = String::from_utf8_lossy(&output.stdout);
                        let trimmed = stdout.trim();
                        assert!(
                            trimmed == "v1" || trimmed == "v2",
                            "unexpected torn output: {trimmed:?}"
                        );
                        count.fetch_add(1, Ordering::Relaxed);
                    }
                })
            })
            .collect();

        start_barrier.wait();

        for handle in writer_handles {
            handle.join().expect("writer thread panicked");
        }
        writers_done.store(true, Ordering::Relaxed);
        for handle in executor_handles {
            handle.join().expect("executor thread panicked");
        }

        let final_out = Command::new(&shared_target)
            .output()
            .expect("final execution after writers finish");
        assert!(final_out.status.success());
        let final_stdout = String::from_utf8_lossy(&final_out.stdout);
        assert!(final_stdout.trim() == "v1" || final_stdout.trim() == "v2");

        storm.stop();
        assert!(
            execution_count.load(Ordering::Relaxed) > 0,
            "executors must run at least once during concurrent overwrites"
        );
        assert_no_leftover_tmp_files(root.as_path());
    }
}
