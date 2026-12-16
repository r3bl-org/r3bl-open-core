// Copyright (c) 2024-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{TempDir, TempDirPathEscapeError, validate::validate_child_path};
use std::{borrow::Cow,
          ffi::OsStr,
          path::{Path, PathBuf}};

/// A path guaranteed to remain [lexically][lex] inside its parent [`TempDir`] as long as
/// you build paths through this module's API.
///
/// # Why?
///
/// Using this newtype wrapper instead of the inner [`PathBuf`] (which does not implement
/// [`std::ops::Deref`]) keeps [`validate_child_path()`] enforced across chained joins so
/// callers cannot bypass containment with `child.join("../../escape")`.
///
/// External callers obtain a [`TempDirChildPath`] exclusively through
/// [`TempDir::try_join()`] or [`TempDir::try_create_subdir()`], and extend it through
/// [`Self::try_join()`]. Each step runs [`validate_child_path()`] purely in memory
/// without touching the filesystem, permitting only [`Component::Normal`] and
/// [`Component::CurDir`] segments while rejecting [`Component::ParentDir`] (`..`),
/// [`Component::RootDir`], and [`Component::Prefix`]. Validation is purely [lexical][lex]
/// and does not resolve symlinks on disk.
///
/// [`Component::CurDir`]: std::path::Component::CurDir
/// [`Component::Normal`]: std::path::Component::Normal
/// [`Component::ParentDir`]: std::path::Component::ParentDir
/// [`Component::Prefix`]: std::path::Component::Prefix
/// [`Component::RootDir`]: std::path::Component::RootDir
/// [`TempDir::try_create_subdir()`]: TempDir::try_create_subdir
/// [`TempDir::try_join()`]: TempDir::try_join
/// [lex]: validate_child_path
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TempDirChildPath {
    inner: PathBuf,
}

impl TempDirChildPath {
    /// Creates a [`TempDirChildPath`] [lexically] contained inside `parent`.
    ///
    /// # Arguments
    ///
    /// - `parent`: The owning [`TempDir`] whose root path anchors the resulting child
    ///   path.
    /// - `sub_dir_path`: A relative file or directory path inside `parent` (e.g.,
    ///   `"file.txt"`, `"foo/bar/baz"`, `"."`, or `""` for `parent` itself). Evaluated
    ///   purely in memory without touching the filesystem. Must contain only
    ///   [`Component::Normal`] or [`Component::CurDir`] segments (rejects
    ///   [`Component::ParentDir`] (`..`), [`Component::RootDir`], and
    ///   [`Component::Prefix`]).
    ///
    /// # Errors
    ///
    /// Returns [`TempDirPathEscapeError`] if `sub_dir_path` fails [lexical validation].
    ///
    /// [`Component::CurDir`]: std::path::Component::CurDir
    /// [`Component::Normal`]: std::path::Component::Normal
    /// [`Component::ParentDir`]: std::path::Component::ParentDir
    /// [`Component::Prefix`]: std::path::Component::Prefix
    /// [`Component::RootDir`]: std::path::Component::RootDir
    /// [lexical validation]: validate_child_path
    /// [lexically]: validate_child_path
    pub(in crate::core::script::temp_dir) fn try_new(
        parent: &TempDir,
        sub_dir_path: impl AsRef<Path>,
    ) -> Result<Self, TempDirPathEscapeError> {
        let sub_dir_path =
            validate_child_path(sub_dir_path.as_ref()).ok_or(TempDirPathEscapeError)?;
        let parent_path: &Path = parent.as_ref();
        let child_path = parent_path.join(sub_dir_path);
        Ok(Self { inner: child_path })
    }

    /// Joins a validated relative path onto this [`TempDirChildPath`], preserving
    /// [lexical containment] inside the parent [`TempDir`].
    ///
    /// # Arguments
    ///
    /// - `rel_path`: A relative path segment or nested path to append (e.g.,
    ///   `"leaf.txt"`, `"crates/member_a"`, `"."`, or `""`). Evaluated purely in memory
    ///   without touching the filesystem. Must contain only [`Component::Normal`] or
    ///   [`Component::CurDir`] segments (rejects [`Component::ParentDir`] (`..`),
    ///   [`Component::RootDir`], and [`Component::Prefix`]).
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
    /// [lexical containment]: validate_child_path
    /// [lexical validation]: validate_child_path
    pub fn try_join(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Result<Self, TempDirPathEscapeError> {
        let sub_path =
            validate_child_path(rel_path.as_ref()).ok_or(TempDirPathEscapeError)?;
        Ok(Self {
            inner: self.inner.join(sub_path),
        })
    }

    /// Converts the underlying path to a [`UTF-8`] string, replacing invalid sequences.
    ///
    /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
    #[must_use]
    pub fn to_string_lossy(&self) -> Cow<'_, str> { self.inner.to_string_lossy() }
}

/// Test fixtures.
#[cfg(any(test, doc))]
impl TempDirChildPath {
    /// Returns `true` if the path currently exists on disk.
    #[must_use]
    pub fn exists(&self) -> bool { self.inner.exists() }

    /// Returns `true` if the path exists and points to a directory.
    #[must_use]
    pub fn is_dir(&self) -> bool { self.inner.is_dir() }

    /// Returns `true` if the path exists and points to a regular file.
    #[must_use]
    pub fn is_file(&self) -> bool { self.inner.is_file() }
}

/// Allows passing [`TempDirChildPath`] directly to filesystem and process APIs such as
/// [`std::fs::metadata`], [`std::fs::write`], and
/// [`std::process::Command::current_dir`].
impl AsRef<Path> for TempDirChildPath {
    fn as_ref(&self) -> &Path { &self.inner }
}

/// Allows passing [`TempDirChildPath`] to OS-string APIs such as
/// [`std::process::Command::arg`] and constructing `PathBuf::from(&child)` for error
/// payloads.
impl AsRef<OsStr> for TempDirChildPath {
    fn as_ref(&self) -> &OsStr { self.inner.as_os_str() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_try_new_valid_relative_and_empty() -> miette::Result<()> {
        let temp_dir = TempDir::try_new()?;
        let temp_dir_path: &Path = temp_dir.as_ref();
        let child_path = TempDirChildPath::try_new(&temp_dir, "child")?;
        assert_eq!(Path::new(&child_path), temp_dir_path.join("child"));

        let nested_path = TempDirChildPath::try_new(&temp_dir, "a/b/c")?;
        assert_eq!(Path::new(&nested_path), temp_dir_path.join("a/b/c"));

        let root_itself_path = TempDirChildPath::try_new(&temp_dir, "")?;
        assert_eq!(Path::new(&root_itself_path), temp_dir_path.join(""));

        let cur_dir_child_path = TempDirChildPath::try_new(&temp_dir, "./child")?;
        assert_eq!(
            Path::new(&cur_dir_child_path),
            temp_dir_path.join("./child")
        );
        Ok(())
    }

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_try_new_rejects_absolute_and_parent_dir_traversal() -> miette::Result<()> {
        let temp_dir = TempDir::try_new()?;
        let abs_path = std::env::temp_dir();
        assert_eq!(
            TempDirChildPath::try_new(&temp_dir, &abs_path),
            Err(TempDirPathEscapeError)
        );
        assert_eq!(
            TempDirChildPath::try_new(&temp_dir, "../escape"),
            Err(TempDirPathEscapeError)
        );
        Ok(())
    }

    #[test]
    #[allow(clippy::missing_errors_doc)]
    fn test_temp_dir_child_path_try_join_chaining_and_escape_rejection()
    -> miette::Result<()> {
        let temp_dir = TempDir::try_new()?;
        let temp_dir_path: &Path = temp_dir.as_ref();
        let sub_path = temp_dir.try_join("sub")?;
        let leaf_path = sub_path.try_join("leaf.txt")?;
        assert_eq!(
            Path::new(&leaf_path),
            temp_dir_path.join("sub").join("leaf.txt")
        );

        assert_eq!(
            sub_path.try_join("../../escape"),
            Err(TempDirPathEscapeError)
        );
        let abs_path = std::env::temp_dir();
        assert_eq!(sub_path.try_join(&abs_path), Err(TempDirPathEscapeError));
        Ok(())
    }
}
