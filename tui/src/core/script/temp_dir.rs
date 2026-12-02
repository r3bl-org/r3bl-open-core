// Copyright (c) 2024-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use crate::generate_friendly_random_id;
use std::{fmt::{Display, Formatter},
          ops::Deref,
          path::{Component, Path, PathBuf}};

/// Error returned by [`try_create_temp_dir`] when creating the temporary directory on
/// disk fails.
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
#[error("Failed to create temporary directory '{}'", path.display())]
pub struct TempDirError {
    /// Temporary directory path passed to [`std::fs::create_dir_all`].
    pub path: PathBuf,

    /// Underlying OS filesystem error.
    #[source]
    pub src_err: std::io::Error,
}

#[derive(Debug)]
pub struct TempDir {
    pub inner: std::path::PathBuf,
}

impl TempDir {
    /// Join a path to the temporary directory.
    pub fn join<P: AsRef<Path>>(&self, path: P) -> std::path::PathBuf {
        self.inner.join(path)
    }
}

/// Creates a temporary directory. The directory is automatically deleted when the
/// [`TempDir`] struct is dropped.
///
/// You might want to use the [`crate::try_create_temp_dir_and_cd`!] macro instead,
/// which creates a subdirectory inside the temp dir and changes to that subdirectory.
///
/// # Errors
///
/// Returns [`TempDirError`] if:
/// - The temp directory cannot be created due to insufficient permissions
/// - The file system is full
/// - I/O errors occur during directory creation
pub fn try_create_temp_dir() -> Result<TempDir, TempDirError> {
    let root = std::env::temp_dir();
    let new_temp_dir = root.join(generate_friendly_random_id().as_str());
    std::fs::create_dir_all(&new_temp_dir).map_err(|src_err| TempDirError {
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
/// For spawning child commands inside an isolated working directory and environment
/// without mutating the current process's working directory, prefer
/// [`HermeticExecContext`].
///
/// [`HermeticExecContext`]: crate::HermeticExecContext
#[macro_export]
macro_rules! try_create_temp_dir_and_cd {
    ($sub_dir:expr) => {{
        let temp_dir_root = $crate::try_create_temp_dir()?;
        let sub_dir_path = temp_dir_root.join($sub_dir);
        $crate::try_mkdir(
            &sub_dir_path,
            $crate::MkdirOptions::CreateIntermediateDirectories,
        )?;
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

/// Allow access to the inner [`std::path::Path`] easily when using other APIs.
///
/// Implementing the [Deref] trait that exposes the inner [Path] is useful when using
/// other APIs that expect a [Path] instead of a [`TempDir`], such as:
/// - [`std::path::Path::join`]
///
/// # Example
///
/// ```no_run
/// use r3bl_tui::try_create_temp_dir;
/// let root = try_create_temp_dir().expect("conversion error");
/// let new_dir = root.join("test_set_file_executable");
/// ```
impl Deref for TempDir {
    type Target = std::path::PathBuf;

    fn deref(&self) -> &Self::Target { &self.inner }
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

/// Allow access to the inner [Path] easily when using other APIs.
///
/// Implementing the [`AsRef`] trait that exposes the inner [Path] is useful when using
/// other APIs that expect a [Path] instead of a [`TempDir`], such as:
/// - [`std::fs::create_dir_all`]
/// - [`std::fs::remove_dir_all`]
///
/// # Example
///
/// ```no_run
/// use r3bl_tui::try_create_temp_dir;
/// let root = try_create_temp_dir().expect("conversion error");
/// std::fs::create_dir_all(root.join("test_set_file_executable")).expect("conversion error");
/// std::fs::remove_dir_all(root).expect("conversion error");
/// ```
impl AsRef<Path> for TempDir {
    fn as_ref(&self) -> &Path { &self.inner }
}

/// Error returned by [`TempDirChildPath::try_new`] when `sub_dir` is absolute or
/// contains a parent-directory (`..`) component.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
#[error(
    "sub_dir must be relative and not contain parent components: {}",
    path.display()
)]
pub struct TempDirChildPathError {
    /// Invalid path rejected by [`TempDirChildPath::try_new`].
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempDirChildPath {
    inner: PathBuf,
}

impl TempDirChildPath {
    /// Creates a [`TempDirChildPath`] guaranteed to stay inside `parent`.
    ///
    /// # Errors
    ///
    /// Returns [`TempDirChildPathError`] if `arg_sub_dir` is absolute or contains a
    /// parent-directory (`..`) component.
    pub fn try_new(
        parent: &TempDir,
        arg_sub_dir: impl AsRef<Path>,
    ) -> Result<Self, TempDirChildPathError> {
        let sub_dir = arg_sub_dir.as_ref();
        let is_relative = sub_dir.is_relative();
        let has_parent_in_component =
            sub_dir.components().any(|c| c == Component::ParentDir);
        if !is_relative || has_parent_in_component {
            return Err(TempDirChildPathError {
                path: sub_dir.to_path_buf(),
            });
        }
        let child = parent.inner.join(sub_dir);
        Ok(Self { inner: child })
    }

    #[must_use]
    pub fn as_path_buf(&self) -> PathBuf { self.inner.clone() }
}

/// Needed for `fs::metadata` and `File::options().open()`.
impl AsRef<Path> for TempDirChildPath {
    fn as_ref(&self) -> &Path { &self.inner }
}

/// Allow easy access to inner [`PathBuf`] for APIs that expect it.
impl Deref for TempDirChildPath {
    type Target = std::path::PathBuf;

    fn deref(&self) -> &Self::Target { &self.inner }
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
            wait_for_deletion(&sub_dir);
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
    fn test_temp_dir_join() {
        let temp_dir = try_create_temp_dir().expect("conversion error");
        let expected_prefix = temp_dir.inner.display().to_string();

        let new_sub_dir = temp_dir.join("test_set_file_executable");
        let expected_postfix = new_sub_dir.display().to_string();

        let expected_full_path = new_sub_dir.display().to_string();

        assert!(temp_dir.exists());
        assert!(!new_sub_dir.exists());
        assert!(expected_full_path.starts_with(&expected_prefix));
        assert!(expected_full_path.ends_with(&expected_postfix));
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
}
