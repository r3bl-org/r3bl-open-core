// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Unhappy-path integration tests for open-source `rustup` + `cargo` source-build
//! fallback execution:
//! - [`CrateDistribution::OpenSource`] with unreachable archive and empty `PATH` (no
//!   `rustup`) returning [`UpgradeError::NoViableUpgradeSource`] with
//!   [`NoViableSourceReason::NoLocalToolchain`].
//! - Stub `rustup` succeeding on `--version` and exiting `1` on `toolchain install` ->
//!   short-circuits before invoking `cargo` (`cargo` absent from `invocations.log`) and
//!   returns [`UpgradeError::SourceBuildExitedNonZero`].
//! - Stub `cargo` emitting `OSC 9;4;2;0` ([`OscPtyEvent::BuildError`]) and exiting `1` ->
//!   returns [`UpgradeError::SourceBuildExitedNonZero`].
//!
//! All failure paths run in an isolated Controller / Controlled subprocess and leave no
//! cooldown timestamp file on disk ([`GateStatusError::MetadataReadFailed`] with
//! [`ErrorKind::NotFound`]).
//!
//! [`CrateDistribution::OpenSource`]: crate::self_upgrade::CrateDistribution::OpenSource
//! [`GateStatusError::MetadataReadFailed`]: crate::self_upgrade::GateStatusError::MetadataReadFailed
//! [`NoViableSourceReason::NoLocalToolchain`]: crate::self_upgrade::NoViableSourceReason::NoLocalToolchain
//! [`OscPtyEvent::BuildError`]: r3bl_tui::OscPtyEvent::BuildError
//! [`UpgradeError::NoViableUpgradeSource`]: crate::self_upgrade::UpgradeError::NoViableUpgradeSource
//! [`UpgradeError::SourceBuildExitedNonZero`]: crate::self_upgrade::UpgradeError::SourceBuildExitedNonZero

use super::{super::per_process_start_latch::PerProcessStartLatch, test_fixtures::*};
use crate::{CrateDistribution, CrateVersion, GateStatusError, JsoncScalar,
            NoViableSourceReason, RemoteVersionCheckGate, UpgradeConfig, UpgradeError,
            UpgradePolicy, UpgradeStrategy, UserFeedbackChannel, self_upgrade::*};
use r3bl_tui::{TempDirChildPath, assert_eq2, try_create_temp_dir};
use std::io::ErrorKind;

const NO_TOOLCHAIN_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::install_via_rustup_unhappy_paths::test_open_source_unreachable_archive_with_empty_path_returns_no_local_toolchain";
const RUSTUP_NONZERO_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::install_via_rustup_unhappy_paths::test_rustup_nonzero_exit_short_circuits_before_cargo";
const CARGO_BUILD_ERROR_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::install_via_rustup_unhappy_paths::test_cargo_build_error_osc_and_nonzero_exit_returns_upgrade_failed";

#[test]
fn test_open_source_unreachable_archive_with_empty_path_returns_no_local_toolchain() {
    MockToolchain::Absent.run_isolated_test(
        NO_TOOLCHAIN_FILTER,
        || {
            run_open_source_failure_controlled(|err| {
                assert!(matches!(
                    err,
                    UpgradeError::NoViableUpgradeSource {
                        crate_distribution: CrateDistribution::OpenSource,
                        reason: NoViableSourceReason::NoLocalToolchain,
                        ..
                    }
                ));
            });
        },
        |recorded_commands| assert!(recorded_commands.is_empty()),
    );
}

#[test]
fn test_rustup_nonzero_exit_short_circuits_before_cargo() {
    MockToolchain::RustupNonZeroAfterProbe.run_isolated_test(
        RUSTUP_NONZERO_FILTER,
        || {
            run_open_source_failure_controlled(|err| {
                assert!(
                    matches!(err, UpgradeError::SourceBuildExitedNonZero { status } if !status.success()),
                    "Expected SourceBuildExitedNonZero, got {err:?}"
                );
            });
        },
        |recorded_commands| {
            assert_eq2!(
                recorded_commands,
                vec![
                    "rustup --version",
                    "rustup toolchain install nightly --force",
                ]
            );
        },
    );
}

#[test]
fn test_cargo_build_error_osc_and_nonzero_exit_returns_upgrade_failed() {
    MockToolchain::CargoBuildErrorOscNonZero.run_isolated_test(
        CARGO_BUILD_ERROR_FILTER,
        || {
            run_open_source_failure_controlled(|err| {
                assert!(
                    matches!(err, UpgradeError::SourceBuildExitedNonZero { status } if !status.success()),
                    "Expected SourceBuildExitedNonZero, got {err:?}"
                );
            });
        },
        |recorded_commands| {
            assert_eq2!(
                recorded_commands,
                vec![
                    "rustup --version",
                    "rustup toolchain install nightly --force",
                    "cargo +nightly install r3bl-cmdr --version 9.9.9 --force",
                ]
            );
        },
    );
}

fn run_open_source_failure_controlled(assert_err: impl FnOnce(&UpgradeError)) {
    // Arrange.
    PerProcessStartLatch::reset_for_testing();
    let dead_url = placeholder_release_base_url().with_closed_socket_addr();
    let res_server_spawn =
        manifest_server::spawn_success(manifest_upgrade_available_open_source(&dead_url));
    let cooldown_temp_dir = try_create_temp_dir().unwrap();
    let config = UpgradeConfig::new(
        "r3bl-cmdr",
        CrateVersion::try_parse("0.0.25").unwrap(),
        UserFeedbackChannel::Quiet,
        UpgradePolicy::Enabled(UpgradeStrategy::Immediate),
        res_server_spawn.endpoint_url.clone(),
        RemoteVersionCheckGate::new_temp_dir(
            TempDirChildPath::try_new(&cooldown_temp_dir, "").unwrap(),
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
