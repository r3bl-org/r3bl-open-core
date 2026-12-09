// Copyright (c) 2024-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Cross-platform helpers for marking regular files executable.

use std::{fs,
          path::{Path, PathBuf}};

/// Sets the file at the specified path to be executable by owner, group, and others.
/// - `bash` equivalent: `chmod +x file`
/// - Eg: `try_set_file_executable("some_file.sh")`
/// - The `file` must exist and be a regular file (not a directory).
///
/// # Cross-Platform Behavior
///
/// - 🐧 **Linux** & 🍎 **macOS**: Sets Unix mode bits to `0o755` via
///   [`fs::set_permissions`].
/// - 🪟 **Windows**: Validates that `file` exists and is a regular file, then returns
///   `Ok(())` without changing permissions (Windows uses file extensions and ACLs rather
///   than Unix mode bits).
///
/// # Errors
///
/// Returns [`FilePermissionsError`] if:
/// - The file does not exist ([`FilePermissionsError::MetadataReadFailed`]).
/// - The path points to a directory instead of a file
///   ([`FilePermissionsError::NotARegularFile`]).
/// - Insufficient permissions or an I/O error occurs while setting Unix mode bits
///   ([`FilePermissionsError::SetPermissionsFailed`]).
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

    #[cfg(not(target_os = "windows"))]
    {
        use std::{fs::Permissions, os::unix::fs::PermissionsExt};
        // Set execute permissions for owner, group, and others on this file. 755 means:
        // - 7 (owner): read (4) + write (2) + execute (1) = 7 (rwx)
        // - 5 (group): read (4) + execute (1) = 5 (r-x)
        // - 5 (others): read (4) + execute (1) = 5 (r-x)
        const EXEC_MODE: u32 = 0o755;
        fs::set_permissions(file, Permissions::from_mode(EXEC_MODE)).map_err(|src_err| {
            FilePermissionsError::SetPermissionsFailed {
                path: file.to_path_buf(),
                mode: EXEC_MODE,
                src_err,
            }
        })
    }

    #[cfg(target_os = "windows")]
    {
        ok!()
    }
}

/// Error returned by [`try_set_file_executable`] when inspecting metadata or updating
/// file mode bits fails.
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
}
