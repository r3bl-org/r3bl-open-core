// Copyright (c) 2024-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::{DeadlockPreventionPolicy::PanicOnAnyLockNesting, FsOpError, MkdirOptions,
            ScopedMutex, try_mkdir};
use std::{path::{Component, Path, PathBuf},
          sync::LazyLock};
use tracing_appender::{non_blocking::{NonBlocking, WorkerGuard},
                       rolling::{InitError, RollingFileAppender, Rotation}};

/// Error returned when initializing the tracing subscriber or rolling log file appender
/// fails.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum TracingInitError {
    /// Rolling log file writer was already created in this process.
    #[error("Rolling log file writer has already been initialized")]
    LogFileWriterAlreadyInitialized,

    /// Configured log file path has no parent directory component.
    #[error("Log file path '{}' has no parent directory", path.display())]
    MissingParentDirectory {
        /// Path passed to [`try_create`].
        path: PathBuf,
    },

    /// Configured log file path has no file name component.
    #[error("Log file path '{}' has no file name", path.display())]
    MissingFileName {
        /// Path passed to [`try_create`].
        path: PathBuf,
    },

    /// Creating intermediate log parent directories failed.
    #[error("Failed to create log directory")]
    CreateLogDirectoryFailed(#[source] FsOpError),

    /// Opening or creating the rolling log file appender failed.
    #[error("Failed to open log file '{}'", path.display())]
    OpenLogFileFailed {
        /// Path passed to [`try_create`].
        path: PathBuf,

        /// Underlying initialization error from [`tracing_appender`].
        #[source]
        source: InitError,
    },

    /// A global tracing subscriber has already been installed in this process.
    #[error("Global tracing subscriber has already been set")]
    GlobalSubscriberAlreadySet(#[source] tracing_subscriber::util::TryInitError),
}

/// Keeps the background writer thread alive for the lifetime of the process. If this
/// guard is dropped, the background thread exits and buffered logs are flushed.
///
/// Uses [`ScopedMutex<Option>`] so [`GlobalLogFileGuard`] can `.take()` it on drop to
/// flush.
///
/// # Architectural Rationale for [`PanicOnAnyLockNesting`] (ANY)
///
/// We use the most restrictive policy (`ANY`) here because:
/// 1. **Foundational Service Protection**: Logging is a foundational system service that
///    is initialized and shut down exactly once. Using `ANY` protects these critical
///    lifecycle events from interference, ensuring they happen before the thread begins
///    acquiring more granular `SPECIFIC` locks (like [`Readline`] or [`OutputDevice`]).
///    This enforces a loud and fast failure if any other system tries to nest locks
///    during logging setup or teardown.
/// 2. **Not in the Hot Path**: This mutex is **never** acquired for every log message.
///    The [`NonBlocking`] writer handles actual logging concurrently. This mutex only
///    protects the [`WorkerGuard`] during [`try_create()`] and [`drop()`].
/// 3. **Shutdown Resilience**: The [`Drop`] implementation uses [`lock_raw()`] to bypass
///    all ledger checks and poison-safety panics, ensuring logs are flushed even during a
///    [Double Panic Abort] scenario.
///
/// [`lock_raw()`]: crate::ScopedMutex::lock_raw
/// [`OutputDevice`]: crate::OutputDevice
/// [`Readline`]: crate::Readline
/// [Double Panic Abort]: crate#the-double-panic-abort-risk
pub static ROLLING_LOG_FILE_WRITER_GUARD: LazyLock<
    ScopedMutex<Option<WorkerGuard>, { PanicOnAnyLockNesting }>,
> = LazyLock::new(|| scoped_mutex!(ANY, None));

/// Creates a non-blocking file writer backed by a rolling file appender.
///
/// The returned [`NonBlocking`] writer sends log events to a dedicated background thread
/// that performs the actual disk I/O, so callers (including the [`mio-poller`] thread)
/// are never blocked by file writes.
///
/// The [`WorkerGuard`] is stored in a process-global [`Mutex`] to keep the background
/// thread alive. To flush buffered logs at shutdown, hold a [`GlobalLogFileGuard`] on
/// `main()`'s stack - its [`Drop`] impl takes the guard from the static and drops it,
/// triggering a flush.
///
/// # Errors
///
/// Returns an error if:
/// - The path has no parent directory.
/// - The path has no file name.
/// - Insufficient permissions to access the file or directory.
/// - This method has already been called once.
///
/// # Panics
///
/// Panics if the guard mutex is poisoned.
///
/// [`mio-poller`]: crate::terminal_lib_backends::direct_to_ansi::input::mio_poller
/// [`Mutex<Option>`]: std::sync::Mutex
/// [`Mutex`]: std::sync::Mutex
#[allow(clippy::unwrap_in_result, clippy::redundant_closure_for_method_calls)]
pub fn try_create(path_str: &str) -> Result<NonBlocking, TracingInitError> {
    // Can only init this once per process.
    if ROLLING_LOG_FILE_WRITER_GUARD.read(Option::is_some) {
        return Err(TracingInitError::LogFileWriterAlreadyInitialized);
    }

    let path = PathBuf::from(&path_str);

    let parent = path
        .parent()
        .ok_or_else(|| TracingInitError::MissingParentDirectory { path: path.clone() })?;

    if !parent.as_os_str().is_empty() {
        try_mkdir(parent, MkdirOptions::CreateIntermediateDirectories)
            .map_err(TracingInitError::CreateLogDirectoryFailed)?;
    }

    // Bare filenames (e.g. `app.log`) yield an empty `parent` (`""`), which
    // `RollingFileAppender::builder().build()` rejects; resolve them to `.`.
    let dir = if parent.as_os_str().is_empty() {
        Path::new(Component::CurDir.as_os_str())
    } else {
        parent
    };

    let file_name = path
        .file_name()
        .ok_or_else(|| TracingInitError::MissingFileName { path: path.clone() })?;

    let rolling_file_appender = RollingFileAppender::builder()
        .rotation(Rotation::NEVER)
        .filename_prefix(file_name.to_string_lossy().into_owned())
        .build(dir)
        .map_err(|source| TracingInitError::OpenLogFileFailed { path, source })?;
    let (non_blocking_rolling_file_appender, guard) =
        tracing_appender::non_blocking(rolling_file_appender);

    // Save the guard so the background thread lives for the process lifetime.
    ROLLING_LOG_FILE_WRITER_GUARD.write(|slot| *slot = Some(guard));

    Ok(non_blocking_rolling_file_appender)
}

/// An [RAII] drop guard that flushes the non-blocking log file writer on drop.
///
/// This struct is a zero-cost sentinel: constructing it does nothing, and its [`Drop`]
/// just reaches into the static. If no file appender was created (e.g.,
/// [`DisplayPreference::Stdout`]), the static is [`None`] and the drop is a no-op.
///
/// Hold this on `main()`'s stack to guarantee buffered log events are flushed when the
/// process exits normally. When dropped, it takes the [`WorkerGuard`] from the
/// process-global static and drops it, which signals the background writer thread to
/// flush and exit.
///
/// Returned by [`try_initialize_logging_global`] and
/// [`try_initialize_logging_thread_local`][1].
///
/// [1]: crate::log::try_initialize_logging_thread_local
/// [`DisplayPreference::Stdout`]: crate::log::DisplayPreference::Stdout
/// [`try_initialize_logging_global`]: crate::log::try_initialize_logging_global
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
#[derive(Debug)]
pub struct GlobalLogFileGuard {
    /// Zero-sized witness enforcing construction inside [`crate::core::log`].
    _witness: Witness,
}

// XMARK: Witness token to prevent direct creation of struct bypassing the constructor.

/// Zero-sized private token preventing construction of [`GlobalLogFileGuard`] outside
/// [`crate::core::log`].
#[derive(Debug)]
struct Witness;

impl GlobalLogFileGuard {
    /// Creates a [`GlobalLogFileGuard`], restricted to [`crate::core::log`].
    ///
    /// Dropping a [`GlobalLogFileGuard`] takes the [`WorkerGuard`] from
    /// [`ROLLING_LOG_FILE_WRITER_GUARD`] and drops it, flushing buffered logs and
    /// permanently shutting down the background log writer thread. Restricting creation
    /// to the `log` module prevents external code from accidentally triggering this
    /// teardown; typically `main()` (via the guard returned by
    /// [`try_initialize_logging_global`]) controls when the log file is flushed and
    /// closed.
    ///
    /// [`try_initialize_logging_global`]: crate::log::try_initialize_logging_global
    #[must_use]
    pub(in crate::core::log) const fn new() -> Self { Self { _witness: Witness } }
}

impl Drop for GlobalLogFileGuard {
    fn drop(&mut self) {
        ROLLING_LOG_FILE_WRITER_GUARD.lock_raw_poison_safe(|slot| {
            // WorkerGuard::drop() flushes the buffer.
            drop(slot.take());
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TempDir;
    use serial_test::serial;
    use std::assert_matches;

    #[test]
    #[serial]
    fn test_try_create_missing_parent_directory() {
        drop(GlobalLogFileGuard::new());
        let _guard = GlobalLogFileGuard::new();

        let res_empty = try_create("");
        assert_matches!(
            res_empty,
            Err(TracingInitError::MissingParentDirectory { .. })
        );

        let root_dir = Component::RootDir
            .as_os_str()
            .to_str()
            .expect("root dir is valid UTF-8");
        let res_root = try_create(root_dir);
        assert_matches!(
            res_root,
            Err(TracingInitError::MissingParentDirectory { .. })
        );
    }

    #[test]
    #[serial]
    fn test_try_create_missing_file_name() {
        drop(GlobalLogFileGuard::new());
        let _guard = GlobalLogFileGuard::new();

        let cur_dir = Component::CurDir
            .as_os_str()
            .to_str()
            .expect("cur dir is valid UTF-8");
        let res_dot = try_create(cur_dir);
        assert_matches!(res_dot, Err(TracingInitError::MissingFileName { .. }));
    }

    #[test]
    #[serial]
    fn test_try_create_existing_directory_returns_err_instead_of_panicking() {
        drop(GlobalLogFileGuard::new());
        let _guard = GlobalLogFileGuard::new();

        let dir = TempDir::try_new().expect("temp dir should be created");
        let dir_path: &Path = dir.as_ref();
        let dir_path_str = dir_path
            .to_str()
            .expect("temp dir path should be valid UTF-8");

        let res_open = try_create(dir_path_str);
        assert_matches!(res_open, Err(TracingInitError::OpenLogFileFailed { .. }));
        assert!(
            ROLLING_LOG_FILE_WRITER_GUARD.read(Option::is_none),
            "Failed open must leave global guard unset"
        );
    }

    #[test]
    #[serial]
    fn test_try_create_directory_blocked_by_file_returns_err() {
        drop(GlobalLogFileGuard::new());
        let _guard = GlobalLogFileGuard::new();

        let dir = TempDir::try_new().expect("temp dir should be created");
        let blocker_file = dir.try_join("not_a_dir").expect("valid child");
        std::fs::write(&blocker_file, b"x").expect("blocker file should be created");
        let invalid_log_path = blocker_file.try_join("app.log").expect("valid child");
        let invalid_log_path_ref: &Path = invalid_log_path.as_ref();
        let invalid_log_path_str = invalid_log_path_ref
            .to_str()
            .expect("path should be valid UTF-8");

        let res_create = try_create(invalid_log_path_str);
        assert_matches!(
            res_create,
            Err(TracingInitError::CreateLogDirectoryFailed(_))
        );
    }

    #[test]
    #[serial]
    fn test_try_create_twice_returns_already_initialized() {
        drop(GlobalLogFileGuard::new());
        let _guard = GlobalLogFileGuard::new();

        let dir = TempDir::try_new().expect("temp dir should be created");
        let log_path = dir.try_join("app.log").expect("valid child");
        let log_path_ref: &Path = log_path.as_ref();
        let log_path_str = log_path_ref
            .to_str()
            .expect("path should be valid UTF-8");

        assert!(try_create(log_path_str).is_ok());
        assert_matches!(
            try_create(log_path_str),
            Err(TracingInitError::LogFileWriterAlreadyInitialized)
        );
    }
}
