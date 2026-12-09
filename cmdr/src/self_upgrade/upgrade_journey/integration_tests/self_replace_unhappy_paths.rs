// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Unhappy-path integration tests for binary release archive verification and extraction
//! ([`CrateDistribution::ClosedSource`], so archive download/verification errors never
//! fall back to `cargo install`):
//! - SHA-256 checksum mismatch -> [`UpgradeError::ChecksumMismatch`].
//! - `GET *.tar.gz` HTTP 500 after `HEAD 200` -> [`UpgradeError::DownloadHttpFailed`].
//! - Empty `.tar.gz` archive -> [`UpgradeError::EmptyArchive`].
//! - Corrupt non-gzip archive bytes -> [`UpgradeError::ArchiveExtractFailed`].
//!
//! All scenarios run in an isolated Coordinator / Worker subprocess on a copied
//! executable and assert that the executable bytes on disk remain unchanged, no sibling
//! binaries are created, and no cooldown timestamp file is created
//! ([`GateStatusError::MetadataReadFailed`] with [`ErrorKind::NotFound`]).
//!
//! [`CrateDistribution::ClosedSource`]: crate::self_upgrade::CrateDistribution::ClosedSource
//! [`GateStatusError::MetadataReadFailed`]: crate::self_upgrade::GateStatusError::MetadataReadFailed
//! [`UpgradeError::ArchiveExtractFailed`]: crate::self_upgrade::UpgradeError::ArchiveExtractFailed
//! [`UpgradeError::ChecksumMismatch`]: crate::self_upgrade::UpgradeError::ChecksumMismatch
//! [`UpgradeError::DownloadHttpFailed`]: crate::self_upgrade::UpgradeError::DownloadHttpFailed
//! [`UpgradeError::EmptyArchive`]: crate::self_upgrade::UpgradeError::EmptyArchive

use super::{super::per_process_start_latch::PerProcessStartLatch, test_fixtures::*};
use crate::{CrateDistribution, CrateVersion, GateStatusError, JsoncScalar,
            RemoteVersionCheckGate, Sha256Digest, UpgradeConfig, UpgradeError,
            UpgradePolicy, UpgradeStrategy, UserFeedbackChannel, self_upgrade::*};
use flate2::{Compression, write::GzEncoder};
use r3bl_tui::{assert_eq2, is_isolated_process, spawn_isolated_process_with,
               suppress_wer_dialogs, try_copy_exec_file_via_subprocess,
               try_create_temp_dir};
use std::{env, fs, io::ErrorKind, process::Command};

const ISOLATED_SELF_REPLACE_UNHAPPY_ENV_VAR: &str =
    "R3BL_TEST_SELF_REPLACE_UNHAPPY_ISOLATED";
const CHECKSUM_MISMATCH_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::self_replace_unhappy_paths::test_checksum_mismatch_fails_without_replacing_binary";
const ARCHIVE_GET_500_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::self_replace_unhappy_paths::test_archive_get_http_500_fails_without_replacing_binary";
const EMPTY_ARCHIVE_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::self_replace_unhappy_paths::test_empty_archive_fails_without_replacing_binary";
const CORRUPT_ARCHIVE_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::self_replace_unhappy_paths::test_corrupt_archive_fails_without_replacing_binary";
const NESTED_SPAWN_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::self_replace_unhappy_paths::test_self_replace_unhappy_coordinator_panics_on_nested_spawn";

#[test]
fn test_checksum_mismatch_fails_without_replacing_binary() {
    run_self_replace_unhappy_test(CHECKSUM_MISMATCH_FILTER, || {
        let current_exe_name = current_exe_filename();
        let archive_bytes =
            build_single_file_tar_gz(&current_exe_name, b"valid-tar-gz-payload");
        let actual_digest = Sha256Digest::from_bytes(&archive_bytes);
        let wrong_sha256 = Sha256Digest::try_decode_hex_str(
            "0000000000000000000000000000000000000000000000000000000000000000",
        )
        .unwrap();
        let res_server_spawn = archive_server::spawn_checksum_mismatch_closed_source(
            archive_bytes,
            wrong_sha256,
        );
        run_self_replace_unhappy_worker(res_server_spawn, |err| match err {
            UpgradeError::ChecksumMismatch { expected, actual } => {
                assert_eq2!(expected, &wrong_sha256);
                assert_eq2!(actual, &actual_digest);
            }
            other => panic!("Expected ChecksumMismatch, got {other:?}"),
        });
    });
}

#[test]
fn test_archive_get_http_500_fails_without_replacing_binary() {
    run_self_replace_unhappy_test(ARCHIVE_GET_500_FILTER, || {
        let res_server_spawn = archive_server::spawn_archive_get_error(
            CrateDistribution::ClosedSource,
            blocks::HTTP_500_INTERNAL_SERVER_ERROR,
        );
        run_self_replace_unhappy_worker(res_server_spawn, |err| match err {
            UpgradeError::DownloadHttpFailed { src_err, .. } => {
                assert_eq2!(
                    src_err.status(),
                    Some(reqwest::StatusCode::INTERNAL_SERVER_ERROR)
                );
            }
            other => panic!("Expected DownloadHttpFailed(500), got {other:?}"),
        });
    });
}

#[test]
fn test_empty_archive_fails_without_replacing_binary() {
    run_self_replace_unhappy_test(EMPTY_ARCHIVE_FILTER, || {
        let enc = GzEncoder::new(Vec::new(), Compression::default());
        let tar_builder = tar::Builder::new(enc);
        let enc = tar_builder.into_inner().unwrap();
        let empty_tar_gz = enc.finish().unwrap();

        let res_server_spawn =
            archive_server::spawn_closed_source_success(empty_tar_gz);
        run_self_replace_unhappy_worker(res_server_spawn, |err| {
            assert!(
                matches!(err, UpgradeError::EmptyArchive { .. }),
                "Expected EmptyArchive error, got {err:?}"
            );
        });
    });
}

#[test]
fn test_corrupt_archive_fails_without_replacing_binary() {
    run_self_replace_unhappy_test(CORRUPT_ARCHIVE_FILTER, || {
        let res_server_spawn = archive_server::spawn_closed_source_success(
            b"corrupt-not-a-gzip-archive".to_vec(),
        );
        run_self_replace_unhappy_worker(res_server_spawn, |err| {
            assert!(
                matches!(err, UpgradeError::ArchiveExtractFailed { .. }),
                "Expected ArchiveExtractFailed, got {err:?}"
            );
        });
    });
}

#[test]
fn test_self_replace_unhappy_coordinator_panics_on_nested_spawn() {
    if is_isolated_process() {
        let res = std::panic::catch_unwind(|| {
            run_self_replace_unhappy_coordinator(NESTED_SPAWN_FILTER);
        });
        assert!(
            res.is_err(),
            "Expected recursion guard panic when calling run_self_replace_unhappy_coordinator inside an isolated worker"
        );
        return;
    }

    let output = spawn_isolated_process_with(NESTED_SPAWN_FILTER, |cmd| {
        cmd.arg("--exact")
            .env(ISOLATED_SELF_REPLACE_UNHAPPY_ENV_VAR, "1");
    });

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "Nested-spawn recursion guard test failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        output.status,
    );
}

/// Dispatches between the isolated worker (inside the copied test binary) and the parent
/// coordinator so a missing early `return` cannot trigger a fork-bomb.
fn run_self_replace_unhappy_test(test_filter: &str, worker_fn: impl FnOnce()) {
    if env::var(ISOLATED_SELF_REPLACE_UNHAPPY_ENV_VAR).is_ok() {
        worker_fn();
        return;
    }
    run_self_replace_unhappy_coordinator(test_filter);
}

/// Coordinator: copies the test runner binary into a disposable temp directory, records
/// its initial SHA-256 digest, runs `test_filter` inside the child copy, and asserts the
/// copied binary bytes remain unchanged on disk.
fn run_self_replace_unhappy_coordinator(test_filter: &str) {
    // Failsafe against fork-bombs (which would also copy the test binary into `/tmp` at
    // every recursion depth) if invoked directly inside an isolated worker.
    assert!(
        env::var(ISOLATED_SELF_REPLACE_UNHAPPY_ENV_VAR).is_err(),
        "Cannot spawn a self_replace unhappy worker from inside an isolated worker \
         ({ISOLATED_SELF_REPLACE_UNHAPPY_ENV_VAR} is already set). Route the test \
         through `run_self_replace_unhappy_test` so the worker returns early."
    );

    suppress_wer_dialogs();

    let temp_dir = try_create_temp_dir().unwrap();
    let bin_dir = temp_dir.try_create_subdir("bin").unwrap();

    let current_exe = env::current_exe().unwrap();
    let exe_file_name = current_exe.file_name().unwrap();
    let isolated_exe = bin_dir.try_join(exe_file_name).unwrap();
    try_copy_exec_file_via_subprocess(&current_exe, &isolated_exe).unwrap();

    let original_digest = Sha256Digest::from_bytes(&fs::read(&isolated_exe).unwrap());

    let output = Command::new(&isolated_exe)
        .args(["--exact", test_filter, "--test-threads", "1", "--nocapture"])
        .env(ISOLATED_SELF_REPLACE_UNHAPPY_ENV_VAR, "1")
        .env("RUST_BACKTRACE", "1")
        .output()
        .expect("Failed to spawn isolated self_replace unhappy worker subprocess");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "Isolated self_replace unhappy worker failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        output.status,
    );

    // Verify executable bytes remained untouched on disk and no sibling binaries were
    // written.
    assert_eq2!(
        Sha256Digest::from_bytes(&fs::read(&isolated_exe).unwrap()),
        original_digest
    );
    assert!(!bin_dir.try_join("edi").unwrap().exists());
    assert!(!bin_dir.try_join("env-source").unwrap().exists());
}

fn run_self_replace_unhappy_worker(
    res_server_spawn: ServerSpawnResult,
    assert_err: impl FnOnce(&UpgradeError),
) {
    // Arrange.
    PerProcessStartLatch::reset_for_testing();
    let cooldown_temp_dir = try_create_temp_dir().unwrap();
    let config = UpgradeConfig::new(
        "r3bl-cmdr",
        CrateVersion::try_parse("0.0.25").unwrap(),
        UserFeedbackChannel::Quiet,
        UpgradePolicy::Enabled(UpgradeStrategy::Immediate),
        res_server_spawn.endpoint_url.clone(),
        RemoteVersionCheckGate::new_temp_dir(
            cooldown_temp_dir.try_join("").unwrap(),
            None,
        ),
    );
    // Act.
    let outcome = UpgradeJourney::new(config.clone()).start();

    // Assert.
    res_server_spawn.assert_each_mock_called_once();
    assert!(matches!(
        config
            .get_remote_version_check_gate()
            .try_check_gate_status(),
        Err(GateStatusError::MetadataReadFailed { src_err, .. })
            if src_err.kind() == ErrorKind::NotFound
    ));
    match outcome {
        StartOutcome::ImmediateUpgrade(ImmediateUpgradeOutcome::Completed(journey)) => {
            assert_eq2!(
                journey.get_state().metadata.version,
                CrateVersion::try_parse("9.9.9").unwrap()
            );
            match journey.get_state().resolution {
                UpgradeResolution::UpgradeFailed(UpgradeFailedError::PerformUpgrade(
                    ref err,
                )) => assert_err(err),
                ref other => {
                    panic!(
                        "Expected UpgradeResolution::UpgradeFailed(PerformUpgrade), got {other:?}"
                    )
                }
            }
        }
        other => {
            panic!("Expected ImmediateUpgrade(Completed(UpgradeFailed)), got {other:?}")
        }
    }
}

fn current_exe_filename() -> String {
    env::current_exe()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string()
}

fn build_single_file_tar_gz(entry_name: &str, bytes: &[u8]) -> Vec<u8> {
    let enc = GzEncoder::new(Vec::new(), Compression::default());
    let mut tar_builder = tar::Builder::new(enc);
    let mut header = tar::Header::new_gnu();
    header.set_size(u64::try_from(bytes.len()).unwrap());
    header.set_mode(0o755);
    header.set_cksum();
    tar_builder
        .append_data(&mut header, entry_name, bytes)
        .unwrap();
    let enc = tar_builder.into_inner().unwrap();
    enc.finish().unwrap()
}
