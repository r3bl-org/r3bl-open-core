// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::super::{UpgradeError, archive};
use flate2::read::GzDecoder;
use r3bl_tui::{ExecFileError, TempDirChildPath, TempDirError, TempDirPathEscapeError,
               try_set_file_executable};
use std::{env::current_exe,
          fs::{self, File},
          path::{Path, PathBuf}};

/// Extracts all binaries from `archive_path` into `extract_dir` and replaces executables.
///
/// # Errors
///
/// Returns [`UpgradeError`] if archive extraction or binary swapping fails.
pub fn try_extract_and_apply_archive(
    archive_path: &TempDirChildPath,
    extract_dir: &TempDirChildPath,
) -> Result<(), UpgradeError> {
    fs::create_dir_all(extract_dir).map_err(|src_err| UpgradeError::FileIo {
        path: PathBuf::from(extract_dir),
        src_err,
    })?;
    let extracted_files =
        archive_extraction::try_extract_archive_files(archive_path, extract_dir)?;
    if extracted_files.is_empty() {
        return Err(UpgradeError::EmptyArchive {
            archive_path: PathBuf::from(archive_path),
        });
    }
    binary_replacement::try_apply_extracted_binaries(&extracted_files)
}

/// Archive unpacking and file metadata filtering.
pub mod archive_extraction {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Unpacks a `.tar.gz` archive into `extract_dir` and returns the list of extracted
    /// regular file paths.
    ///
    /// # Errors
    ///
    /// Returns [`UpgradeError::ArchiveExtractFailed`] if decompression or extraction
    /// fails, [`UpgradeError::TempDir`] if an archive entry filename fails containment
    /// validation, or [`UpgradeError::SetExecutableFailed`] if setting file permissions
    /// fails.
    pub fn try_extract_archive_files(
        archive_path: &TempDirChildPath,
        extract_dir: &TempDirChildPath,
    ) -> Result<Vec<TempDirChildPath>, UpgradeError> {
        let map_extract_err = |src_err| UpgradeError::ArchiveExtractFailed {
            archive_path: PathBuf::from(archive_path),
            src_err,
        };
        let tar_gz = File::open(archive_path).map_err(map_extract_err)?;
        let tar_decoder = GzDecoder::new(tar_gz);
        let mut archive = tar::Archive::new(tar_decoder);

        let mut extracted_files = Vec::new();
        let entries = archive.entries().map_err(map_extract_err)?;

        for res_entry in entries {
            let mut entry = res_entry.map_err(map_extract_err)?;
            if !entry.header().entry_type().is_file() {
                continue;
            }
            let entry_path = entry.path().map_err(map_extract_err)?;
            let Some(base_name) = entry_path.file_name() else {
                continue;
            };
            let dest_path =
                extract_dir
                    .try_join(base_name)
                    .map_err(|TempDirPathEscapeError| {
                        UpgradeError::TempDir(TempDirError::InvalidChildPath(
                            base_name.into(),
                        ))
                    })?;
            entry.unpack(&dest_path).map_err(map_extract_err)?;
            try_set_file_executable(&dest_path)
                .map_err(UpgradeError::SetExecutableFailed)?;
            extracted_files.push(dest_path);
        }

        Ok(extracted_files)
    }

    /// Checks whether a file has a non-binary metadata extension (e.g. `.sha256`, `.md`).
    #[must_use]
    pub fn is_non_binary_metadata_file(path: &Path) -> bool {
        path.extension().is_some_and(|ext| {
            archive::NON_BINARY_EXTENSIONS
                .iter()
                .any(|&ignored| ext.eq_ignore_ascii_case(ignored))
        })
    }
}

/// In-place executable replacement and sibling executable updates.
pub mod binary_replacement {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Extracts the [`UTF-8`] filename (`&str`) from a [`Path`].
    ///
    /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
    #[must_use]
    pub fn path_file_name_str(path: &Path) -> Option<&str> { path.file_name()?.to_str() }

    /// Extracts the [`UTF-8`] file stem (`&str`) from a [`Path`].
    ///
    /// [`UTF-8`]: https://en.wikipedia.org/wiki/UTF-8
    #[must_use]
    pub fn path_file_stem_str(path: &Path) -> Option<&str> { path.file_stem()?.to_str() }

    /// Replaces the currently running executable via [`self_replace::self_replace`] and
    /// updates any sibling binaries included in the extracted archive (e.g. when `giti`
    /// upgrades `r3bl-cmdr`, it also updates `edi` and `env-source` in the same
    /// directory).
    ///
    /// # Errors
    ///
    /// Returns [`UpgradeError::BinarySwapFailed`] or
    /// [`UpgradeError::InvalidCurrentExePath`] if the current executable path cannot be
    /// resolved or if `self_replace` fails.
    pub fn try_apply_extracted_binaries(
        extracted_files: &[TempDirChildPath],
    ) -> Result<(), UpgradeError> {
        let current_exe_path = current_exe()
            .map_err(|src_err| UpgradeError::BinarySwapFailed { src_err })?;
        let current_exe_name =
            path_file_name_str(&current_exe_path).ok_or_else(|| {
                UpgradeError::InvalidCurrentExePath {
                    exe_path: current_exe_path.clone(),
                }
            })?;
        let install_dir = current_exe_path.parent().ok_or_else(|| {
            UpgradeError::InvalidCurrentExePath {
                exe_path: current_exe_path.clone(),
            }
        })?;

        let mut replaced_self = false;

        for extracted_file in extracted_files {
            let Some(file_name) = path_file_name_str(extracted_file.as_ref()) else {
                continue;
            };

            if archive_extraction::is_non_binary_metadata_file(extracted_file.as_ref()) {
                continue;
            }

            let current_stem =
                path_file_stem_str(&current_exe_path).unwrap_or(current_exe_name);
            let extracted_stem =
                path_file_stem_str(extracted_file.as_ref()).unwrap_or(file_name);

            if file_name.eq_ignore_ascii_case(current_exe_name)
                || extracted_stem.eq_ignore_ascii_case(current_stem)
            {
                self_replace::self_replace(extracted_file)
                    .map_err(|src_err| UpgradeError::BinarySwapFailed { src_err })?;
                replaced_self = true;
            } else {
                drop(try_replace_sibling_binary(
                    extracted_file,
                    install_dir,
                    file_name,
                ));
            }
        }

        if !replaced_self && extracted_files.len() == 1 {
            self_replace::self_replace(&extracted_files[0])
                .map_err(|src_err| UpgradeError::BinarySwapFailed { src_err })?;
        }

        Ok(())
    }

    /// Stages and publishes a sibling executable from `extracted_file` into
    /// `install_dir` under `file_name`, using [`TempDir`] as an [RAII] drop guard for
    /// cleanup.
    ///
    /// On Unix, delegates to [`try_copy_exec_file`] (same-mount [`TempDir`] staging via
    /// `/bin/cp -pf --` plus atomic [`fs::rename`]) to prevent forward and reverse
    /// [`ETXTBSY`] races. On non-Unix platforms, creates a same-mount [`TempDir`] via
    /// [`TempDir::try_new_in`], stages `extracted_file` via [`fs::copy`], and
    /// publishes via [`fs::rename`] with an [`fs::copy`] fallback so [`TempDir`] drop
    /// always cleans up staged files.
    ///
    /// # Errors
    ///
    /// Returns [`ExecFileError`] produced by [`try_copy_exec_file`] on Unix, or by
    /// creating the staging [`TempDir`], validating `file_name`, copying, or renaming on
    /// non-Unix platforms.
    ///
    /// [`ETXTBSY`]: https://manpages.debian.org/execve.2
    /// [`fs::copy`]: std::fs::copy
    /// [`fs::rename`]: std::fs::rename
    /// [`TempDir::try_new_in`]: r3bl_tui::TempDir::try_new_in
    /// [`TempDir`]: r3bl_tui::TempDir
    /// [`try_copy_exec_file`]: r3bl_tui::try_copy_exec_file
    /// [RAII]: https://en.wikipedia.org/wiki/Resource_acquisition_is_initialization
    pub(in crate::self_upgrade::upgrade::swap) fn try_replace_sibling_binary(
        extracted_file: &TempDirChildPath,
        install_dir: &Path,
        file_name: &str,
    ) -> Result<(), ExecFileError> {
        let sibling_dest = install_dir.join(file_name);

        #[cfg(unix)]
        {
            use r3bl_tui::try_copy_exec_file;
            try_copy_exec_file(extracted_file, &sibling_dest)
        }

        #[cfg(not(unix))]
        {
            use r3bl_tui::TempDir;

            let staging_dir = TempDir::try_new_in(install_dir)
                .map_err(ExecFileError::StagingTempDir)?;
            let staged_file =
                staging_dir
                    .try_join(file_name)
                    .map_err(|TempDirPathEscapeError| {
                        ExecFileError::StagingTempDir(TempDirError::InvalidChildPath(
                            file_name.into(),
                        ))
                    })?;
            fs::copy(extracted_file, &staged_file).map_err(|io_error| {
                ExecFileError::FileIo {
                    path: PathBuf::from(&staged_file),
                    source_error: io_error,
                }
            })?;
            if fs::rename(&staged_file, &sibling_dest).is_err() {
                fs::copy(&staged_file, &sibling_dest).map_err(|io_error| {
                    ExecFileError::FileIo {
                        path: sibling_dest.clone(),
                        source_error: io_error,
                    }
                })?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use r3bl_tui::{TempDir, assert_eq2};

    #[test]
    fn test_extract_tar_gz_archive() {
        let temp_dir = TempDir::try_new().unwrap();
        let archive_path = temp_dir.try_join("test_suite.tar.gz").unwrap();

        {
            let tar_gz_file = File::create(&archive_path).unwrap();
            let enc = GzEncoder::new(tar_gz_file, Compression::default());
            let mut tar_builder = tar::Builder::new(enc);

            let data = b"#!/bin/sh\necho hello\n";
            let mut header = tar::Header::new_gnu();
            header.set_size(u64::try_from(data.len()).unwrap());
            header.set_mode(0o755);
            header.set_cksum();
            tar_builder
                .append_data(&mut header, "giti", &data[..])
                .unwrap();
            tar_builder.finish().unwrap();
        }

        let extract_dir = temp_dir.try_create_subdir("out").unwrap();
        let extracted =
            archive_extraction::try_extract_archive_files(&archive_path, &extract_dir)
                .unwrap();
        assert_eq2!(extracted.len(), 1);
        assert!(Path::new(&extracted[0]).ends_with("giti"));
        assert_eq2!(fs::read(&extracted[0]).unwrap(), b"#!/bin/sh\necho hello\n");
    }

    #[test]
    fn test_is_non_binary_metadata_file() {
        assert!(archive_extraction::is_non_binary_metadata_file(Path::new(
            "release.sha256"
        )));
        assert!(archive_extraction::is_non_binary_metadata_file(Path::new(
            "README.md"
        )));
        assert!(!archive_extraction::is_non_binary_metadata_file(Path::new(
            "r3bl-cmdr"
        )));
        assert!(!archive_extraction::is_non_binary_metadata_file(Path::new(
            "giti.exe"
        )));
    }

    #[test]
    fn test_path_file_name_and_stem() {
        let p = Path::new("/usr/local/bin/giti");
        assert_eq2!(binary_replacement::path_file_name_str(p), Some("giti"));
        assert_eq2!(binary_replacement::path_file_stem_str(p), Some("giti"));

        let p_with_ext = Path::new("giti.exe");
        assert_eq2!(
            binary_replacement::path_file_name_str(p_with_ext),
            Some("giti.exe")
        );
        assert_eq2!(
            binary_replacement::path_file_stem_str(p_with_ext),
            Some("giti")
        );
    }

    #[test]
    fn test_extract_and_apply_archive_empty_error() {
        let temp_dir = TempDir::try_new().unwrap();
        let archive_path = temp_dir.try_join("empty.tar.gz").unwrap();
        {
            let tar_gz_file = File::create(&archive_path).unwrap();
            let enc = GzEncoder::new(tar_gz_file, Compression::default());
            let mut tar_builder = tar::Builder::new(enc);
            tar_builder.finish().unwrap();
        }

        let extract_dir = temp_dir.try_join("out").unwrap();
        let res_extract = try_extract_and_apply_archive(&archive_path, &extract_dir);
        assert!(matches!(
            res_extract,
            Err(UpgradeError::EmptyArchive { ref archive_path })
                if archive_path.ends_with("empty.tar.gz")
        ));
    }

    #[test]
    fn test_try_replace_sibling_binary() {
        let temp_dir = TempDir::try_new().unwrap();
        let extract_dir = temp_dir.try_create_subdir("extract").unwrap();
        let install_dir = temp_dir.try_create_subdir("bin").unwrap();

        let v1_extracted = extract_dir.try_join("edi").unwrap();
        let v1_bytes = b"#!/bin/sh\necho edi-v1\n";
        fs::write(&v1_extracted, v1_bytes).unwrap();
        try_set_file_executable(&v1_extracted).unwrap();

        // Install a brand-new sibling binary.
        binary_replacement::try_replace_sibling_binary(
            &v1_extracted,
            install_dir.as_ref(),
            "edi",
        )
        .unwrap();
        let installed_path = install_dir.try_join("edi").unwrap();
        assert_eq2!(fs::read(&installed_path).unwrap(), v1_bytes);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&installed_path).unwrap().permissions().mode();
            assert_eq2!(mode & 0o777, 0o755);
        }

        // Overwrite the existing sibling binary.
        let v2_extracted = extract_dir.try_join("edi_v2").unwrap();
        let v2_bytes = b"#!/bin/sh\necho edi-v2\n";
        fs::write(&v2_extracted, v2_bytes).unwrap();
        try_set_file_executable(&v2_extracted).unwrap();

        binary_replacement::try_replace_sibling_binary(
            &v2_extracted,
            install_dir.as_ref(),
            "edi",
        )
        .unwrap();
        assert_eq2!(fs::read(&installed_path).unwrap(), v2_bytes);

        // Verify zero leftover staging directories remain in `install_dir`.
        let leftover_dirs: Vec<_> = fs::read_dir(&install_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|ft| ft.is_dir()))
            .collect();
        assert!(
            leftover_dirs.is_empty(),
            "unexpected leftover staging directories: {leftover_dirs:?}"
        );

        // Missing install directory fails with `StagingTempDir(Io)`.
        let missing_dir = temp_dir.try_join("missing_bin").unwrap();
        let res_missing = binary_replacement::try_replace_sibling_binary(
            &v2_extracted,
            missing_dir.as_ref(),
            "edi",
        );
        assert!(matches!(
            res_missing,
            Err(ExecFileError::StagingTempDir(TempDirError::Io { .. }))
        ));
    }
}
