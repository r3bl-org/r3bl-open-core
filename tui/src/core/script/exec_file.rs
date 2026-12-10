// Copyright (c) 2024-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Executable file copying and writing hardened against Unix [`ETXTBSY`]
//! ([`ErrorKind::ExecutableFileBusy`]) races using single-threaded subprocess isolation.
//!
//! This module provides [`try_copy_exec_file`] and
//! [`try_write_exec_file`]. On Unix, both functions delegate writable file
//! creation to a short-lived, single-threaded child subprocess so the multi-threaded
//! parent process never holds a writable file descriptor to the destination file. Callers
//! can immediately spawn the resulting executable without hitting [`ETXTBSY`].
//!
//! # Why Our Codebase Hits This
//!
//! On Linux, any multi-threaded process that creates or copies an executable file and
//! then immediately spawns it can hit [`ETXTBSY`] (`"Text file busy"`) if another thread
//! calls `fork()` during the write. Under `cargo test`, many tests run concurrently as
//! threads inside a single OS process, and our codebase hits this race in two places:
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
//! 2. **Staging mock executables ([`HermeticExecContext::try_write_exec_file`]):**
//!    - Integration tests in `r3bl_tui` (`package_manager`, `hermetic_exec_context`) and
//!      `r3bl-cmdr` (`self_upgrade` `mock_toolchain`) write mock scripts or binaries
//!      (`cargo`, `rustup`, `sudo`, etc.) into a temp `PATH` directory and immediately
//!      execute them, hitting the exact same failure-to-launch race.
//!
//! In both cases, the bug lives outside our application logic: it is a failure to launch
//! caused by `cargo test`'s multi-threaded architecture interacting with the Linux
//! kernel, unrelated to how we spawn threads or how [`self_replace`] swaps a binary at
//! runtime.
//!
//! # Underlying Root Cause
//!
//! Plain [`fs::copy`] and [`fs::write`] fail with [`ETXTBSY`] (`"Text file busy"`) under
//! multi-threaded `cargo test` because four Linux behaviors interact:
//!
//! 1. **The Linux `execve()` rule:** The kernel refuses to execute any file that *any*
//!    process currently has open for writing (`inode->i_writecount > 0`), returning
//!    [`ETXTBSY`].
//! 2. **Two-step process spawning (`fork()` then `execve()`):** On Linux, spawning any
//!    command—even an unrelated parallel test running `Command::new("git")` or
//!    `/bin/sh`—happens in two syscalls: `fork()` clones `cargo test` (and blindly copies
//!    every open fd in `cargo test`'s fd table) into a new child (`Child B`), and only
//!    later does `Child B` call `execve()` to replace itself with the target binary.
//! 3. **Why [`O_CLOEXEC`] does not close the gap:** Rust's `std::fs` automatically sets
//!    [`O_CLOEXEC`] ("close on `execve()`") on every opened file, but Linux has no
//!    `O_CLOFK` ("close on `fork()`") flag. [`ETXTBSY`] therefore happens **despite**
//!    [`O_CLOEXEC`]: during the microsecond window between `fork()` and `execve()`,
//!    `Child B` accidentally holds every fd that was open in `cargo test` at the moment
//!    of `fork()` until `Child B` finishes post-fork setup (`chdir`, pipes, signal masks)
//!    and reaches `execve()`.
//! 4. **The collision between parallel threads:**
//!    - `Thread A` runs [`fs::copy`] or [`fs::write`], opening `/tmp/isolated_exe` for
//!      writing inside `cargo test` and receiving a writable file descriptor (say, `fd
//!      #76`).
//!    - `Thread B` (an unrelated parallel test in `cargo test`) calls `fork()` to spawn
//!      `Child B`; the kernel copies `fd #76` into `Child B`, which neither wants it nor
//!      knows it exists.
//!    - `Thread A` finishes writing, closes *its* copy of `fd #76`, and immediately calls
//!      `Command::new("/tmp/isolated_exe")` (`Child A`).
//!    - `Child B` is still in post-fork setup before `execve()`, so [`O_CLOEXEC`] has not
//!      fired yet. `cargo test` holds zero writable fds, yet `Child B` still holds `fd
//!      #76` (`inode->i_writecount == 1`), so `Child A`'s `execve()` fails with
//!      [`ETXTBSY`].
//!
//! ```text
//! t = 0 us   Thread A (in cargo test):
//!              fs::copy() opens /tmp/isolated_exe for WRITING
//!              -> opens writable fd (say, fd #76, O_CLOEXEC)
//!
//! t = 10 us  Thread B (another parallel test in cargo test):
//!              Command::new("/bin/sh").spawn() calls fork() -> creates Child B.
//!              Kernel copies ALL fds into Child B, INCLUDING writable fd #76!
//!              (O_CLOEXEC does NOT close it yet; it fires only at execve().)
//!
//! t = 15 us  Thread A:
//!              Finishes fs::copy() and closes fd #76 in cargo test.
//!              cargo test holds ZERO writable fds now.
//!              Child B is still doing post-fork setup (pipes/env/chdir) or
//!              preempted by the scheduler, so Child B STILL holds writable fd #76!
//!
//! t = 16 us  Thread A:
//!              Calls Command::new("/tmp/isolated_exe").output() -> forks Child A ->
//!              Child A calls execve("/tmp/isolated_exe").
//!              Kernel checks inode->i_writecount: "Does ANY process hold a writable fd?"
//!              YES, Child B still holds fd #76 -> Kernel returns ETXTBSY!
//!
//! t = 30 us  Child B:
//!              Finally calls execve("/bin/sh") -> O_CLOEXEC fires and closes fd #76
//!              (14 us too late).
//! ```
//!
//! Upstream tracking:
//! - [`rust-lang/rust#114554`]: `Command::spawn` on a newly written file racing with
//!   itself ([`ETXTBSY`]) on Unix.
//! - [`golang/go#22315`]: Go counterpart for the same Linux multi-threaded `fork()` and
//!   [`ETXTBSY`] kernel behavior.
//!
//! # How Subprocess Isolation Solves It
//!
//! On Unix, [`try_copy_exec_file`] and
//! [`try_write_exec_file`] never open `destination_file_path` for writing
//! inside the multi-threaded parent process:
//!
//! 1. **Single-threaded writer subprocess:**
//!    - [`try_copy_exec_file`] runs POSIX `/bin/cp -pf -- <src> <dst>`
//!      (using the hardcoded canonical path so a mutated `PATH` cannot shadow it).
//!    - [`try_write_exec_file`] runs `/bin/sh -c 'exec /bin/cat > "$1"'
//!      try_write_exec_file <dst>` and streams `content_bytes` over `stdin` (`exec`
//!      replaces `/bin/sh` with `/bin/cat` so no inner child process is forked, hardcoding
//!      `/bin/cat` prevents `PATH` shadowing, and passing `<dst>` via `argv` avoids shell
//!      quoting pitfalls).
//!    - Because the writer subprocess is strictly single-threaded, no concurrent `fork()`
//!      can ever inherit its writable fd for `destination_file_path`.
//! 2. **Natural [`stdin`] pipe drain (write path):**
//!    - If another thread in `cargo test` calls `fork()` while the parent still holds the
//!      write end of the child's [`stdin`] pipe, `Child B` inherits only the pipe write
//!      end, never `destination_file_path`. `cat` simply waits microseconds for [`EOF`]
//!      until `Child B` crosses `execve()`, closes `destination_file_path`, and exits.
//! 3. **Kernel exit ordering guarantees `i_writecount == 0`:**
//!    - In Linux `kernel/exit.c`, `do_exit()` executes `exit_files()` (closing every open
//!      fd and running `__fput()` through `put_write_access(inode)`) and
//!      `exit_task_work()` **before** `exit_notify()` marks the child reapable for
//!      `waitpid()`.
//!    - By the instant `wait_with_output()` or `output()` returns in the parent,
//!      `inode->i_writecount` is guaranteed to be `0`.
//!
//! Replaying the same race with subprocess isolation:
//!
//! ```text
//! t = 0 us   Thread A (in cargo test):
//!              Spawns single-threaded helper subprocess (cp or sh/cat) for /tmp/isolated_exe.
//!              Parent holds ZERO writable fds to /tmp/isolated_exe.
//!
//! t = 10 us  Thread B (another parallel test in cargo test):
//!              Command::new("/bin/sh").spawn() calls fork() -> creates Child B.
//!              Child B inherits parent fds (NONE of which point to /tmp/isolated_exe!).
//!
//! t = 15 us  Helper subprocess (single-threaded):
//!              Finishes writing /tmp/isolated_exe, closes its fd, and exits.
//!              Linux do_exit() runs exit_files() -> __fput() -> put_write_access(inode)
//!              (inode->i_writecount drops 1 -> 0), THEN calls exit_notify().
//!
//! t = 16 us  Thread A:
//!              waitpid() returns. ZERO writable fds exist anywhere on the system.
//!              Command::new("/tmp/isolated_exe").output() -> execve() SUCCEEDS!
//! ```
//!
//! This eliminates [`ETXTBSY`] at the root cause with zero `unsafe`, zero sleeps or
//! retries, and zero filesystem-specific quirks (working across `tmpfs`, `ext4`, `btrfs`,
//! `FUSE`, `NFS`, and containers). It protects every downstream caller automatically,
//! including indirect `PATH` lookups and third-party `portable-pty` (`forkpty()`) spawns
//! via [`HermeticExecContext::try_write_exec_file`]. On Windows (`#[cfg(not(unix))]`),
//! there is no `fork()`, so both helpers delegate directly to plain [`fs::copy`] and
//! [`fs::write`].
//!
//! # Rejected Alternatives
//!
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
//! - **Bounded [`ErrorKind::ExecutableFileBusy`] retry loop at spawn sites:** Polls
//!   around the symptom rather than fixing file creation, and cannot protect indirect
//!   spawns via `PATH` or `portable-pty`.
//! - **Global spawn `Mutex` around `Command`:** Fragile because any single unwrapped
//!   `Command::spawn` or `portable-pty` `forkpty()` reintroduces the race.
//! - **`#[serial]` on tests that copy executables:** Does not stop unrelated non-serial
//!   tests in the same binary from calling `fork()`.
//!
//! [`EOF`]: https://en.wikipedia.org/wiki/End-of-file
//! [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
//! [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
//! [`flock(2)`]: https://man7.org/linux/man-pages/man2/flock.2.html
//! [`fs::copy`]: std::fs::copy
//! [`fs::write`]: std::fs::write
//! [`golang/go#22315`]: https://github.com/golang/go/issues/22315
//! [`HermeticExecContext::try_write_exec_file`]:
//!     crate::HermeticExecContext::try_write_exec_file
//! [`O_CLOEXEC`]:
//!     https://linuxvox.com/blog/when-should-i-use-o-cloexec-when-i-open-file-in-linux/
//! [`rust-lang/rust#114554`]: https://github.com/rust-lang/rust/issues/114554
//! [`self_replace`]: https://docs.rs/self-replace
//! [`stdin`]: std::io::stdin
//! [`TempDir`]: crate::TempDir
//! [`try_copy_exec_file`]: crate::try_copy_exec_file
//! [`try_write_exec_file`]: crate::try_write_exec_file

use std::{io, path::Path};

/// Copies an executable file from `source_file_path` to `destination_file_path` so the
/// caller can immediately spawn `destination_file_path` without hitting Unix [`ETXTBSY`]
/// ([`ErrorKind::ExecutableFileBusy`]).
///
/// See the [module-level documentation] for the full root-cause analysis, kernel exit
/// ordering proof, design choices, and upstream issue links.
///
/// # Cross-Platform Behavior
///
/// - 🐧 **Linux** & 🍎 **macOS**: Invokes `/bin/cp -pf --` (`-p` preserves executable
///   mode bits, `-f` overwrites an existing destination, `--` terminates option parsing)
///   in a single-threaded subprocess so the parent never holds a writable descriptor to
///   `destination_file_path` and `inode->i_writecount == 0` is guaranteed when
///   `waitpid()` returns. The canonical `/bin/cp` path is hardcoded so a mutated or
///   corrupted `PATH` cannot shadow the system binary.
/// - 🪟 **Windows**: Delegates directly to [`fs::copy`], as Windows does not use `fork()`
///   and does not exhibit the Unix [`ETXTBSY`] fd-inheritance race.
///
/// # Errors
///
/// Returns any [`io::Error`] produced when `/bin/cp` exits non-zero on Unix or when
/// [`fs::copy`] fails on Windows (for example, when `source_file_path` does not exist).
///
/// # Panics
///
/// On Unix, panics loudly if spawning `/bin/cp` fails (for example, on non-FHS systems
/// such as NixOS or minimal containers where `/bin/cp` does not exist).
///
/// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
/// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
/// [`fs::copy`]: std::fs::copy
/// [module-level documentation]: mod@self
pub fn try_copy_exec_file(
    source_file_path: impl AsRef<Path>,
    destination_file_path: impl AsRef<Path>,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::process::Command;

        // Flags:
        // - `-p`: preserve file mode bits so the copy stays executable.
        // - `-f`: force-replace an existing destination file cleanly.
        // - `--`: end option parsing so paths starting with `-` are treated as filenames.
        //
        // Why this eliminates ETXTBSY: the multi-threaded parent never opens
        // `destination_file_path` for writing (so concurrent `fork()`s cannot inherit a
        // writable fd), `/bin/cp` is single-threaded, and `.output()` (`waitpid()`) only
        // returns after Linux `do_exit()` finishes `exit_files()` -> `__fput()` ->
        // `put_write_access(inode)` (`i_writecount == 0`).
        let output = Command::new("/bin/cp")
            .args(["-pf", "--"])
            .arg(source_file_path.as_ref())
            .arg(destination_file_path.as_ref())
            .output()
            .unwrap_or_else(|err| {
                panic!("failed to spawn `/bin/cp` (required Unix system binary): {err}")
            });

        if !output.status.success() {
            return Err(io::Error::other(format!(
                "/bin/cp failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }

        ok!()
    }

    #[cfg(not(unix))]
    {
        std::fs::copy(source_file_path.as_ref(), destination_file_path.as_ref())?;
        ok!()
    }
}

/// Writes executable `content_bytes` to `destination_file_path` so the caller can
/// immediately spawn `destination_file_path` without hitting Unix [`ETXTBSY`]
/// ([`ErrorKind::ExecutableFileBusy`]).
///
/// See the [module-level documentation] for the full root-cause analysis, kernel exit
/// ordering proof, design choices, and upstream issue links. Callers on Unix still need
/// to mark `destination_file_path` executable (for example, via
/// [`try_set_file_executable`], which uses `chmod(2)` and never opens a writable file
/// descriptor).
///
/// # Cross-Platform Behavior
///
/// - 🐧 **Linux** & 🍎 **macOS**: Streams `content_bytes` over [`stdin`] into a
///   single-threaded `/bin/sh -c 'exec /bin/cat > "$1"' try_write_exec_file <dst>`
///   subprocess so the parent never holds a writable descriptor to
///   `destination_file_path`. Both `/bin/sh` and `/bin/cat` are hardcoded so a mutated
///   `PATH` cannot shadow them.
/// - 🪟 **Windows**: Delegates directly to [`fs::write`].
///
/// # Errors
///
/// Returns any [`io::Error`] produced while spawning `/bin/sh`, writing `content_bytes`,
/// or creating `destination_file_path` (for example, when the parent directory does not
/// exist or the destination is a directory).
///
/// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
/// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
/// [`fs::write`]: std::fs::write
/// [`stdin`]: std::io::stdin
/// [`try_set_file_executable`]: crate::try_set_file_executable
/// [module-level documentation]: mod@self
pub fn try_write_exec_file(
    destination_file_path: impl AsRef<Path>,
    content_bytes: impl AsRef<[u8]>,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::{io::Write,
                  process::{Command, Stdio}};

        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                r#"exec /bin/cat > "$1""#,
                // Assigned to `$0` (command name shown in `/bin/sh` error messages) so
                // `destination_file_path` lands in `$1`.
                "try_write_exec_file",
            ])
            .arg(destination_file_path.as_ref())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| {
                io::Error::new(err.kind(), format!("failed to spawn `/bin/sh`: {err}"))
            })?;

        // Write all bytes and drop stdin immediately so `cat` observes EOF. Ignore
        // `BrokenPipe` because `/bin/sh` exits before reading stdin if opening `"$1"`
        // fails (e.g., nonexistent parent directory), and `wait_with_output()` below
        // surfaces the real error.
        if let Some(mut stdin) = child.stdin.take() {
            match stdin.write_all(content_bytes.as_ref()) {
                Ok(()) => {}
                Err(err) if err.kind() == io::ErrorKind::BrokenPipe => {}
                Err(err) => {
                    drop(stdin);
                    let _unused = child.wait();
                    return Err(err);
                }
            }
        }

        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "try_write_exec_file subprocess failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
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
    use crate::{try_create_temp_dir, try_set_file_executable};
    use std::{assert_matches, fs};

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
            use std::os::unix::fs::PermissionsExt;

            let perms = fs::metadata(&destination_file)
                .expect("metadata dst")
                .permissions();
            assert_eq!(perms.mode() & 0o777, 0o755);

            let output = std::process::Command::new(&destination_file)
                .output()
                .expect("spawn copied executable");
            assert!(output.status.success());
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "copied-ok");
        }

        // Missing source file must return an error.
        let missing_src = root.try_join("does_not_exist.sh").expect("valid child");
        let unused_dst = root.try_join("unused_dst.sh").expect("valid child");
        let result = try_copy_exec_file(&missing_src, &unused_dst);
        #[cfg(unix)]
        assert_matches!(
            result,
            Err(err)
                if err.kind() == io::ErrorKind::Other
                    && err.to_string().starts_with("/bin/cp failed")
        );
        #[cfg(not(unix))]
        assert_matches!(result, Err(err) if err.kind() == io::ErrorKind::NotFound);
    }

    #[test]
    fn test_try_write_exec_file() {
        let root = try_create_temp_dir().expect("create temp dir");
        let destination_file = root.try_join("written_script.sh").expect("valid child");
        let payload = b"#!/bin/sh\necho written-ok\n";

        try_write_exec_file(&destination_file, payload)
            .expect("write executable via subprocess");
        try_set_file_executable(&destination_file).expect("chmod dst");

        assert_eq!(fs::read(&destination_file).expect("read dst"), payload);

        #[cfg(unix)]
        {
            let output = std::process::Command::new(&destination_file)
                .output()
                .expect("spawn written executable");
            assert!(output.status.success());
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "written-ok");
        }

        // Writing into a nonexistent parent directory must return an error.
        let missing_dir_dst = root
            .try_join("missing_parent/script.sh")
            .expect("valid child");
        let result = try_write_exec_file(&missing_dir_dst, payload);
        #[cfg(unix)]
        assert_matches!(
            result,
            Err(err)
                if err.kind() == io::ErrorKind::Other
                    && err
                        .to_string()
                        .starts_with("try_write_exec_file subprocess failed")
        );
        #[cfg(not(unix))]
        assert_matches!(result, Err(err) if err.kind() == io::ErrorKind::NotFound);
    }

    /// High-contention Unix stress test: hammers `fork()`/`execve()` from background
    /// threads in the same process while worker threads repeatedly copy and write 64 KiB
    /// scripts via [`try_copy_exec_file`] and
    /// [`try_write_exec_file`] and immediately execute them.
    ///
    /// Without subprocess isolation, plain `fs::copy` and `fs::write` reliably hit
    /// [`ETXTBSY`] ([`ErrorKind::ExecutableFileBusy`]) under this storm on Linux.
    ///
    /// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
    /// [`ETXTBSY`]: https://man7.org/linux/man-pages/man2/execve.2.html#ERRORS
    #[cfg(unix)]
    #[test]
    fn test_subprocess_prevents_etxtbsy_under_concurrent_fork_storm() {
        use std::{process::{Command, Stdio},
                  sync::{Arc, Barrier,
                         atomic::{AtomicBool, AtomicUsize, Ordering}},
                  thread};

        const FORK_STORM_THREADS: usize = 8;
        const WRITER_THREADS: usize = 4;
        const ITERATIONS_PER_WORKER: usize = 50;

        let root = try_create_temp_dir().expect("create temp dir");

        // Build a ~64 KiB shell script so each write/copy exercises realistic multi-page
        // I/O under concurrent `fork()` pressure.
        let mut payload = Vec::with_capacity(64 * 1024 + 64);
        payload.extend_from_slice(b"#!/bin/sh\n");
        let comment_line =
            b"# padding padding padding padding padding padding padding padding\n";
        while payload.len() < 64 * 1024 {
            payload.extend_from_slice(comment_line);
        }
        payload.extend_from_slice(b"echo ok\n");
        let payload = Arc::new(payload);

        let source_file = root.try_join("storm_source.sh").expect("valid child");
        fs::write(&source_file, payload.as_slice()).expect("write source");
        try_set_file_executable(&source_file).expect("chmod source");

        let stop_storm = Arc::new(AtomicBool::new(false));
        let total_storm_spawns = Arc::new(AtomicUsize::new(0));
        // Synchronize storm threads + main thread so the fork storm is active before
        // any writer thread begins creating executables.
        let start_barrier = Arc::new(Barrier::new(FORK_STORM_THREADS + 1));

        let storm_handles: Vec<_> = (0..FORK_STORM_THREADS)
            .map(|_| {
                let (stop, spawns, barrier) = (
                    Arc::clone(&stop_storm),
                    Arc::clone(&total_storm_spawns),
                    Arc::clone(&start_barrier),
                );
                let cwd = root.as_path().to_path_buf();
                thread::spawn(move || {
                    barrier.wait();
                    while !stop.load(Ordering::Relaxed) {
                        let status = Command::new("/bin/sh")
                            .args(["-c", ":"])
                            .current_dir(&cwd)
                            .stdin(Stdio::null())
                            .stdout(Stdio::null())
                            .stderr(Stdio::null())
                            .status()
                            .expect("spawn /bin/sh in fork storm");
                        assert!(status.success());
                        spawns.fetch_add(1, Ordering::Relaxed);
                    }
                })
            })
            .collect();

        start_barrier.wait();

        let writer_handles: Vec<_> = (0..WRITER_THREADS)
            .map(|tid| {
                let (dir, src, bytes) = (
                    root.as_path().to_path_buf(),
                    source_file.as_path().to_path_buf(),
                    Arc::clone(&payload),
                );
                thread::spawn(move || {
                    for iter in 0..ITERATIONS_PER_WORKER {
                        let copied = dir.join(format!("copied_{tid}_{iter}.sh"));
                        try_copy_exec_file(&src, &copied)
                            .expect("copy executable via subprocess");
                        assert_exec_outputs_ok(&copied, "copied", tid, iter);
                        fs::remove_file(&copied).expect("remove copied executable");

                        let written = dir.join(format!("written_{tid}_{iter}.sh"));
                        try_write_exec_file(&written, bytes.as_slice())
                            .expect("write executable via subprocess");
                        try_set_file_executable(&written)
                            .expect("chmod written executable");
                        assert_exec_outputs_ok(&written, "written", tid, iter);
                        fs::remove_file(&written).expect("remove written executable");
                    }
                })
            })
            .collect();

        for handle in writer_handles {
            handle.join().expect("writer thread panicked");
        }
        stop_storm.store(true, Ordering::Relaxed);
        for handle in storm_handles {
            handle.join().expect("storm thread panicked");
        }

        assert!(
            total_storm_spawns.load(Ordering::Relaxed) > 0,
            "fork storm must execute at least one subprocess"
        );
    }

    #[cfg(unix)]
    fn assert_exec_outputs_ok(path: &Path, label: &str, tid: usize, iter: usize) {
        let output = std::process::Command::new(path)
            .output()
            .unwrap_or_else(|err| {
                panic!(
                    "spawn {label} executable failed on tid={tid} iter={iter} \
                     (kind={:?}): {err}",
                    err.kind()
                )
            });
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "ok");
    }
}
