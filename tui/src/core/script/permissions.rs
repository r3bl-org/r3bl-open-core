// Copyright (c) 2024-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use std::{fs, io,
          path::{Path, PathBuf}};

/// Error returned by [`set_permission`] and [`try_set_file_executable`] when inspecting
/// metadata or updating file mode bits fails.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum FilePermissionsError {
    /// Failed to query filesystem metadata for `path`.
    #[error("Failed to read metadata for '{}'", path.display())]
    MetadataReadFailed {
        /// Target path passed to [`fs::metadata`].
        path: PathBuf,

        /// Underlying OS I/O error.
        #[source]
        src_err: std::io::Error,
    },

    /// Target `path` exists on disk, and is not a regular file (e.g., a directory).
    #[error("Path is not a regular file: '{}'", path.display())]
    NotARegularFile {
        /// Non-file path rejected by [`try_set_file_executable`].
        path: PathBuf,
    },

    /// Failed to apply Unix mode bits (`mode`) to `path`.
    #[error("Failed to set permissions ({mode:#o}) on '{}'", path.display())]
    SetPermissionsFailed {
        /// Target path passed to [`fs::set_permissions`].
        path: PathBuf,

        /// Requested Unix permission mode (e.g., `0o755`).
        mode: u32,

        /// Underlying OS I/O error.
        #[source]
        src_err: std::io::Error,
    },
}

/// This is noop on Windows because Windows does not use the same permission model as
/// Unix-like systems. It is determined by file extension and ACLs (Access Control Lists).
///
/// # Errors
///
/// This function never returns an error on Windows.
#[cfg(target_os = "windows")]
pub fn set_permission(
    _file: impl AsRef<Path>,
    _mode: u32,
) -> Result<(), FilePermissionsError> {
    ok!()
}

/// # Errors
///
/// Returns [`FilePermissionsError::SetPermissionsFailed`] if:
/// - The file does not exist
/// - Insufficient permissions to change the file mode
/// - I/O error occurs while setting permissions
#[cfg(not(target_os = "windows"))]
pub fn set_permission(
    file: impl AsRef<Path>,
    mode: u32,
) -> Result<(), FilePermissionsError> {
    use std::{fs::Permissions, os::unix::fs::PermissionsExt};
    let path = file.as_ref();
    fs::set_permissions(path, Permissions::from_mode(mode)).map_err(|src_err| {
        FilePermissionsError::SetPermissionsFailed {
            path: path.to_path_buf(),
            mode,
            src_err,
        }
    })
}

/// Sets the file at the specified path to be executable by owner, group, and others.
/// - `bash` equivalent: `chmod +x file`
/// - Eg: `set_file_executable("some_file.sh")`
/// - The `file` must exist and be a file (not a directory).
///
/// # Errors
///
/// Returns [`FilePermissionsError`] if:
/// - The file does not exist ([`FilePermissionsError::MetadataReadFailed`])
/// - The path points to a directory instead of a file
///   ([`FilePermissionsError::NotARegularFile`])
/// - Insufficient permissions or I/O error occurs while setting permissions
///   ([`FilePermissionsError::SetPermissionsFailed`])
pub fn try_set_file_executable(
    file: impl AsRef<Path>,
) -> Result<(), FilePermissionsError> {
    let file = file.as_ref();
    let metadata = fs::metadata(file).map_err(|src_err| {
        FilePermissionsError::MetadataReadFailed {
            path: file.to_path_buf(),
            src_err,
        }
    })?;

    if !metadata.is_file() {
        return Err(FilePermissionsError::NotARegularFile {
            path: file.to_path_buf(),
        });
    }

    // Set execute permissions for owner, group, and others on this file. 755 means:
    // - 7 (owner): read (4) + write (2) + execute (1) = 7 (rwx)
    // - 5 (group): read (4) + execute (1) = 5 (r-x)
    // - 5 (others): read (4) + execute (1) = 5 (r-x)
    set_permission(file, 0o755)
}

/// Copies an executable file from `source_file` to `destination_file` while draining any
/// concurrent Unix `fork()` file descriptor inheritance before returning so the caller
/// can immediately spawn `destination_file` without hitting `ETXTBSY`
/// ([`ErrorKind::ExecutableFileBusy`]).
///
/// This function is the canonical reference for our `ETXTBSY` hardening. Its companion
/// [`try_write_exec_file_using_flock2`] applies the exact same mechanism when writing raw
/// executable bytes (used by [`HermeticExecContext::try_write_exec_file`]).
///
/// # Why Our Codebase Hits This
///
/// On Linux, any multi-threaded process that creates or copies an executable file and
/// then immediately spawns it can hit `ETXTBSY` (`"Text file busy"`) if another thread
/// calls `fork()` **during** the write (which happens as a result of the operation to
/// copy or create the executable file). Under `cargo test` (which runs many tests
/// concurrently as threads inside a single OS process), our codebase hits this in two
/// places:
///
/// 1. **Testing [`self_replace`] in isolation**
///   - This happens in test code in `r3bl-cmdr` crate's `self_upgrade` module.
///   - Because [`self_replace`] overwrites the currently running binary on disk, the test
///     cannot let it clobber `cargo test`'s own test binary. To avoid this, the test
///     copies `env::current_exe()` into a [`TempDir`] folder as `isolated_exe` and
///     immediately calls `Command::new(&isolated_exe)` to run the destructive swap in
///     isolation.
///   - Once the original executable is copied to `isolated_exe`, even before
///     `isolated_exe` ever starts (long before it could enter or invoke
///     [`self_replace`]), `Command::new(&isolated_exe)` **might fail to launch** with
///     `ETXTBSY` on the attempt to execute the freshly copied binary. This leads to flaky
///     tests.
/// 2. **Staging mock executables ([`HermeticExecContext::try_write_exec_file`]):**
///    - This happens in test code in `r3bl_tui` (`package_manager`,
///      `hermetic_exec_context`) and `r3bl-cmdr` (`self_upgrade` `mock_toolchain`).
///    - Integration tests write fake CLI scripts/binaries (`cargo`, `rustup`, `sudo`,
///      etc.) into a temp `PATH` directory and immediately execute them, hitting the exact
///      same failure-to-launch race.
///
/// In both cases, the bug lives entirely outside our code — it is a failure to launch
/// caused by `cargo test`'s multi-threaded architecture colliding with the Linux kernel,
/// unrelated to how we spawn threads or to [`self_replace`] swapping a binary at runtime.
///
/// # Underlying Root Cause (`cargo test` + Linux Kernel Interaction)
///
/// - **What triggered the problem (old code):** Plain [`fs::copy`] / [`fs::write`] open
///   `destination_file` for writing, write the bytes, close our fd, and **immediately
///   return** without waiting for any concurrently `fork()`-ed child to reach `execve()`.
/// - **Why [`O_CLOEXEC`] isn't enough by itself:** Linux has no `O_CLOFK`
///   ("close-on-`fork`") flag — only [`O_CLOEXEC`] ("close-on-`execve`"). Rust's
///   `std::fs` sets [`O_CLOEXEC`] on every opened file automatically (both plain
///   [`fs::copy`] / [`fs::write`] and [`File::create`]), so **every** writable `open()`
///   in a multi-threaded process can temporarily be inherited by a `fork()`-ed child
///   until that child reaches `execve()`.
/// - **What we changed it to (new code):** Instead of returning immediately, we open via
///   [`File::create`], hold an exclusive [`File::lock`] (`flock(2)`) during the write,
///   drop without calling [`File::unlock`], and wait on a read-only [`File::open`] +
///   [`File::lock`] barrier until every forked child crosses `execve()` and lets
///   [`O_CLOEXEC`] close its inherited writable fd.
///
/// When `ETXTBSY` (`"Text file busy"`) fires with plain [`fs::copy`] / [`fs::write`], the
/// parent (`cargo test`) is no longer holding the writable file descriptor — an unrelated
/// **Child B** is, inside the microsecond window between `fork()` and `execve()`:
///
/// ```text
/// t = 0 µs   Thread A (in cargo test):
///              fs::copy() opens /tmp/isolated_exe for WRITING -> fd #7 (O_CLOEXEC)
///
/// t = 10 µs  Thread B (another parallel test in cargo test):
///              Command::new("/bin/sh").spawn() calls fork() -> creates Child B.
///              Kernel copies ALL fds into Child B, INCLUDING writable fd #7!
///              (O_CLOEXEC does NOT close it yet — it fires only at execve().)
///
/// t = 15 µs  Thread A:
///              Finishes fs::copy() and closes fd #7 in cargo test.
///              cargo test holds ZERO writable fds now.
///              Child B is still doing post-fork setup (pipes/env/chdir) or
///              preempted by the scheduler, so Child B STILL holds writable fd #7!
///
/// t = 16 µs  Thread A:
///              Calls Command::new("/tmp/isolated_exe").output() -> forks Child A ->
///              Child A calls execve("/tmp/isolated_exe").
///              Kernel checks the inode: "Does ANY process hold a writable fd?"
///              YES — Child B still holds fd #7! -> Kernel returns ETXTBSY!
///
/// t = 30 µs  Child B:
///              Finally calls execve("/bin/sh") -> O_CLOEXEC fires and closes fd #7
///              (14 µs too late!).
/// ```
///
/// Upstream tracking:
/// - [`rust-lang/rust#114554`]: `Command::spawn` on a newly written file racing with
///   itself (`ETXTBSY`) on Unix.
/// - [`golang/go#22315`]: Go counterpart for the same Linux multi-threaded `fork()` +
///   `ETXTBSY` kernel behavior.
///
/// # How the `flock(2)` Drain Solves It
///
/// [`File::lock`] maps to [`flock(2)`] on Unix, where the lock attaches to the kernel's
/// **open file description** (shared across `fork()`) and stays held until every
/// inherited file descriptor closes:
///
/// 1. **Write under lock:** Open `destination_file` for writing via [`File::create`],
///    acquire an exclusive lock via [`File::lock`], copy bytes and permissions
///    (`fchmod`), then drop the writable handle **without calling [`File::unlock`]**.
///    Dropping closes only our descriptor; any racing child keeps the lock alive until
///    its `execve()` closes the inherited [`O_CLOEXEC`] descriptor.
/// 2. **Drain with a read-only lock barrier:** Reopen `destination_file` read-only via
///    [`File::open`] (a distinct open file description) and call [`File::lock`]. The
///    kernel blocks for the exact microseconds until every racing child finishes
///    `execve()`.
/// 3. **Return ready to spawn:** Drop the read-only handle. No writable descriptor
///    remains anywhere (even if another thread forked during step 2, the read-only handle
///    never triggers `ETXTBSY`).
///
/// Replaying the same race with the `flock(2)` barrier (`OFD` = kernel open file
/// description):
///
/// ```text
/// t = 0 µs   Thread A (Step 1 — Write under lock):
///              File::create() -> fd #7 -> OFD #1 (writable, O_CLOEXEC, refcount = 1).
///              File::lock() attaches flock(LOCK_EX) to OFD #1.
///              Thread A copies bytes and fchmod permissions.
///
/// t = 10 µs  Thread B (another parallel test in cargo test):
///              Command::new("/bin/sh").spawn() calls fork() -> creates Child B.
///              Child B inherits fd #7 -> SAME OFD #1 (refcount = 2, LOCK_EX held).
///              (Even if fork() ran before File::lock(), Child B still shares OFD #1!)
///
/// t = 15 µs  Thread A:
///              Drops writable handle WITHOUT calling File::unlock().
///              Thread A's fd #7 closes -> OFD #1 refcount drops 2 -> 1.
///              Child B still holds fd #7, so OFD #1 and its LOCK_EX stay ALIVE!
///
/// t = 16 µs  Thread A (Step 2 — Read-only lock barrier):
///              File::open() -> fd #8 -> brand-new OFD #2 (READ-ONLY).
///              File::lock() requests flock(LOCK_EX) on OFD #2.
///              Kernel sees OFD #1 still holds LOCK_EX -> BLOCKS Thread A here!
///
/// t = 30 µs  Child B:
///              Calls execve("/bin/sh") -> O_CLOEXEC closes Child B's fd #7 ->
///              OFD #1 refcount hits 0 -> writable OFD #1 and LOCK_EX vanish!
///              Kernel immediately wakes Thread A and grants LOCK_EX on OFD #2.
///
/// t = 30.1µs Thread A (Step 3 — Return ready to spawn):
///              Drops read-only handle (fd #8 / OFD #2). ZERO writable fds remain!
///              (If Thread C forked during Step 2, OFD #2 is READ-ONLY -> no ETXTBSY.)
///
/// t = 31 µs  Thread A:
///              Command::new("/tmp/isolated_exe").output() -> execve() SUCCEEDS!
/// ```
///
/// # Design Choices & Rejected Alternatives
///
/// - **Chosen: [`File::lock`] (`flock(2)`) drain**
///   - Deterministic, zero `unsafe`, zero sleeps or retries, and immune to unrelated
///     tests or third-party `forkpty()` calls.
/// - **Rejected alternatives:**
///   - **Bounded [`ErrorKind::ExecutableFileBusy`] retry loop**: Polls and sleeps around
///     the symptom rather than draining the kernel race cleanly.
///   - **Global spawn `Mutex` around `Command`**: Fragile because any single unwrapped
///     `Command::spawn` or `portable-pty` `forkpty()` reintroduces the race.
///   - **`#[serial]` on tests that copy executables**: Does not stop unrelated non-serial
///     tests in the same binary from calling `fork()`.
///   - **Copy in a separate helper subprocess**: Requires extra cross-platform plumbing
///     (no `cp` binary on Windows).
///
/// # Cross-Platform Behavior
///
/// - 🐧 **Linux** & 🍎 **macOS**: Copies bytes and permissions under [`File::lock`] and
///   drains inherited writable descriptors via a read-only [`File::lock`] barrier.
/// - 🪟 **Windows**: Delegates directly to [`fs::copy`], as Windows does not use `fork()`
///   and does not exhibit the Unix `ETXTBSY` fd-inheritance race.
///
/// # Errors
///
/// Returns any [`io::Error`] produced while opening `source_file`, creating or locking
/// `destination_file`, copying bytes, or applying permissions.
///
/// [`ErrorKind::ExecutableFileBusy`]: std::io::ErrorKind::ExecutableFileBusy
/// [`File::create`]: std::fs::File::create
/// [`File::lock`]: std::fs::File::lock
/// [`File::open`]: std::fs::File::open
/// [`File::unlock`]: std::fs::File::unlock
/// [`flock(2)`]: https://man7.org/linux/man-pages/man2/flock.2.html
/// [`fs::copy`]: std::fs::copy
/// [`fs::write`]: std::fs::write
/// [`golang/go#22315`]: https://github.com/golang/go/issues/22315
/// [`HermeticExecContext::try_write_exec_file`]:
///     crate::HermeticExecContext::try_write_exec_file
/// [`O_CLOEXEC`]:
///     https://linuxvox.com/blog/when-should-i-use-o-cloexec-when-i-open-file-in-linux/
/// [`rust-lang/rust#114554`]: https://github.com/rust-lang/rust/issues/114554
/// [`self_replace`]: https://docs.rs/self-replace
/// [`TempDir`]: crate::TempDir
/// [`try_write_exec_file_using_flock2`]: crate::try_write_exec_file_using_flock2
pub fn try_copy_exec_file_using_flock2(
    source_file: impl AsRef<Path>,
    destination_file: impl AsRef<Path>,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        let mut src_file = fs::File::open(source_file.as_ref())?;
        let perms = src_file.metadata()?.permissions();
        try_create_exec_file_with_flock2_drain(destination_file.as_ref(), |dst_file| {
            io::copy(&mut src_file, dst_file)?;
            dst_file.set_permissions(perms)
        })
    }

    #[cfg(not(unix))]
    {
        fs::copy(source_file.as_ref(), destination_file.as_ref())?;
        Ok(())
    }
}

/// Writes executable `bytes` to `destination_file` while draining any concurrent Unix
/// `fork()` file descriptor inheritance before returning so the caller can immediately
/// spawn `destination_file` without hitting `ETXTBSY`.
///
/// See [`try_copy_exec_file_using_flock2`] for the full root-cause analysis, `flock(2)`
/// drain proof, design choices, and upstream issue links. Note that callers on Unix still
/// need to mark `destination_file` executable (for example, via
/// [`try_set_file_executable`], which uses `chmod(2)` and never opens a writable file
/// descriptor).
///
/// # Cross-Platform Behavior
///
/// - 🐧 **Linux** & 🍎 **macOS**: Writes bytes under [`File::lock`] and drains inherited
///   writable descriptors via a read-only [`File::lock`] barrier.
/// - 🪟 **Windows**: Delegates directly to [`fs::write`].
///
/// # Errors
///
/// Returns any [`io::Error`] produced while creating, locking, or writing
/// `destination_file`.
///
/// [`File::lock`]: std::fs::File::lock
/// [`fs::write`]: std::fs::write
/// [`try_copy_exec_file_using_flock2`]: crate::try_copy_exec_file_using_flock2
/// [`try_set_file_executable`]: crate::try_set_file_executable
pub fn try_write_exec_file_using_flock2(
    destination_file: impl AsRef<Path>,
    bytes: impl AsRef<[u8]>,
) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        try_create_exec_file_with_flock2_drain(destination_file.as_ref(), |dst_file| {
            dst_file.write_all(bytes.as_ref())
        })
    }

    #[cfg(not(unix))]
    {
        fs::write(destination_file.as_ref(), bytes.as_ref())
    }
}

/// Creates and writes `destination_file` under an exclusive `flock(2)` lock, then drains
/// inherited writable descriptors via a read-only `flock(2)` barrier.
///
/// This is the shared Unix primitive backing [`try_copy_exec_file_using_flock2`] and
/// [`try_write_exec_file_using_flock2`].
#[cfg(unix)]
fn try_create_exec_file_with_flock2_drain(
    destination_file: &Path,
    write_and_configure: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let mut dst_file = fs::File::create(destination_file)?;
    // Acquire exclusive `flock(2)` on this open file description so any concurrent
    // `fork()` inherits a locked open file description.
    dst_file.lock()?;
    write_and_configure(&mut dst_file)?;
    // Drop `dst_file` WITHOUT calling `.unlock()` so the kernel keeps the lock alive
    // until every forked child's `execve()` closes its inherited `O_CLOEXEC` fd.
    drop(dst_file);

    // Reopen as a distinct read-only open file description and acquire `LOCK_EX` to block
    // for the exact microseconds until every racing child finishes `execve()`.
    let ro_file = fs::File::open(destination_file)?;
    ro_file.lock()?;
    drop(ro_file);
    Ok(())
}

#[cfg(test)]
mod tests_permissions {
    use super::*;
    use crate::try_create_temp_dir;

    /// This is noop on Windows because Windows does not use the same permission model as
    /// Unix-like systems. It is determined by file extension and ACLs (Access Control
    /// Lists).
    #[cfg(target_os = "windows")]
    pub fn assert_permissions(_permissions: &std::fs::Permissions, _mode: u32) {}

    #[cfg(not(target_os = "windows"))]
    /// # Panics
    ///
    /// Panics if the permissions do not match the expected mode.
    pub fn assert_permissions(permissions: &std::fs::Permissions, expected: u32) {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(permissions.mode() & 0o777, expected);
    }

    #[test]
    fn test_set_file_executable() {
        // Create the root temp dir.
        let root = try_create_temp_dir().expect("conversion error");

        let new_dir = root
            .try_create_subdir("test_set_file_executable")
            .expect("create subdir");

        let new_file = new_dir
            .try_join("test_set_file_executable.sh")
            .expect("valid child");
        fs::write(&new_file, "echo 'Hello, World!'").expect("conversion error");

        try_set_file_executable(&new_file).expect("conversion error");

        let metadata = fs::metadata(&new_file).expect("conversion error");
        let lhs = metadata.permissions();

        // Assert that the file has executable permission for owner, group, and others:
        // - The bitwise AND operation (lhs.mode() & 0o777) ensures that only the
        //   permission bits are compared, ignoring other bits that might be present in
        //   the mode.
        // - The assertion checks if the permission bits match 0o755.
        assert_permissions(&lhs, 0o755);
    }

    #[test]
    fn test_set_file_executable_on_non_file() {
        // Create the root temp dir.
        let root = try_create_temp_dir().expect("conversion error");

        let new_dir = root
            .try_create_subdir("test_set_file_executable_on_non_file")
            .expect("create subdir");

        let result = try_set_file_executable(&new_dir);
        assert!(matches!(
            result,
            Err(FilePermissionsError::NotARegularFile { .. })
        ));
    }

    #[test]
    fn test_set_file_executable_on_non_existent_file() {
        // Create the root temp dir.
        let root = try_create_temp_dir().expect("conversion error");

        let new_dir = root
            .try_create_subdir("test_set_file_executable_on_non_existent_file")
            .expect("create subdir");

        let non_existent_file = new_dir
            .try_join("non_existent_file.sh")
            .expect("valid child");
        let result = try_set_file_executable(&non_existent_file);
        assert!(matches!(
            result,
            Err(FilePermissionsError::MetadataReadFailed { .. })
        ));
    }

    #[test]
    fn test_try_copy_exec_file_using_flock2() {
        let root = try_create_temp_dir().expect("create temp dir");
        let source_file = root.try_join("source_script.sh").expect("valid child");
        let destination_file = root.try_join("copied_script.sh").expect("valid child");
        let payload = b"#!/bin/sh\necho copied-ok\n";

        fs::write(&source_file, payload).expect("write source");
        try_set_file_executable(&source_file).expect("chmod source");

        try_copy_exec_file_using_flock2(&source_file, &destination_file)
            .expect("copy executable using flock2");

        assert_eq!(fs::read(&destination_file).expect("read dst"), payload);

        #[cfg(unix)]
        {
            let perms = fs::metadata(&destination_file)
                .expect("metadata dst")
                .permissions();
            assert_permissions(&perms, 0o755);

            let output = std::process::Command::new(&destination_file)
                .output()
                .expect("spawn copied executable");
            assert!(output.status.success());
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "copied-ok");
        }

        // Missing source file must return an error.
        let missing_src = root.try_join("does_not_exist.sh").expect("valid child");
        let unused_dst = root.try_join("unused_dst.sh").expect("valid child");
        assert!(try_copy_exec_file_using_flock2(&missing_src, &unused_dst).is_err());
    }

    #[test]
    fn test_try_write_exec_file_using_flock2() {
        let root = try_create_temp_dir().expect("create temp dir");
        let destination_file = root.try_join("written_script.sh").expect("valid child");
        let payload = b"#!/bin/sh\necho written-ok\n";

        try_write_exec_file_using_flock2(&destination_file, payload)
            .expect("write executable using flock2");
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
        assert!(try_write_exec_file_using_flock2(&missing_dir_dst, payload).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn test_flock2_drain_blocks_until_inherited_fd_closes() {
        use std::{sync::mpsc, thread, time::Duration};

        let root = try_create_temp_dir().expect("create temp dir");
        let destination_file = root.try_join("drained_script.sh").expect("valid child");
        let (tx, rx) = mpsc::channel();
        let mut maybe_handle = None;

        try_create_exec_file_with_flock2_drain(destination_file.as_path(), |dst_file| {
            // Duplicate the open file description (`dup`), mirroring how `fork()` shares
            // the locked open file description with a child until `execve()`.
            let inherited_fd = dst_file.try_clone()?;
            maybe_handle = Some(thread::spawn(move || {
                thread::sleep(Duration::from_millis(30));
                tx.send(()).expect("signal before closing inherited fd");
                drop(inherited_fd);
            }));
            Ok(())
        })
        .expect("drain must succeed once inherited fd closes");

        // Because `ro_file.lock()` blocked until `drop(inherited_fd)` ran, the signal
        // sent immediately prior must already be queued in `rx`.
        assert!(
            rx.try_recv().is_ok(),
            "flock(2) drain returned before inherited open file description closed"
        );
        if let Some(handle) = maybe_handle {
            handle.join().expect("join helper thread");
        }
    }
}
