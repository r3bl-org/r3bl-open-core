// Copyright (c) 2024-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! In-memory lexical path validators for [`TempDir`] and [`TempDirChildPath`].
//!
//! This private (Folder-local) module has functions that return [`Option`] instead of
//! importing [`errors`]. Public API callers ([`TempDir`], [`TempDirChildPath`]) own the
//! error boundary and map [`None`] into domain errors.
//!
//! [`errors`]: mod@super::errors
//! [`TempDir`]: crate::TempDir
//! [`TempDirChildPath`]: crate::TempDirChildPath

use std::path::{Component, Path};

/// Rejects empty paths, any [`Component::ParentDir`] (`..`) component, and Windows
/// root-relative (`\foo`) or drive-relative (`C:foo`) paths before
/// [`std::path::absolute()`] runs, returning `Some(base_dir_path)` if valid or `None` if
/// invalid.
///
/// Validation inspects [`Path::components()`] in memory without touching the filesystem
/// or resolving symlinks on disk. See [`TempDir`]'s [lexical validation] contract for
/// full rules and platform examples.
///
/// # Arguments
///
/// - `base_dir_path`: Candidate base directory path (e.g., `"/tmp/base"`, `"."`, or
///   `"nested/sub"`). Accepts absolute paths without [`Component::ParentDir`] (`..`) and
///   non-empty relative paths with only [`Component::Normal`] or [`Component::CurDir`]
///   components; rejects empty paths, `..`, and Windows root-relative (`\foo`) or
///   drive-relative (`C:foo`) paths.
///
/// [`TempDir`]: crate::TempDir
/// [lexical validation]: crate::TempDir#lexical-validation
#[must_use]
pub fn validate_base_dir_path(base_dir_path: &Path) -> Option<&Path> {
    // Early return if path is empty.
    if base_dir_path.is_empty() {
        return None;
    }

    // Early return if ".." parent paths present.
    if base_dir_path
        .components()
        .any(|component| component == Component::ParentDir)
    {
        return None;
    }

    // Windows extra validations.
    #[cfg(windows)]
    {
        // On Windows, a valid path must have either both a drive prefix (`C:`) and a root
        // (`\`) (e.g., `C:\foo`), or neither (e.g., `foo`). Having only one produces a
        // root-relative (`\foo`) or drive-relative (`C:foo`) path that depends on hidden
        // drive state.
        let has_prefix = base_dir_path
            .components()
            .any(|component| matches!(component, Component::Prefix(_)));
        let has_root = base_dir_path
            .components()
            .any(|component| component == Component::RootDir);

        match (has_prefix, has_root) {
            // Valid: fully absolute (`C:\foo`) or purely relative (`foo`).
            (true, true) | (false, false) => {}
            // Invalid: root-relative (`\foo`) or drive-relative (`C:foo`).
            (false, true) | (true, false) => return None,
        }
    }

    Some(base_dir_path)
}

/// Ensures `rel_path` contains only [`Component::Normal`] or [`Component::CurDir`]
/// components (rejecting [`Component::ParentDir`], [`Component::RootDir`], and
/// [`Component::Prefix`]), returning `Some(rel_path)` if valid or `None` if invalid.
///
/// Validation inspects [`Path::components()`] in memory without touching the filesystem
/// or resolving symlinks on disk.
///
/// # Arguments
///
/// - `rel_path`: Candidate relative child path inside a [`TempDir`] (e.g., `"file.txt"`,
///   `"foo/bar/baz"`, `"."`, or `""`). Rejects parent traversal (`"../escape"`), absolute
///   paths (`"/abs"`), and Windows drive prefixes (`r"C:\abs"`).
///
/// [`TempDir`]: crate::TempDir
#[must_use]
pub fn validate_child_path(rel_path: &Path) -> Option<&Path> {
    let is_contained = rel_path
        .components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir));

    if !is_contained {
        return None;
    }

    Some(rel_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_base_dir_path_valid_and_invalid() {
        // Relative paths with only `CurDir` and `Normal` components pass.
        for valid_rel in [".", "nested/sub", "./nested/sub"] {
            assert_eq!(
                validate_base_dir_path(Path::new(valid_rel)),
                Some(Path::new(valid_rel)),
                "expected valid relative base dir for {valid_rel:?}"
            );
        }

        // Empty and relative `..` parent-traversal paths fail.
        for invalid in ["", "..", "../escape", "a/../escape"] {
            assert_eq!(
                validate_base_dir_path(Path::new(invalid)),
                None,
                "expected None for {invalid:?}"
            );
        }

        #[cfg(unix)]
        {
            for valid_abs in ["/", "/tmp/base", "/tmp/./base"] {
                assert_eq!(
                    validate_base_dir_path(Path::new(valid_abs)),
                    Some(Path::new(valid_abs)),
                    "expected valid Unix absolute base dir for {valid_abs:?}"
                );
            }
            for invalid_abs in ["/..", "/tmp/../escape"] {
                assert_eq!(
                    validate_base_dir_path(Path::new(invalid_abs)),
                    None,
                    "expected None for Unix absolute traversal {invalid_abs:?}"
                );
            }
        }

        #[cfg(windows)]
        {
            for valid_abs in [r"C:\", r"C:\Temp\base", r"C:\Temp\.\base"] {
                assert_eq!(
                    validate_base_dir_path(Path::new(valid_abs)),
                    Some(Path::new(valid_abs)),
                    "expected valid Windows absolute base dir for {valid_abs:?}"
                );
            }
            for invalid_win in [r"C:\Temp\..\escape", r"\rooted", "C:drive_rel"] {
                assert_eq!(
                    validate_base_dir_path(Path::new(invalid_win)),
                    None,
                    "expected None for Windows path {invalid_win:?}"
                );
            }
        }
    }

    #[test]
    fn test_validate_child_path_valid_and_invalid() {
        // Empty, `CurDir`, and `Normal` relative paths pass.
        for valid in ["", ".", "child", "./child", "a/b/c"] {
            assert_eq!(
                validate_child_path(Path::new(valid)),
                Some(Path::new(valid)),
                "expected valid child path for {valid:?}"
            );
        }

        // Parent-traversal paths fail, including interior `..` at depth >= 0.
        for invalid in ["..", "../escape", "a/../b", "a/../../escape"] {
            assert_eq!(
                validate_child_path(Path::new(invalid)),
                None,
                "expected None for {invalid:?}"
            );
        }

        #[cfg(unix)]
        for invalid_abs in ["/", "/abs/path"] {
            assert_eq!(
                validate_child_path(Path::new(invalid_abs)),
                None,
                "expected None for Unix absolute child path {invalid_abs:?}"
            );
        }

        #[cfg(windows)]
        for invalid_win in [r"C:\abs\path", r"\rooted", "C:drive_rel"] {
            assert_eq!(
                validate_child_path(Path::new(invalid_win)),
                None,
                "expected None for Windows child path {invalid_win:?}"
            );
        }
    }
}
