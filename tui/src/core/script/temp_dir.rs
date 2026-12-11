// Copyright (c) 2024-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::generate_friendly_strongly_random_id;
use std::{borrow::Cow,
          ffi::OsStr,
          fmt::{Display, Formatter},
          path::{Component, Path, PathBuf}};

/// Error returned by [`try_create_temp_dir`] when creating the temporary directory on
/// disk fails.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
#[error("Failed to create temporary directory '{}'", path.display())]
pub struct TempDirError {
    /// Temporary directory path passed to [`std::fs::create_dir`] or
    /// [`std::fs::create_dir_all`].
    pub path: PathBuf,

    /// Underlying OS filesystem error.
    #[source]
    pub src_err: std::io::Error,
}

/// Error returned by [`TempDir::try_create_subdir`] when validating or creating a
/// subdirectory inside a [`TempDir`] fails.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum TempDirSubdirError {
    /// Rejected a subdirectory path that escapes the [`TempDir`] root.
    #[error(transparent)]
    #[diagnostic(transparent)]
    InvalidChildPath(TempDirChildPathError),

    /// Failed to create the subdirectory on disk.
    #[error(transparent)]
    #[diagnostic(transparent)]
    CreateDir(TempDirError),
}

#[derive(Debug)]
pub struct TempDir {
    inner: std::path::PathBuf,
}

impl TempDir {
    /// Returns a validated [`TempDirChildPath`] inside this temporary directory.
    ///
    /// Rejects absolute, drive-prefixed, or `..` paths so callers cannot escape this
    /// [`TempDir`].
    ///
    /// # Errors
    ///
    /// Returns [`TempDirChildPathError`] if `rel_path` contains any component other than
    /// [`Component::Normal`] or [`Component::CurDir`].
    pub fn try_join(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<TempDirChildPath, TempDirChildPathError> {
        TempDirChildPath::try_new(self, rel_path)
    }

    /// Creates a subdirectory relative to this temporary directory and returns its
    /// validated [`TempDirChildPath`].
    ///
    /// Validates `rel_path` via [`TempDirChildPath::try_new`] so absolute,
    /// drive-prefixed, or `..` paths cannot escape this [`TempDir`].
    ///
    /// # Errors
    ///
    /// Returns [`TempDirSubdirError::InvalidChildPath`] if `rel_path` escapes this
    /// [`TempDir`], or [`TempDirSubdirError::CreateDir`] if directory creation fails.
    pub fn try_create_subdir(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<TempDirChildPath, TempDirSubdirError> {
        let child = TempDirChildPath::try_new(self, rel_path)
            .map_err(TempDirSubdirError::InvalidChildPath)?;
        std::fs::create_dir_all(&child).map_err(|src_err| {
            TempDirSubdirError::CreateDir(TempDirError {
                path: child.as_path_buf(),
                src_err,
            })
        })?;
        Ok(child)
    }

    /// Returns a read-only view of the root path.
    #[must_use]
    pub fn as_path(&self) -> &Path { &self.inner }

    /// Returns a cloned [`PathBuf`] snapshot of the root path.
    #[must_use]
    pub fn to_path_buf(&self) -> PathBuf { self.inner.clone() }

    /// Returns `true` if the temporary directory currently exists on disk.
    #[must_use]
    pub fn exists(&self) -> bool { self.inner.exists() }
}

/// Creates a uniquely named temporary directory inside [`std::env::temp_dir`] using
/// [`generate_friendly_strongly_random_id`] and atomic [`std::fs::create_dir`]. The
/// directory is automatically deleted when the [`TempDir`] struct is dropped.
///
/// You might want to use the [`crate::try_create_temp_dir_and_cd`!] macro instead,
/// which creates a subdirectory inside the temp dir and changes to that subdirectory.
///
/// # Errors
///
/// Returns [`TempDirError`] if:
/// - The temp directory cannot be created due to insufficient permissions
/// - A directory or symlink already exists at the generated path
/// - The file system is full
/// - I/O errors occur during directory creation
pub fn try_create_temp_dir() -> Result<TempDir, TempDirError> {
    let root = std::env::temp_dir();
    std::fs::create_dir_all(&root).map_err(|src_err| TempDirError {
        path: root.clone(),
        src_err,
    })?;
    let new_temp_dir = root.join(generate_friendly_strongly_random_id().as_str());
    std::fs::create_dir(&new_temp_dir).map_err(|src_err| TempDirError {
        path: new_temp_dir.clone(),
        src_err,
    })?;
    Ok(TempDir {
        inner: new_temp_dir,
    })
}

/// Macro to create a temp dir, a sub dir inside it, and change to that sub dir. It
/// returns a tuple containing:
///
/// 1. [`TempDir`] struct that contains the path to the newly created temp dir (the root).
///    Hold on to this and only drop it when you are done with the temp dir (since it will
///    be deleted when dropped).
/// 2. The [`std::path::PathBuf`] to the newly sub dir (inside the newly created temp dir
///    root).
///
/// # Example
///
/// ```no_run
/// # use r3bl_tui::{try_create_temp_dir_and_cd, ok};
/// # fn variant_1() -> miette::Result<()> {
///     let (temp_dir_root, sub_dir_path_buf) = try_create_temp_dir_and_cd!("sub_dir_name");
///     ok!()
/// } // temp_dir_root is dropped here and the temp dir is deleted.
///
/// # fn variant_2() -> miette::Result<()> {
///     let temp_dir_root = try_create_temp_dir_and_cd!();
///     ok!()
/// } // temp_dir_root is dropped here and the temp dir is deleted.
/// ```
///
/// # Warning, this changes the current working directory of the process
///
/// This macro will change the current working directory for current process. This is
/// potentially dangerous, as it can affect other parts of the program that rely on the
/// current working directory. Use with caution. An example of this is when running tests
/// in parallel in `cargo test`. `cargo test` runs all the tests in a single process. This
/// means that when one test changes the current working directory, it affects all other
/// tests that run after it.
///
/// For running commands in an isolated child process without mutating the parent
/// process's current working directory, prefer [`HermeticExecContext`].
///
/// [`HermeticExecContext`]: crate::HermeticExecContext
#[macro_export]
macro_rules! try_create_temp_dir_and_cd {
    ($sub_dir:expr) => {{
        let temp_dir_root = $crate::try_create_temp_dir()?;
        let sub_dir_path = temp_dir_root.try_create_subdir($sub_dir)?;
        $crate::try_cd(&sub_dir_path)?;
        (temp_dir_root, sub_dir_path)
    }};
    () => {{
        let temp_dir_root = $crate::try_create_temp_dir()?;
        $crate::try_cd(&temp_dir_root)?;
        temp_dir_root
    }};
}

// XMARK: Clever Rust, use of Drop to perform transaction close / end (RAII pattern).

/// Automatically delete the temporary directory when the [`TempDir`] struct is dropped.
impl Drop for TempDir {
    fn drop(&mut self) {
        // We don't care about the result of this operation.
        std::fs::remove_dir_all(&self.inner).ok();
    }
}

/// Implement the [Display] trait to allow printing the [`TempDir`] struct.
/// This is useful when debugging or logging using:
/// - [println!]
///
/// # Example
///
/// ```no_run
/// use r3bl_tui::try_create_temp_dir;
/// let root = try_create_temp_dir().expect("conversion error");
/// println!("Temp dir: {}", root);
/// ```
impl Display for TempDir {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.inner.display())
    }
}

/// Allow passing [`TempDir`] directly to filesystem APIs that accept `impl AsRef<Path>`.
///
/// # Example
///
/// ```no_run
/// use r3bl_tui::try_create_temp_dir;
/// let root = try_create_temp_dir().expect("conversion error");
/// let child = root.try_join("test_set_file_executable").expect("valid child");
/// std::fs::create_dir_all(&child).expect("create subdir");
/// std::fs::remove_dir_all(&root).expect("remove temp dir");
/// ```
impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path { &self.inner }
}

impl AsRef<OsStr> for TempDir {
    fn as_ref(&self) -> &OsStr { self.inner.as_os_str() }
}

/// Validates that `rel_path` contains only [`Component::Normal`] or [`Component::CurDir`]
/// components (rejecting `..`, `/`, Windows `\`, and drive/UNC prefixes).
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

/// Error returned by [`TempDirChildPath::try_new`], [`TempDir::try_join`], or
/// [`TempDirChildPath::try_join`] when a path is absolute, drive-prefixed, or contains a
/// parent-directory (`..`) component.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
#[error(
    "sub_dir must be relative and not contain parent components: {}",
    path.display()
)]
pub struct TempDirChildPathError {
    /// Invalid path rejected by containment validation.
    pub path: PathBuf,
}

/// A path guaranteed by construction to stay inside its parent [`TempDir`].
///
/// Deliberately omits [`std::ops::Deref`] to [`PathBuf`] so callers cannot bypass
/// containment via `child.join("../../escape")`; use [`Self::try_join`] instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempDirChildPath {
    inner: PathBuf,
}

impl TempDirChildPath {
    /// Creates a [`TempDirChildPath`] guaranteed to stay inside `parent`.
    ///
    /// # Errors
    ///
    /// Returns [`TempDirChildPathError`] if `arg_sub_dir` is absolute, drive-prefixed, or
    /// contains a parent-directory (`..`) component.
    pub fn try_new(
        parent: &TempDir,
        arg_sub_dir: impl AsRef<Path>,
    ) -> Result<Self, TempDirChildPathError> {
        let sub_dir = arg_sub_dir.as_ref();
        validate_contained_relative_path(sub_dir)?;
        let child = parent.inner.join(sub_dir);
        Ok(Self { inner: child })
    }

    /// Joins a validated relative path onto this [`TempDirChildPath`], preserving
    /// containment inside the parent [`TempDir`].
    ///
    /// # Errors
    ///
    /// Returns [`TempDirChildPathError`] if `rel_path` is absolute, drive-prefixed, or
    /// contains a parent-directory (`..`) component.
    pub fn try_join(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<Self, TempDirChildPathError> {
        let sub = rel_path.as_ref();
        validate_contained_relative_path(sub)?;
        Ok(Self {
            inner: self.inner.join(sub),
        })
    }

    /// Returns a read-only view of the underlying path.
    #[must_use]
    pub fn as_path(&self) -> &Path { &self.inner }

    /// Returns a cloned [`PathBuf`] copy of the underlying path.
    #[must_use]
    pub fn as_path_buf(&self) -> PathBuf { self.inner.clone() }

    /// Consumes this handle and returns the underlying [`PathBuf`].
    #[must_use]
    pub fn into_path_buf(self) -> PathBuf { self.inner }

    /// Returns `true` if the path currently exists on disk.
    #[must_use]
    pub fn exists(&self) -> bool { self.inner.exists() }

    /// Returns `true` if the path exists and points to a directory.
    #[must_use]
    pub fn is_dir(&self) -> bool { self.inner.is_dir() }

    /// Returns `true` if the path exists and points to a regular file.
    #[must_use]
    pub fn is_file(&self) -> bool { self.inner.is_file() }

    /// Returns an object that implements [`Display`] for safely printing this path.
    #[must_use]
    pub fn display(&self) -> std::path::Display<'_> { self.inner.display() }

    /// Converts the underlying path to a [`UTF-8`] string, replacing invalid sequences.
    ///
    /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
    #[must_use]
    pub fn to_string_lossy(&self) -> Cow<'_, str> { self.inner.to_string_lossy() }
}

/// Needed for `fs::metadata`, `fs::write`, `Command::current_dir`, etc.
impl AsRef<Path> for TempDirChildPath {
    fn as_ref(&self) -> &Path { &self.inner }
}

impl AsRef<OsStr> for TempDirChildPath {
    fn as_ref(&self) -> &OsStr { self.inner.as_os_str() }
}

impl From<TempDirChildPath> for PathBuf {
    fn from(value: TempDirChildPath) -> Self { value.inner }
}

impl Display for TempDirChildPath {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.inner.display())
    }
}

#[cfg(test)]
mod tests_temp_dir_child_path {
    use super::*;
    use crate::try_create_temp_dir;

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_try_new_valid_relative_and_empty() -> miette::Result<()> {
        let temp_dir = try_create_temp_dir()?;
        let child = TempDirChildPath::try_new(&temp_dir, "child")?;
        assert_eq!(child.inner, temp_dir.inner.join("child"));

        let nested = TempDirChildPath::try_new(&temp_dir, "a/b/c")?;
        assert_eq!(nested.inner, temp_dir.inner.join("a/b/c"));

        let root_itself = TempDirChildPath::try_new(&temp_dir, "")?;
        assert_eq!(root_itself.inner, temp_dir.inner.join(""));

        let cur_dir_child = TempDirChildPath::try_new(&temp_dir, "./child")?;
        assert_eq!(cur_dir_child.inner, temp_dir.inner.join("./child"));
        Ok(())
    }

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_try_new_rejects_absolute_and_parent_dir_traversal() -> miette::Result<()> {
        let temp_dir = try_create_temp_dir()?;
        let abs_path = std::env::temp_dir();
        assert_eq!(
            TempDirChildPath::try_new(&temp_dir, &abs_path),
            Err(TempDirChildPathError { path: abs_path })
        );
        assert_eq!(
            TempDirChildPath::try_new(&temp_dir, "../escape"),
            Err(TempDirChildPathError {
                path: PathBuf::from("../escape")
            })
        );
        assert_eq!(
            TempDirChildPath::try_new(&temp_dir, "a/../../escape"),
            Err(TempDirChildPathError {
                path: PathBuf::from("a/../../escape")
            })
        );
        #[cfg(windows)]
        {
            assert_eq!(
                TempDirChildPath::try_new(&temp_dir, r"\rooted"),
                Err(TempDirChildPathError {
                    path: PathBuf::from(r"\rooted")
                })
            );
            assert_eq!(
                TempDirChildPath::try_new(&temp_dir, "C:drive_rel"),
                Err(TempDirChildPathError {
                    path: PathBuf::from("C:drive_rel")
                })
            );
        }
        Ok(())
    }

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_temp_dir_child_path_try_join_chaining_and_escape_rejection()
    -> miette::Result<()> {
        let temp_dir = try_create_temp_dir()?;
        let sub = temp_dir.try_join("sub")?;
        let leaf = sub.try_join("leaf.txt")?;
        assert_eq!(leaf.as_path(), temp_dir.inner.join("sub").join("leaf.txt"));

        assert_eq!(
            sub.try_join("../../escape"),
            Err(TempDirChildPathError {
                path: PathBuf::from("../../escape")
            })
        );
        let abs_path = std::env::temp_dir();
        assert_eq!(
            sub.try_join(&abs_path),
            Err(TempDirChildPathError { path: abs_path })
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests_temp_dir {
    use super::*;
    use crate::fg_lizard_green;

    /// On Windows, `remove_dir_all()` may return before the OS fully removes the
    /// directory (due to antivirus, indexer, or "delete on close" semantics). This
    /// helper retries the existence check with brief sleeps.
    #[cfg(windows)]
    fn wait_for_deletion(path: &std::path::Path) {
        for _ in 0..10 {
            if !path.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_macro_try_create_temp_dir_and_cd() -> miette::Result<()> {
        // Create a temp dir and a sub dir inside it, then change to that sub dir.
        {
            let (temp_dir_root, sub_dir) = try_create_temp_dir_and_cd!("test_sub_dir");
            println!(
                "Temp dir root: {}",
                fg_lizard_green(temp_dir_root.inner.display().to_string())
            );
            println!(
                "Subfolder: {}",
                fg_lizard_green(sub_dir.display().to_string())
            );

            assert!(temp_dir_root.inner.exists());
            assert!(sub_dir.exists());

            let copy_of_path = temp_dir_root.inner.clone();

            // On Windows, `remove_dir_all` fails if CWD is inside the directory
            // being deleted. Move CWD to a safe location before dropping.
            #[cfg(windows)]
            std::env::set_current_dir(std::env::temp_dir()).ok();

            drop(temp_dir_root);

            #[cfg(windows)]
            wait_for_deletion(&copy_of_path);
            assert!(!copy_of_path.exists());
            #[cfg(windows)]
            wait_for_deletion(sub_dir.as_path());
            assert!(!sub_dir.exists());
        }

        // Create a temp dir and change to it.
        {
            let temp_dir_root = try_create_temp_dir_and_cd!();
            println!(
                "Temp dir root: {}",
                fg_lizard_green(temp_dir_root.inner.display().to_string())
            );

            assert!(temp_dir_root.inner.exists());

            let copy_of_path = temp_dir_root.inner.clone();

            // On Windows, `remove_dir_all` fails if CWD is inside the directory.
            #[cfg(windows)]
            std::env::set_current_dir(std::env::temp_dir()).ok();

            drop(temp_dir_root);

            #[cfg(windows)]
            wait_for_deletion(&copy_of_path);
            assert!(!copy_of_path.exists());
        }

        ok!()
    }

    #[test]
    fn test_temp_dir() {
        let temp_dir = try_create_temp_dir().expect("conversion error");
        println!(
            "Temp dir: {}",
            fg_lizard_green(temp_dir.inner.display().to_string())
        );

        assert!(temp_dir.inner.exists());
    }

    #[test]
    fn test_temp_dir_try_join() {
        let temp_dir = try_create_temp_dir().expect("conversion error");
        let expected_prefix = temp_dir.inner.display().to_string();

        let new_sub_dir = temp_dir.try_join("test_set_file_executable").unwrap();
        let expected_postfix = new_sub_dir.display().to_string();

        let expected_full_path = new_sub_dir.display().to_string();

        assert!(temp_dir.exists());
        assert!(!new_sub_dir.exists());
        assert!(expected_full_path.starts_with(&expected_prefix));
        assert!(expected_full_path.ends_with(&expected_postfix));

        assert_eq!(
            temp_dir.try_join("../escape"),
            Err(TempDirChildPathError {
                path: PathBuf::from("../escape")
            })
        );
    }

    #[test]
    fn test_temp_dir_drop() {
        let temp_dir = try_create_temp_dir().expect("conversion error");

        let copy_of_path = temp_dir.inner.clone();
        println!(
            "Temp dir: {}",
            fg_lizard_green(copy_of_path.display().to_string())
        );

        drop(temp_dir);

        #[cfg(windows)]
        wait_for_deletion(&copy_of_path);
        assert!(!copy_of_path.exists());
    }

    #[test]
    fn test_temp_dir_try_create_subdir_and_error_branch() {
        let temp_dir = try_create_temp_dir().expect("create temp dir");

        // Creates nested subdirectories relative to `temp_dir`.
        let nested_dir = temp_dir.try_create_subdir("nested/sub").unwrap();
        assert_eq!(nested_dir, temp_dir.try_join("nested/sub").unwrap());
        assert!(nested_dir.is_dir());

        // Returns `TempDirSubdirError::CreateDir` when blocked by a regular file.
        let blocking_file = temp_dir.try_join("blocking_file").unwrap();
        std::fs::write(&blocking_file, b"file").unwrap();
        let res_blocked = temp_dir.try_create_subdir("blocking_file/child");
        assert!(matches!(res_blocked, Err(TempDirSubdirError::CreateDir(_))));

        // Rejects paths escaping `temp_dir` with `TempDirSubdirError::InvalidChildPath`.
        let res_escape = temp_dir.try_create_subdir("../escape");
        assert!(matches!(
            res_escape,
            Err(TempDirSubdirError::InvalidChildPath(_))
        ));
    }
}
