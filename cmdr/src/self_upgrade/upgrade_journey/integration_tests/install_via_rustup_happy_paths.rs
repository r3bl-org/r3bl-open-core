// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Happy-path integration tests for [`UpgradeSource::BuildFromSourceRustup`] fallback
//! execution (`rustup toolchain install nightly --force` + `cargo +nightly install` with
//! [`OSC`] `9;4` progress events in a [`PTY`]).
//!
//! # Why Subprocess Isolation Is Required
//!
//! [`UpgradeSource::try_resolve`], [`UpgradeSource::try_fallback_to_source`], and
//! [`run_source_build_with_spinner`] locate `rustup` and `cargo` via `$PATH`. Because
//! modifying environment variables in-process is unsafe in multi-threaded test runners,
//! these tests use the **Controller / Controlled** pattern:
//! 1. **Controller**: Uses [`MockToolchainSandbox`] to create mock `rustup` and
//!    `cargo` executables in a disposable `temp_dir/bin/` directory (formatting [`OSC`]
//!    `9;4` sequences via [`OscSequence::ProgressUpdate`] and
//!    [`OscSequence::ProgressCleared`]), replaces `PATH` with a hermetic path (plus
//!    sandboxed `RUSTUP_HOME`/`CARGO_HOME`), and spawns a child test runner process with
//!    [`ENV_VAR_KEY_ISOLATED_PROCESS`] set.
//! 2. **Controlled**: Runs [`UpgradeJourney::start`] (and
//!    [`DeferredUpgradeOutcome::handle_upgrade_on_exit`] for deferred auto mode) either
//!    with a closed release archive port (`HEAD` unreachable) or against
//!    [`archive_server::spawn_archive_get_error`] (`HEAD 200`, `GET *.tar.gz` HTTP 500
//!    triggering [`UpgradeSource::try_fallback_to_source`]), driving the mock `rustup`
//!    and `cargo` binaries through [`PtySessionBuilder`].
//!
//! [`archive_server::spawn_archive_get_error`]:
//!     super::test_fixtures::archive_server::spawn_archive_get_error
//! [`DeferredUpgradeOutcome::handle_upgrade_on_exit`]:
//!     crate::self_upgrade::DeferredUpgradeOutcome::handle_upgrade_on_exit
//! [`ENV_VAR_KEY_ISOLATED_PROCESS`]: r3bl_tui::ENV_VAR_KEY_ISOLATED_PROCESS
//! [`MockToolchainSandbox`]: super::test_fixtures::MockToolchainSandbox
//! [`OSC`]: r3bl_tui::OscSequence
//! [`OscSequence::ProgressCleared`]: r3bl_tui::OscSequence::ProgressCleared
//! [`OscSequence::ProgressUpdate`]: r3bl_tui::OscSequence::ProgressUpdate
//! [`PTY`]: https://en.wikipedia.org/wiki/Pseudoterminal
//! [`PtySessionBuilder`]: r3bl_tui::core::pty::PtySessionBuilder
//! [`run_source_build_with_spinner`]: crate::self_upgrade::run_source_build_with_spinner
//! [`UpgradeJourney::start`]: crate::self_upgrade::UpgradeJourney::start
//! [`UpgradeSource::BuildFromSourceRustup`]:
//!     crate::self_upgrade::UpgradeSource::BuildFromSourceRustup
//! [`UpgradeSource::try_fallback_to_source`]:
//!     crate::self_upgrade::UpgradeSource::try_fallback_to_source
//! [`UpgradeSource::try_resolve`]: crate::self_upgrade::UpgradeSource::try_resolve

use super::{super::per_process_start_latch::PerProcessStartLatch, test_fixtures::*};
use crate::{CrateDistribution, CrateVersion, GateStatus, JsoncScalar,
            RemoteVersionCheckGate, UpgradeActionOnExit, UpgradeConfig, UpgradePolicy,
            UpgradeStrategy, UserFeedbackChannel, self_upgrade::*};
use r3bl_tui::{TempDirChildPath, assert_eq2, try_create_temp_dir};

const IMMEDIATE_HEAD_UNREACHABLE_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::install_via_rustup_happy_paths::test_immediate_head_unreachable_runs_rustup_and_cargo_in_pty";
const DEFERRED_HEAD_UNREACHABLE_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::install_via_rustup_happy_paths::test_deferred_auto_head_unreachable_runs_rustup_and_cargo_in_pty";
const MID_STREAM_GET_500_FILTER: &str = "self_upgrade::upgrade_journey::integration_tests::install_via_rustup_happy_paths::test_mid_stream_archive_get_500_falls_back_to_rustup_and_cargo_in_pty";

#[test]
fn test_immediate_head_unreachable_runs_rustup_and_cargo_in_pty() {
    if MockToolchainSandbox::is_controlled_process() {
        run_head_unreachable_controlled(UpgradeStrategy::Immediate);
        return;
    }
    run_install_via_rustup_happy_controller(IMMEDIATE_HEAD_UNREACHABLE_FILTER);
}

#[test]
fn test_deferred_auto_head_unreachable_runs_rustup_and_cargo_in_pty() {
    if MockToolchainSandbox::is_controlled_process() {
        run_head_unreachable_controlled(UpgradeStrategy::Deferred(
            UpgradeActionOnExit::Auto,
        ));
        return;
    }
    run_install_via_rustup_happy_controller(DEFERRED_HEAD_UNREACHABLE_FILTER);
}

#[test]
fn test_mid_stream_archive_get_500_falls_back_to_rustup_and_cargo_in_pty() {
    if MockToolchainSandbox::is_controlled_process() {
        run_mid_stream_get_500_controlled();
        return;
    }
    run_install_via_rustup_happy_controller(MID_STREAM_GET_500_FILTER);
}

/// Controller: runs `test_filter` inside a [`MockToolchainSandbox`] configured with
/// [`MockToolchainBehavior::Happy`] and asserts all 3 toolchain invocations succeeded in
/// order.
fn run_install_via_rustup_happy_controller(test_filter: &str) {
    let sandbox = MockToolchainSandbox::new(MockToolchainBehavior::Happy);
    sandbox.run_controlled_process(test_filter);

    // Verify the exact sequence of CLI invocations recorded by the mock toolchain.
    let logged_lines = sandbox.read_invocations();
    assert_eq2!(
        logged_lines,
        vec![
            "rustup --version",
            "rustup toolchain install nightly --force",
            "cargo +nightly install r3bl-cmdr --version 9.9.9 --force",
        ]
    );
}

fn run_head_unreachable_controlled(strategy: UpgradeStrategy) {
    // Obtain a guaranteed-closed local port so the release archive `HEAD` probe fails
    // and triggers the open-source `rustup` + `cargo install` fallback.
    let dead_url = placeholder_release_base_url().with_closed_socket_addr();
    let res_server_spawn =
        manifest_server::spawn_success(manifest_upgrade_available_open_source(&dead_url));
    execute_and_assert_upgraded_controlled(strategy, res_server_spawn);
}

fn run_mid_stream_get_500_controlled() {
    let res_server_spawn = archive_server::spawn_archive_get_error(
        CrateDistribution::OpenSource,
        blocks::HTTP_500_INTERNAL_SERVER_ERROR,
    );
    execute_and_assert_upgraded_controlled(UpgradeStrategy::Immediate, res_server_spawn);
}

fn execute_and_assert_upgraded_controlled(
    strategy: UpgradeStrategy,
    res_server_spawn: ServerSpawnResult,
) {
    // Arrange.
    PerProcessStartLatch::reset_for_testing();
    let cooldown_temp_dir = try_create_temp_dir().unwrap();
    let config = UpgradeConfig::new(
        "r3bl-cmdr",
        CrateVersion::try_parse("0.0.25").unwrap(),
        UserFeedbackChannel::Quiet,
        UpgradePolicy::Enabled(strategy),
        res_server_spawn.endpoint_url.clone(),
        RemoteVersionCheckGate::new_temp_dir(
            TempDirChildPath::try_new(&cooldown_temp_dir, "").unwrap(),
            None,
        ),
    );

    // Act & Assert.
    let start_outcome = UpgradeJourney::new(config.clone()).start();
    match strategy {
        UpgradeStrategy::Immediate => {
            res_server_spawn.assert_each_mock_called_once();
            match start_outcome {
                StartOutcome::ImmediateUpgrade(ImmediateUpgradeOutcome::Completed(
                    journey,
                )) => {
                    assert_eq2!(
                        journey.get_state().metadata.version,
                        CrateVersion::try_parse("9.9.9").unwrap()
                    );
                    assert!(matches!(
                        journey.get_state().resolution,
                        UpgradeResolution::Upgraded
                    ));
                }
                other => {
                    panic!(
                        "Expected ImmediateUpgrade(Completed(Upgraded)), got {other:?}"
                    )
                }
            }
        }
        UpgradeStrategy::Deferred(_) => {
            let StartOutcome::DeferredUpgrade(deferred) = start_outcome else {
                panic!("Expected StartOutcome::DeferredUpgrade, got {start_outcome:?}");
            };
            assert!(matches!(
                deferred,
                DeferredUpgradeOutcome::DeferredCheckSpawned(_)
            ));
            let exit_outcome = deferred.handle_upgrade_on_exit();
            res_server_spawn.assert_each_mock_called_once();
            match exit_outcome {
                ExitOutcome::Completed(journey) => {
                    assert_eq2!(
                        journey.get_state().metadata.version,
                        CrateVersion::try_parse("9.9.9").unwrap()
                    );
                    assert!(matches!(
                        journey.get_state().resolution,
                        UpgradeResolution::Upgraded
                    ));
                }
                other => {
                    panic!("Expected ExitOutcome::Completed(Upgraded), got {other:?}")
                }
            }
        }
    }

    assert_eq2!(
        config
            .get_remote_version_check_gate()
            .try_check_gate_status().unwrap(),
        GateStatus::ClosedForCooldown
    );
}
