// Copyright (c) 2024-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use std::path::{Component, PathBuf};

/// Error returned by [`TempDir::try_new()`], [`TempDir::try_new_in()`], or
/// [`TempDir::try_create_subdir()`].
///
/// [`TempDir::try_create_subdir()`]: crate::TempDir::try_create_subdir
/// [`TempDir::try_new()`]: crate::TempDir::try_new
/// [`TempDir::try_new_in()`]: crate::TempDir::try_new_in
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum TempDirError {
    /// Rejected a base directory path that fails [lexical validation] (empty,
    /// [`Component::ParentDir`] (`..`), or Windows root-relative / drive-relative).
    ///
    /// [`Component::ParentDir`]: std::path::Component::ParentDir
    /// [lexical validation]: crate::TempDir#lexical-validation
    #[error(
        "base_dir must be non-empty and not contain parent ('{}') components: {}",
        Component::ParentDir.as_os_str().display(),
        .0.display()
    )]
    InvalidBaseDir(PathBuf),

    /// Rejected a subdirectory path that fails [lexical validation] against the
    /// [`TempDir`] root.
    ///
    /// [`TempDir`]: crate::TempDir
    /// [lexical validation]: super::validate::validate_child_path
    #[error(
        "sub_dir must be relative and not contain parent ('{}') components: {}",
        Component::ParentDir.as_os_str().display(),
        .0.display()
    )]
    InvalidChildPath(PathBuf),

    /// Failed to resolve or create the temporary directory or subdirectory on disk.
    #[error("Failed to resolve or create temporary directory '{}'", path.display())]
    Io {
        /// Directory path passed to [`std::path::absolute()`],
        /// [`std::fs::create_dir()`], or [`std::fs::create_dir_all()`].
        path: PathBuf,

        /// Underlying OS filesystem error.
        #[source]
        source_error: std::io::Error,
    },
}

/// Error returned by [`TempDir::try_join()`] or [`TempDirChildPath::try_join()`] when a
/// path contains any component other than [`Component::Normal`] or [`Component::CurDir`].
///
/// This is a zero-sized unit error (like [`std::path::StripPrefixError`]).
/// 1. Since we join paths in memory, this operation never touches the filesystem.
/// 2. The caller already holds the rejected path if they want to attach it to a
///    higher-level error (so there is no need to return the rejected path here).
///
/// [`Component::CurDir`]: std::path::Component::CurDir
/// [`Component::Normal`]: std::path::Component::Normal
/// [`TempDir::try_join()`]: crate::TempDir::try_join
/// [`TempDirChildPath::try_join()`]: crate::TempDirChildPath::try_join
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
#[error(
    "Path escapes temporary directory: must be relative and not contain parent ('{}') components",
    Component::ParentDir.as_os_str().display()
)]
pub struct TempDirPathEscapeError;
