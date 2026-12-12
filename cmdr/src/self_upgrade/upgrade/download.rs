// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{super::UpgradeError, Sha256Digest, ui_strings};
use futures_util::StreamExt;
use r3bl_tui::{Spinner, create_http_client};
use std::{fs::{self, File},
          io::Write,
          path::Path};
use tokio::signal;

// -------------------------------------------------------------------------------------------------
// Top-level Entry Points (Runtime Call-Site Adapters)
// -------------------------------------------------------------------------------------------------

/// Downloads and verifies the checksum of the pre-compiled archive.
///
/// # Errors
///
/// Returns [`UpgradeError`] on download failure, cancellation, or SHA-256 verification
/// failure.
///
/// [`UpgradeError`]: crate::self_upgrade::UpgradeError
pub async fn try_download_and_verify_archive(
    crate_name: &str,
    pinned_version: &str,
    archive_url: &str,
    sha256_url: &str,
    archive_path: &Path,
    maybe_spinner: Option<&Spinner>,
) -> Result<(), UpgradeError> {
    let client = create_http_client().map_err(UpgradeError::HttpClientCreateFailed)?;

    let expected_sha256 =
        sha256_checksum::try_fetch_expected_sha256(&client, sha256_url).await?;
    archive_stream::try_stream_archive_to_disk(
        &client,
        archive_url,
        archive_path,
        crate_name,
        pinned_version,
        maybe_spinner,
    )
    .await?;

    if let Some(spinner) = maybe_spinner {
        spinner.update_message(ui_strings::format_extract_and_replace_msg(
            crate_name,
            pinned_version,
        ));
    }

    sha256_checksum::try_verify_file_sha256(archive_path, expected_sha256)?;
    Ok(())
}

// -------------------------------------------------------------------------------------------------
// Inner Modules (Underlying Implementation & Domain Logic)
// -------------------------------------------------------------------------------------------------

/// SHA-256 checksum fetching and file verification.
pub mod sha256_checksum {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Verifies that the SHA-256 digest of `file_path` matches `expected`.
    ///
    /// # Errors
    ///
    /// Returns [`UpgradeError::ChecksumMismatch`] if the computed digest differs from
    /// `expected`, or [`UpgradeError::FileIo`] on file read failure.
    ///
    /// [`UpgradeError::ChecksumMismatch`]: crate::self_upgrade::UpgradeError::ChecksumMismatch
    /// [`UpgradeError::FileIo`]: crate::self_upgrade::UpgradeError::FileIo
    pub fn try_verify_file_sha256(
        file_path: &Path,
        expected: Sha256Digest,
    ) -> Result<(), UpgradeError> {
        let bytes = fs::read(file_path).map_err(|src_err| UpgradeError::FileIo {
            path: file_path.to_path_buf(),
            src_err,
        })?;
        let actual = Sha256Digest::from_bytes(&bytes);
        if actual != expected {
            return Err(UpgradeError::ChecksumMismatch { expected, actual });
        }
        Ok(())
    }

    /// Fetches and decodes the expected [`Sha256Digest`] from `sha256_url`.
    ///
    /// # Errors
    ///
    /// Returns [`UpgradeError`] on network failure, cancellation, or invalid checksum
    /// text.
    ///
    /// [`Sha256Digest`]: crate::self_upgrade::Sha256Digest
    /// [`UpgradeError`]: crate::self_upgrade::UpgradeError
    pub async fn try_fetch_expected_sha256(
        client: &reqwest::Client,
        sha256_url: &str,
    ) -> Result<Sha256Digest, UpgradeError> {
        let sha_resp = tokio::select! {
            _ = signal::ctrl_c() => return Err(UpgradeError::Cancelled),
            res = client.get(sha256_url).send() => {
                res.map_err(|src_err| UpgradeError::DownloadHttpFailed {
                    url: sha256_url.to_string(),
                    src_err,
                })?
            }
        };
        let sha_resp = sha_resp.error_for_status().map_err(|src_err| {
            UpgradeError::DownloadHttpFailed {
                url: sha256_url.to_string(),
                src_err,
            }
        })?;
        let sha_text = tokio::select! {
            _ = signal::ctrl_c() => return Err(UpgradeError::Cancelled),
            res = sha_resp.text() => {
                res.map_err(|src_err| UpgradeError::DownloadHttpFailed {
                    url: sha256_url.to_string(),
                    src_err,
                })?
            }
        };
        Sha256Digest::try_decode_hex_str(&sha_text).ok_or_else(|| {
            UpgradeError::InvalidSha256FileFormat { raw_text: sha_text }
        })
    }
}

/// HTTP streaming archive downloads to local storage.
pub mod archive_stream {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// Streams the binary archive from `archive_url` to disk at `archive_path`, updating
    /// `maybe_spinner` with progress percentage and megabytes.
    ///
    /// # Errors
    ///
    /// Returns [`UpgradeError`] on network failure, file writing failure, or user
    /// cancellation.
    pub async fn try_stream_archive_to_disk(
        client: &reqwest::Client,
        archive_url: &str,
        archive_path: &Path,
        crate_name: &str,
        pinned_version: &str,
        maybe_spinner: Option<&Spinner>,
    ) -> Result<(), UpgradeError> {
        let archive_resp = tokio::select! {
            _ = signal::ctrl_c() => return Err(UpgradeError::Cancelled),
            res = client.get(archive_url).send() => {
                res.map_err(|src_err| UpgradeError::DownloadHttpFailed {
                    url: archive_url.to_string(),
                    src_err,
                })?
            }
        };
        let archive_resp = archive_resp.error_for_status().map_err(|src_err| {
            UpgradeError::DownloadHttpFailed {
                url: archive_url.to_string(),
                src_err,
            }
        })?;
        let total_bytes = archive_resp.content_length();

        let mut dest_file =
            File::create(archive_path).map_err(|src_err| UpgradeError::FileIo {
                path: archive_path.to_path_buf(),
                src_err,
            })?;
        let mut downloaded_bytes: u64 = 0;
        let mut stream = archive_resp.bytes_stream();

        loop {
            tokio::select! {
                _ = signal::ctrl_c() => {
                    return Err(UpgradeError::Cancelled);
                }
                maybe_chunk = stream.next() => {
                    match maybe_chunk {
                        Some(Ok(chunk)) => {
                            dest_file
                                .write_all(&chunk)
                                .map_err(|src_err| UpgradeError::FileIo {
                                    path: archive_path.to_path_buf(),
                                    src_err,
                                })?;
                            downloaded_bytes = downloaded_bytes.saturating_add(
                                u64::try_from(chunk.len()).unwrap_or(u64::MAX),
                            );
                            if let Some(spinner) = maybe_spinner {
                                spinner.update_message(
                                    ui_strings::format_download_progress_msg(
                                        crate_name,
                                        pinned_version,
                                        downloaded_bytes,
                                        total_bytes,
                                    ),
                                );
                            }
                        }
                        Some(Err(src_err)) => {
                            return Err(UpgradeError::DownloadHttpFailed {
                                url: archive_url.to_string(),
                                src_err,
                            });
                        }
                        None => break,
                    }
                }
            }
        }

        dest_file
            .flush()
            .map_err(|src_err| UpgradeError::FileIo {
                path: archive_path.to_path_buf(),
                src_err,
            })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use r3bl_tui::{assert_eq2, try_create_temp_dir};

    #[test]
    fn test_verify_file_sha256() {
        let temp_dir = try_create_temp_dir().unwrap();
        let file_path = temp_dir.try_join("empty.bin").unwrap();
        fs::write(&file_path, b"").unwrap();

        let empty_digest = Sha256Digest::from_bytes(b"");
        assert!(
            sha256_checksum::try_verify_file_sha256(file_path.as_path(), empty_digest)
                .is_ok()
        );

        let zero_digest = Sha256Digest::try_decode_hex_str(
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .unwrap();
        match sha256_checksum::try_verify_file_sha256(file_path.as_path(), zero_digest) {
            Err(UpgradeError::ChecksumMismatch { expected, actual }) => {
                assert_eq2!(expected, zero_digest);
                assert_eq2!(actual, empty_digest);
            }
            other => panic!("Expected Err(ChecksumMismatch), got {other:?}"),
        }
    }

    #[test]
    fn test_verify_file_sha256_nonexistent_file() {
        let temp_dir = try_create_temp_dir().unwrap();
        let nonexistent = temp_dir.try_join("nonexistent.bin").unwrap();
        let res_verify = sha256_checksum::try_verify_file_sha256(
            nonexistent.as_path(),
            Sha256Digest::from_bytes(b""),
        );
        assert!(matches!(res_verify, Err(UpgradeError::FileIo { .. })));
    }

    #[tokio::test]
    async fn test_fetch_expected_sha256_unreachable_url() {
        let client = create_http_client().unwrap();
        let res_sha256 = sha256_checksum::try_fetch_expected_sha256(
            &client,
            "http://127.0.0.1:1/nonexistent.sha256",
        )
        .await;
        assert!(matches!(
            res_sha256,
            Err(UpgradeError::DownloadHttpFailed { .. })
        ));
    }
}
