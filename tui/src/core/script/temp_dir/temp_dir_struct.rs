// Copyright (c) 2024-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{TempDirChildPath, TempDirError, TempDirPathEscapeError,
            validate::validate_base_dir_path};
use crate::generate_friendly_random_id;
use std::{ffi::OsStr,
          path::{Path, PathBuf}};

/// A temporary directory on disk that is automatically deleted when dropped.
///
/// You can use the following constructors to create a temporary directory in a few ways:
///  - [`Self::try_new()`]: inside [`std::env::temp_dir()`], which is `$TMPDIR`
///    (Linux/macOS) or `%TMP%` (Windows).
///  - [`Self::try_new_in()`]: inside a given base directory.
///
/// Once a temporary directory is created, this struct also acts as an [RAII] drop guard
/// for its clean up.
///
/// # Creation
///
/// Both [`Self::try_new()`] and [`Self::try_new_in()`] follow the same steps shown below.
///
/// ## Lexical validation
///
/// The constructor runs [`validate_base_dir_path()`] on the given base directory path
/// in memory, without touching the filesystem or resolving symlinks on disk.
/// - The base directory path comes from either:
///   - [`std::env::temp_dir()`] in [`Self::try_new()`].
///   - A path provided by the caller in [`Self::try_new_in()`].
/// - Symlinked base dirs e.g., `/tmp -> /private/tmp` (Unix) are accepted.
///
/// A valid base directory path must be one of the following:
/// - An absolute path without [`Component::ParentDir`] (`..`).
///   - E.g., `/tmp/base` (Unix) or `C:\Temp\base` (Windows).
/// - A non-empty relative path composed solely of normal directory names
///   ([`Component::Normal`]) or [`Component::CurDir`] (`.`).
///   - E.g., `.`, `nested/sub`, or `./nested/sub`.
///
/// Invalid base directory paths include the following:
/// - Empty paths.
/// - Any [`Component::ParentDir`] (`..`) component in relative or absolute paths.
///   - E.g., `../escape` or `/tmp/../escape`.
/// - Windows root-relative (`\foo`) or drive-relative (`C:foo`) paths, which have only a
///   root or a drive prefix, not both.
///
/// ## Absolute path anchoring
///
/// At the time of construction, the validated base directory is resolved into an absolute
/// path via [`std::path::absolute()`]. This prevents later [changes to the current
/// working directory] of the running process from breaking or misdirecting temporary
/// directory cleanup on [`Drop`].
///
/// ## Directory creation in one step
///
/// The constructor appends [`generate_friendly_random_id()`] to the anchored base
/// directory and creates the new directory in one OS call via [`std::fs::create_dir()`]
/// ([`mkdir`] on Unix, [`CreateDirectoryW`] on Windows). Because checking whether the
/// path exists and creating it happen together in a single step, no other thread or
/// process can race in between, eliminating [TOCTOU] races.
///
/// Using [`std::fs::create_dir()`] guarantees that creation:
/// - Fails with [`ErrorKind::AlreadyExists`] if the path already exists, so two callers
///   never silently share a directory whose [`Drop`] would delete the other's files.
/// - Requires the base directory to already exist on disk and never creates missing
///   parent directories.
///
/// # Cleanup
///
/// Dropping [`TempDir`], the [RAII] guard, removes the entire temporary directory via
/// [`std::fs::remove_dir_all()`].
///
/// [`Component::CurDir`]: std::path::Component::CurDir
/// [`Component::Normal`]: std::path::Component::Normal
/// [`Component::ParentDir`]: std::path::Component::ParentDir
/// [`CreateDirectoryW`]:
///     https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createdirectoryw
/// [`ErrorKind::AlreadyExists`]: std::io::ErrorKind::AlreadyExists
/// [`generate_friendly_random_id()`]: crate::generate_friendly_random_id
/// [`mkdir`]: https://manpages.debian.org/mkdir.2
/// [changes to the current working directory]: crate::try_cd
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
/// [TOCTOU]: https://en.wikipedia.org/wiki/Time-of-check_to_time-of-use
#[derive(Debug)]
pub struct TempDir {
    inner: PathBuf,
}

impl TempDir {
    /// Creates a uniquely named temporary directory inside [`std::env::temp_dir()`].
    ///
    /// Provides the [creation] and [cleanup] guarantees (lexical validation, absolute
    /// path anchoring, directory creation in one step, and an [RAII] drop guard).
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`TempDirError::InvalidBaseDir`] if [`std::env::temp_dir()`] fails [lexical
    ///   validation].
    /// - [`TempDirError::Io`] if [`std::path::absolute()`] fails to query the current
    ///   working directory, or [`std::fs::create_dir()`] fails (for example, the OS temp
    ///   directory does not exist or is not a directory).
    ///
    /// [cleanup]: TempDir#cleanup
    /// [creation]: TempDir#creation
    /// [lexical validation]: TempDir#lexical-validation
    /// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
    pub fn try_new() -> Result<Self, TempDirError> {
        Self::try_new_impl(&std::env::temp_dir())
    }

    /// Creates a uniquely named temporary directory directly inside `arg_base_dir_path`.
    ///
    /// Provides the [creation] and [cleanup] guarantees (lexical validation, absolute
    /// path anchoring, directory creation in one step, and an [RAII] drop guard).
    ///
    /// Unlike [`Self::try_new()`] (which uses [`std::env::temp_dir()`]), keeping the
    /// directory on the same filesystem as `arg_base_dir_path` lets callers stage files
    /// inside it and publish them via [`std::fs::rename()`] without cross-device errors
    /// (such as Unix [`EXDEV`]). For example, [`try_copy_exec_file()`] uses this on Unix
    /// to publish executables atomically.
    ///
    /// # Arguments
    ///
    /// - `arg_base_dir_path`: Path to an existing directory (e.g., `"/tmp/base"`, `"."`,
    ///   or `"nested/sub"`).
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`TempDirError::InvalidBaseDir`] if `arg_base_dir_path` fails [lexical
    ///   validation].
    /// - [`TempDirError::Io`] if [`std::path::absolute()`] fails to query the current
    ///   working directory, or [`std::fs::create_dir()`] fails (for example,
    ///   `arg_base_dir_path` or a parent directory does not exist, or it is not a
    ///   directory).
    ///
    /// [`EXDEV`]: https://manpages.debian.org/rename.2
    /// [`try_copy_exec_file()`]: crate::try_copy_exec_file
    /// [cleanup]: TempDir#cleanup
    /// [creation]: TempDir#creation
    /// [lexical validation]: TempDir#lexical-validation
    /// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
    pub fn try_new_in(arg_base_dir_path: impl AsRef<Path>) -> Result<Self, TempDirError> {
        Self::try_new_impl(arg_base_dir_path.as_ref())
    }

    fn try_new_impl(base_dir_path: &Path) -> Result<Self, TempDirError> {
        // Early return if `base_dir_path` fails lexical validation.
        let valid_base_dir_path = validate_base_dir_path(base_dir_path)
            .ok_or_else(|| TempDirError::InvalidBaseDir(base_dir_path.to_path_buf()))?;

        // Convert a relative path into a full absolute path right now, so that if the
        // process later changes its working directory (e.g., via `try_cd`), `Drop` still
        // deletes the correct directory.
        let abs_base_dir_path =
            std::path::absolute(valid_base_dir_path).map_err(|io_error| {
                TempDirError::Io {
                    path: base_dir_path.to_path_buf(),
                    source_error: io_error,
                }
            })?;

        // Atomically create the uniquely named temp directory inside `abs_base_dir_path`.
        let new_temp_dir_path = abs_base_dir_path.join(generate_friendly_random_id());
        std::fs::create_dir(&new_temp_dir_path).map_err(|io_error| TempDirError::Io {
            path: new_temp_dir_path.clone(),
            source_error: io_error,
        })?;

        Ok(Self {
            inner: new_temp_dir_path,
        })
    }

    /// Returns a [lexically validated] [`TempDirChildPath`] inside this temporary
    /// directory via [`TempDirChildPath::try_new()`].
    ///
    /// # Arguments
    ///
    /// - `rel_path`: A relative file or directory path inside this temp dir (e.g.,
    ///   `"file.txt"`, `"foo/bar/baz"`, `"."`, or `""` for the root itself). Evaluated
    ///   purely in memory without touching the filesystem. Must contain only
    ///   [`Component::Normal`] or [`Component::CurDir`] segments. It rejects:
    ///   - [`Component::ParentDir`] `..`.
    ///   - [`Component::RootDir`] `/` on Unix, `\` on Windows.
    ///   - [`Component::Prefix`] `C:` or `\\server\share` on Windows.
    ///
    /// # Why?
    ///
    /// [`TempDir`] keeps its underlying [`PathBuf`] private and does not
    /// [`std::ops::Deref`] intentionally. This prevents unchecked [`Path::join()`] calls,
    /// so callers cannot bypass containment with paths like
    /// `temp_dir.join("../../escape")`.
    ///
    /// # Errors
    ///
    /// Returns [`TempDirPathEscapeError`] if `rel_path` fails [lexical validation].
    ///
    /// [`Component::CurDir`]: std::path::Component::CurDir
    /// [`Component::Normal`]: std::path::Component::Normal
    /// [`Component::ParentDir`]: std::path::Component::ParentDir
    /// [`Component::Prefix`]: std::path::Component::Prefix
    /// [`Component::RootDir`]: std::path::Component::RootDir
    /// [lexical validation]: super::validate::validate_child_path
    /// [lexically validated]: super::validate::validate_child_path
    pub fn try_join(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<TempDirChildPath, TempDirPathEscapeError> {
        TempDirChildPath::try_new(self, rel_path)
    }

    /// Creates a subdirectory relative to this temporary directory and returns its
    /// [lexically validated] [`TempDirChildPath`].
    ///
    /// # Arguments
    ///
    /// - `rel_path`: A relative subdirectory path inside this temp dir, either a single
    ///   name (e.g., `"bin"`) or a nested path (e.g., `"foo/bar/baz"`). Missing
    ///   intermediate directories inside this temp dir are created automatically via
    ///   [`std::fs::create_dir_all()`], and existing subdirectories succeed idempotently.
    ///   Must contain only [`Component::Normal`] or [`Component::CurDir`] segments
    ///   (rejects [`Component::ParentDir`] (`..`), [`Component::RootDir`], and
    ///   [`Component::Prefix`]).
    ///
    /// # Why?
    ///
    /// [`TempDir`] keeps its underlying [`PathBuf`] private and omits [`std::ops::Deref`]
    /// so callers cannot bypass containment with unchecked paths like `"../../escape"`.
    /// Rather than calling [`Self::try_join()`] followed by
    /// [`std::fs::create_dir_all()`], this method validates `rel_path` via
    /// [`TempDirChildPath::try_new()`] and creates the nested subdirectory in a single
    /// step.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`TempDirError::InvalidChildPath`] if `rel_path` fails [lexical validation] in
    ///   [`TempDirChildPath::try_new()`].
    /// - [`TempDirError::Io`] if [`std::fs::create_dir_all()`] fails.
    ///
    /// [`Component::CurDir`]: std::path::Component::CurDir
    /// [`Component::Normal`]: std::path::Component::Normal
    /// [`Component::ParentDir`]: std::path::Component::ParentDir
    /// [`Component::Prefix`]: std::path::Component::Prefix
    /// [`Component::RootDir`]: std::path::Component::RootDir
    /// [lexical validation]: super::validate::validate_child_path
    /// [lexically validated]: super::validate::validate_child_path
    pub fn try_create_subdir(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<TempDirChildPath, TempDirError> {
        let rel_path = rel_path.as_ref();

        // Lexically validate `rel_path` stays within this temp dir and build its
        // joined path.
        let child_path = TempDirChildPath::try_new(self, rel_path).map_err(
            |TempDirPathEscapeError| {
                TempDirError::InvalidChildPath(rel_path.to_path_buf())
            },
        )?;

        // Create the subdirectory and any missing intermediate directories in `rel_path`
        // (e.g., `foo/bar/baz`) inside this temp dir.
        std::fs::create_dir_all(&child_path).map_err(|io_error| TempDirError::Io {
            path: PathBuf::from(&child_path),
            source_error: io_error,
        })?;

        Ok(child_path)
    }
}

// XMARK: Clever Rust, use of Drop to perform transaction close / end (RAII pattern).

/// Automatically deletes the temporary directory when the [`TempDir`] struct is dropped.
///
/// Acts as an [RAII] drop guard for cleanup of the temporary directory. Every [`TempDir`]
/// stores a [lexically validated] absolute path (via [`std::path::absolute()`]) so
/// [`Drop`] safely removes the directory tree (via [`std::fs::remove_dir_all()`]) even if
/// the process later changes its current working directory.
///
/// [lexically validated]: validate_base_dir_path
/// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
impl Drop for TempDir {
    fn drop(&mut self) {
        // We don't care about the result of this operation.
        let _unused = std::fs::remove_dir_all(&self.inner);
    }
}

/// Allows passing [`TempDir`] directly to filesystem APIs that accept `impl AsRef<Path>`.
impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path { &self.inner }
}

impl AsRef<OsStr> for TempDir {
    fn as_ref(&self) -> &OsStr { self.inner.as_os_str() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fg_lizard_green, try_cd};
    use std::{assert_matches, path::Component};

    /// On Windows, `remove_dir_all()` may return before the OS fully removes the
    /// directory (due to antivirus, indexer, or "delete on close" semantics). This helper
    /// retries the existence check with brief sleeps.
    #[cfg(windows)]
    fn wait_for_deletion(path: &Path) {
        for _ in 0..10 {
            if !path.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn test_temp_dir_try_new_and_try_new_in_validation() {
        // `try_new()` creates an absolute `TempDir` inside `std::env::temp_dir()`.
        let root = TempDir::try_new().expect("try_new must create temp dir in OS temp");
        let root_path: &Path = root.as_ref();
        assert!(root_path.is_absolute());
        assert!(root_path.exists());
        assert_eq!(
            root_path.parent(),
            Some(
                std::path::absolute(std::env::temp_dir())
                    .expect("absolute OS temp dir")
                    .as_path()
            )
        );

        // Invalid base paths must propagate as `TempDirError::InvalidBaseDir`.
        let res_invalid = TempDir::try_new_in("../escape");
        assert_matches!(
            res_invalid,
            Err(TempDirError::InvalidBaseDir(path)) if path == Path::new("../escape")
        );
    }

    #[test]
    fn test_temp_dir_try_new_in_child_drop_and_io_errors() {
        let base_dir = TempDir::try_new().expect("create base temp dir");
        let base_dir_path: &Path = base_dir.as_ref();

        // Creates a uniquely named directory directly inside `base_dir` and removes only
        // that child directory on drop, leaving `base_dir` intact.
        let child =
            TempDir::try_new_in(&base_dir).expect("create temp dir inside base_dir");
        let child_path = PathBuf::from(&child);
        assert!(child_path.is_absolute());
        assert_eq!(child_path.parent(), Some(base_dir_path));
        assert!(child_path.is_dir());

        drop(child);

        #[cfg(windows)]
        wait_for_deletion(&child_path);
        assert!(!child_path.exists());
        assert!(base_dir_path.exists());

        // Missing base directory must fail with `TempDirError::Io` (never creates
        // ancestors).
        let missing_base_path = base_dir.try_join("does_not_exist").expect("valid child");
        let res_missing = TempDir::try_new_in(&missing_base_path);
        assert_matches!(res_missing, Err(TempDirError::Io { .. }));
        assert!(!missing_base_path.exists());

        // Regular file as `base_dir` must fail cleanly with `TempDirError::Io`.
        let blocking_file_path = base_dir.try_join("blocking_file").expect("valid child");
        std::fs::write(&blocking_file_path, b"file").expect("write blocking file");
        assert_matches!(
            TempDir::try_new_in(&blocking_file_path),
            Err(TempDirError::Io { .. })
        );
    }

    #[test]
    fn test_temp_dir_try_join() {
        let temp_dir = TempDir::try_new().expect("conversion error");
        let temp_dir_path: &Path = temp_dir.as_ref();
        let new_sub_dir_path = temp_dir.try_join("test_set_file_executable").unwrap();

        assert!(temp_dir_path.exists());
        assert!(!new_sub_dir_path.exists());
        assert_eq!(
            Path::new(&new_sub_dir_path),
            temp_dir_path.join("test_set_file_executable")
        );

        assert_eq!(temp_dir.try_join("../escape"), Err(TempDirPathEscapeError));
    }

    #[test]
    fn test_temp_dir_drop() {
        let temp_dir = TempDir::try_new().expect("conversion error");
        let copy_of_path = PathBuf::from(&temp_dir);
        assert!(copy_of_path.exists());
        println!(
            "Temp dir: {}",
            fg_lizard_green(copy_of_path.display().to_string())
        );

        drop(temp_dir);

        #[cfg(windows)]
        wait_for_deletion(&copy_of_path);
        assert!(!copy_of_path.exists());

        // Dropping a `TempDir` whose directory was already removed must not panic.
        let already_removed = TempDir::try_new().expect("create temp dir");
        std::fs::remove_dir_all(&already_removed).expect("manual remove");
        let already_removed_path: &Path = already_removed.as_ref();
        assert!(!already_removed_path.exists());
        drop(already_removed);
    }

    #[test]
    fn test_temp_dir_try_create_subdir_and_error_branch() {
        let temp_dir = TempDir::try_new().expect("create temp dir");

        // Creates nested subdirectories relative to `temp_dir`.
        let nested_dir_path = temp_dir.try_create_subdir("nested/sub").unwrap();
        assert_eq!(nested_dir_path, temp_dir.try_join("nested/sub").unwrap());
        assert!(nested_dir_path.is_dir());

        // Returns `TempDirError::Io` when blocked by a regular file.
        let blocking_file_path = temp_dir.try_join("blocking_file").unwrap();
        std::fs::write(&blocking_file_path, b"file").unwrap();
        let res_blocked = temp_dir.try_create_subdir("blocking_file/child");
        assert_matches!(
            res_blocked,
            Err(TempDirError::Io { path, .. })
                if path == Path::new(&blocking_file_path).join("child")
        );

        // Rejects paths escaping `temp_dir` with `TempDirError::InvalidChildPath`.
        let res_escape = temp_dir.try_create_subdir("../escape");
        assert_matches!(
            res_escape,
            Err(TempDirError::InvalidChildPath(path)) if path == Path::new("../escape")
        );
    }

    fn test_temp_dir_cwd_anchoring_impl() -> miette::Result<()> {
        use miette::IntoDiagnostic;

        // Create a temp dir and a sub dir inside it, then change to that sub dir.
        {
            let temp_dir_root = TempDir::try_new()?;
            let sub_dir_path = temp_dir_root.try_create_subdir("test_sub_dir")?;
            try_cd(&sub_dir_path)?;

            println!(
                "Temp dir root: {}",
                fg_lizard_green(format!("{temp_dir_root:?}"))
            );
            println!(
                "Subfolder: {}",
                fg_lizard_green(format!("{sub_dir_path:?}"))
            );

            let copy_of_path = PathBuf::from(&temp_dir_root);
            assert!(copy_of_path.exists());
            assert!(sub_dir_path.exists());
            assert_eq!(
                std::fs::canonicalize(std::env::current_dir().into_diagnostic()?)
                    .into_diagnostic()?,
                std::fs::canonicalize(&sub_dir_path).into_diagnostic()?
            );

            // On Windows, `remove_dir_all` fails if CWD is inside the directory
            // being deleted. Move CWD to a safe location before dropping.
            #[cfg(windows)]
            std::env::set_current_dir(std::env::temp_dir()).ok();

            drop(temp_dir_root);

            #[cfg(windows)]
            wait_for_deletion(&copy_of_path);
            assert!(!copy_of_path.exists());
            #[cfg(windows)]
            wait_for_deletion(sub_dir_path.as_ref());
            assert!(!sub_dir_path.exists());
        }

        // Create a temp dir, change to it, drop it, and verify deleted-CWD error mapping
        // on Unix.
        {
            let temp_dir_root = TempDir::try_new()?;
            try_cd(&temp_dir_root)?;
            println!(
                "Temp dir root: {}",
                fg_lizard_green(format!("{temp_dir_root:?}"))
            );

            let copy_of_path = PathBuf::from(&temp_dir_root);
            assert!(copy_of_path.exists());
            assert_eq!(
                std::fs::canonicalize(std::env::current_dir().into_diagnostic()?)
                    .into_diagnostic()?,
                std::fs::canonicalize(&temp_dir_root).into_diagnostic()?
            );

            // On Windows, `remove_dir_all` fails if CWD is inside the directory.
            #[cfg(windows)]
            std::env::set_current_dir(std::env::temp_dir()).ok();

            drop(temp_dir_root);

            #[cfg(windows)]
            wait_for_deletion(&copy_of_path);
            assert!(!copy_of_path.exists());

            // On Unix, CWD still points to the just-deleted `temp_dir_root`, so
            // `std::path::absolute(".")` fails and must map to `TempDirError::Io`.
            #[cfg(unix)]
            {
                let res_deleted_cwd = TempDir::try_new_in(Component::CurDir);
                assert_matches!(
                    res_deleted_cwd,
                    Err(TempDirError::Io { path, .. })
                        if path == Path::new(&Component::CurDir)
                );
            }
        }

        // Create a temp dir using relative `"."` inside an isolated temp dir, move CWD
        // away before dropping, and confirm `Drop` still deletes the anchored directory.
        {
            let host_dir = TempDir::try_new()?;
            try_cd(&host_dir)?;

            let rel_temp_dir = TempDir::try_new_in(Component::CurDir)?;
            let anchored_path = PathBuf::from(&rel_temp_dir);
            assert!(anchored_path.is_absolute());
            assert!(anchored_path.exists());

            try_cd(std::env::temp_dir())?;
            drop(rel_temp_dir);

            #[cfg(windows)]
            wait_for_deletion(&anchored_path);
            assert!(!anchored_path.exists());
        }

        ok!()
    }

    fn run_temp_dir_cwd_anchoring_in_isolated_process() {
        test_temp_dir_cwd_anchoring_impl()
            .expect("TempDir CWD anchoring isolated test failed");
    }

    generate_isolated_process_test!(
        /// Runs [`TempDir::try_new()`] and [`TempDir::try_new_in()`] CWD anchoring
        /// checks in an isolated child process because the test mutates the process-wide
        /// current working directory via [`try_cd()`] and then drops the temporary
        /// directory, which would otherwise race with parallel tests calling
        /// [`std::env::current_dir()`].
        test_temp_dir_cwd_anchoring_and_deleted_cwd,
        controller_fn,
        run_temp_dir_cwd_anchoring_in_isolated_process,
        std::process::Stdio::null(),
        std::process::Stdio::piped(),
        std::process::Stdio::piped()
    );

    fn controller_fn(output: std::process::Output) {
        let stderr = String::from_utf8_lossy(&output.stderr);

        if !output.status.success()
            || stderr.contains("panicked at")
            || stderr.contains("Test failed with error")
        {
            eprintln!("Exit status: {:?}", output.status);
            eprintln!("Stdout: {}", String::from_utf8_lossy(&output.stdout));
            eprintln!("Stderr: {stderr}");

            panic!(
                "Isolated test failed with status code {:?}: {}",
                output.status.code(),
                stderr
            );
        }
    }
}
