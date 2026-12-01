// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Happy-path integration tests for deferred upgrades on exit
//! ([`UpgradeStrategy::Deferred`]) via [`UpgradeJourney`].
//!
//! Covers:
//! - In-cooldown state skipping the check with `0` HTTP calls ([`ExitOutcome::Skipped`]).
//! - Not-in-cooldown state
//!   ([`RemoteVersionCheckGate::backdate_timestamp_file_for_testing`]) spawning the check
//!   thread and re-entering cooldown on [`ExitOutcome::UpToDate`].
//! - In-flight manifest check joined at exit with [`UpgradeActionOnExit::NotifyOnly`]
//!   returning [`UpgradeResolution::NotifiedOnly`] without entering cooldown.
//! - [`UpgradeActionOnExit::PromptToUpgrade`] in an isolated non-TTY subprocess returning
//!   [`UpgradeResolution::SkippedNonInteractive`] without entering cooldown.
//!
//! For happy-path `remote > current` installations under
//! [`UpgradeActionOnExit::Auto`], see [`super::self_replace_happy_paths`] (release
//! archive) and [`super::install_via_rustup_happy_paths`] (`rustup` + `cargo` source
//! fallback).
//!
//! [`ExitOutcome::Skipped`]: crate::self_upgrade::ExitOutcome::Skipped
//! [`ExitOutcome::UpToDate`]: crate::self_upgrade::ExitOutcome::UpToDate
//! [`RemoteVersionCheckGate::backdate_timestamp_file_for_testing`]: crate::self_upgrade::RemoteVersionCheckGate::backdate_timestamp_file_for_testing
//! [`UpgradeActionOnExit::Auto`]: crate::self_upgrade::UpgradeActionOnExit::Auto
//! [`UpgradeActionOnExit::NotifyOnly`]: crate::self_upgrade::UpgradeActionOnExit::NotifyOnly
//! [`UpgradeActionOnExit::PromptToUpgrade`]: crate::self_upgrade::UpgradeActionOnExit::PromptToUpgrade
//! [`UpgradeJourney`]: crate::self_upgrade::UpgradeJourney
//! [`UpgradeResolution::NotifiedOnly`]: crate::self_upgrade::UpgradeResolution::NotifiedOnly
//! [`UpgradeResolution::SkippedNonInteractive`]: crate::self_upgrade::UpgradeResolution::SkippedNonInteractive
//! [`UpgradeStrategy::Deferred`]: crate::self_upgrade::UpgradeStrategy::Deferred

use super::{super::per_process_start_latch::PerProcessStartLatch, test_fixtures::*};
use crate::{CrateName, CrateVersion, GateStatus, GateStatusError, JsoncScalar,
            RemoteVersionCheckGate, UpgradeActionOnExit, UpgradeConfig, UpgradePolicy,
            UpgradeStrategy, UserFeedbackChannel, self_upgrade::*};
use r3bl_tui::{TempDirChildPath, TerminalInteractiveStatus, assert_eq2,
               check_is_terminal_interactive, generate_async_isolated_process_test,
               generate_isolated_process_test, try_create_temp_dir};
use serial_test::serial;
use std::{io::{self, ErrorKind, Write},
          process::{Output, Stdio},
          time::Duration};

const NON_TTY_PROMPT_CONTROLLED_OK: &str = "NON_TTY_PROMPT_CONTROLLED_OK";

#[test]
#[serial]
fn test_in_cooldown_skips_with_zero_http_calls_sync() {
    scenario_in_cooldown_skips_with_zero_http_calls();
}

#[tokio::test]
#[serial]
async fn test_in_cooldown_skips_with_zero_http_calls_async() {
    scenario_in_cooldown_skips_with_zero_http_calls();
}

#[test]
#[serial]
fn test_not_in_cooldown_spawns_check_and_reenters_cooldown_on_up_to_date_sync() {
    scenario_not_in_cooldown_spawns_check_and_reenters_cooldown_on_up_to_date();
}

#[tokio::test]
#[serial]
async fn test_not_in_cooldown_spawns_check_and_reenters_cooldown_on_up_to_date_async() {
    scenario_not_in_cooldown_spawns_check_and_reenters_cooldown_on_up_to_date();
}

#[test]
#[serial]
fn test_inflight_check_joined_at_exit_with_notify_only_stays_not_in_cooldown_sync() {
    scenario_inflight_check_joined_at_exit_with_notify_only_stays_not_in_cooldown();
}

#[tokio::test]
#[serial]
async fn test_inflight_check_joined_at_exit_with_notify_only_stays_not_in_cooldown_async()
{
    scenario_inflight_check_joined_at_exit_with_notify_only_stays_not_in_cooldown();
}

generate_isolated_process_test!(
    test_prompt_to_upgrade_in_non_tty_returns_skipped_non_interactive_sync,
    assert_non_tty_prompt_controlled_succeeded,
    run_non_tty_prompt_controlled_sync,
    Stdio::null(),
    Stdio::piped(),
    Stdio::piped()
);

generate_async_isolated_process_test!(
    test_prompt_to_upgrade_in_non_tty_returns_skipped_non_interactive_async,
    assert_non_tty_prompt_controlled_succeeded,
    run_non_tty_prompt_controlled_async,
    Stdio::null(),
    Stdio::piped(),
    Stdio::piped()
);

fn scenario_in_cooldown_skips_with_zero_http_calls() {
    // Arrange.
    PerProcessStartLatch::reset_for_testing();
    let crate_name: CrateName = "r3bl-cmdr".into();
    let temp_dir = try_create_temp_dir().unwrap();
    let res_server_spawn = manifest_server::spawn_uncalled();
    let config = UpgradeConfig::new(
        crate_name.clone(),
        CrateVersion::try_parse("0.0.25").unwrap(),
        UserFeedbackChannel::Quiet,
        UpgradePolicy::Enabled(UpgradeStrategy::Deferred(UpgradeActionOnExit::Auto)),
        res_server_spawn.endpoint_url.clone(),
        RemoteVersionCheckGate::new_temp_dir(
            TempDirChildPath::try_new(&temp_dir, "").unwrap(),
            None,
        ),
    );
    config
        .get_remote_version_check_gate()
        .try_touch_timestamp_file()
        .unwrap();
    assert_eq2!(
        config
            .get_remote_version_check_gate()
            .try_check_gate_status()
            .unwrap(),
        GateStatus::ClosedForCooldown
    );

    // Act.
    let start_outcome = UpgradeJourney::new(config.clone()).start();
    let StartOutcome::DeferredUpgrade(deferred) = start_outcome else {
        panic!("Expected StartOutcome::DeferredUpgrade, got {start_outcome:?}");
    };
    assert!(matches!(deferred, DeferredUpgradeOutcome::Skipped(_)));
    let exit_outcome = deferred.handle_upgrade_on_exit();

    // Assert.
    res_server_spawn.assert_expectations();
    match exit_outcome {
        ExitOutcome::Skipped(skipped_journey) => {
            assert_eq2!(
                skipped_journey,
                UpgradeJourney::new(config.clone()).into_skipped()
            );
        }
        other => panic!("Expected ExitOutcome::Skipped, got {other:?}"),
    }
    assert_eq2!(
        config
            .get_remote_version_check_gate()
            .try_check_gate_status()
            .unwrap(),
        GateStatus::ClosedForCooldown
    );
}

fn scenario_not_in_cooldown_spawns_check_and_reenters_cooldown_on_up_to_date() {
    // Arrange.
    PerProcessStartLatch::reset_for_testing();
    let crate_name: CrateName = "r3bl-cmdr".into();
    let temp_dir = try_create_temp_dir().unwrap();
    let remote_version_check_gate = RemoteVersionCheckGate::new_temp_dir(
        TempDirChildPath::try_new(&temp_dir, "").unwrap(),
        None,
    );
    remote_version_check_gate.backdate_timestamp_file_for_testing();
    assert_eq2!(
        remote_version_check_gate.try_check_gate_status().unwrap(),
        GateStatus::Open
    );

    let res_server_spawn = manifest_server::spawn_success(manifest_up_to_date());
    let config = UpgradeConfig::new(
        crate_name.clone(),
        CrateVersion::try_parse("0.0.25").unwrap(),
        UserFeedbackChannel::Quiet,
        UpgradePolicy::Enabled(UpgradeStrategy::Deferred(UpgradeActionOnExit::Auto)),
        res_server_spawn.endpoint_url.clone(),
        remote_version_check_gate,
    );

    // Act.
    let start_outcome = UpgradeJourney::new(config.clone()).start();
    let StartOutcome::DeferredUpgrade(deferred) = start_outcome else {
        panic!("Expected StartOutcome::DeferredUpgrade, got {start_outcome:?}");
    };
    assert!(matches!(
        deferred,
        DeferredUpgradeOutcome::DeferredCheckSpawned(_)
    ));
    let exit_outcome = deferred.handle_upgrade_on_exit();

    // Assert.
    res_server_spawn.assert_each_mock_called_once();
    assert!(matches!(exit_outcome, ExitOutcome::UpToDate(_)));
    assert_eq2!(
        config
            .get_remote_version_check_gate()
            .try_check_gate_status()
            .unwrap(),
        GateStatus::ClosedForCooldown
    );
}

fn scenario_inflight_check_joined_at_exit_with_notify_only_stays_not_in_cooldown() {
    // Arrange.
    PerProcessStartLatch::reset_for_testing();
    let temp_dir = try_create_temp_dir().unwrap();
    let res_server_spawn = manifest_server::spawn_delayed_success(
        manifest_upgrade_available_open_source(&placeholder_release_base_url()),
        Duration::from_millis(50),
    );
    let config = UpgradeConfig::new(
        "r3bl-cmdr",
        CrateVersion::try_parse("0.0.25").unwrap(),
        UserFeedbackChannel::Quiet,
        UpgradePolicy::Enabled(UpgradeStrategy::Deferred(
            UpgradeActionOnExit::NotifyOnly,
        )),
        res_server_spawn.endpoint_url.clone(),
        RemoteVersionCheckGate::new_temp_dir(
            TempDirChildPath::try_new(&temp_dir, "").unwrap(),
            None,
        ),
    );

    // Act.
    let start_outcome = UpgradeJourney::new(config.clone()).start();
    let StartOutcome::DeferredUpgrade(deferred) = start_outcome else {
        panic!("Expected StartOutcome::DeferredUpgrade, got {start_outcome:?}");
    };
    assert!(matches!(
        deferred,
        DeferredUpgradeOutcome::DeferredCheckSpawned(_)
    ));
    let exit_outcome = deferred.handle_upgrade_on_exit();

    // Assert.
    res_server_spawn.assert_each_mock_called_once();
    assert!(matches!(
        config
            .get_remote_version_check_gate()
            .try_check_gate_status(),
        Err(GateStatusError::MetadataReadFailed { src_err, .. })
            if src_err.kind() == ErrorKind::NotFound
    ));
    match exit_outcome {
        ExitOutcome::Completed(journey) => {
            assert_eq2!(
                journey.get_state().metadata.version,
                CrateVersion::try_parse("9.9.9").unwrap()
            );
            assert!(matches!(
                journey.get_state().resolution,
                UpgradeResolution::NotifiedOnly
            ));
        }
        other => panic!("Expected Completed(NotifiedOnly) after join, got {other:?}"),
    }
}

/// Controller assertion shared by the sync and async non-TTY prompt isolated tests.
///
/// Verifies that the headless controlled subprocess (spawned with [`Stdio::null`] for
/// [`stdin`] and [`Stdio::piped`] for [`stdout`]/[`stderr`]) exited cleanly and printed
/// [`NON_TTY_PROMPT_CONTROLLED_OK`].
///
/// [`stderr`]: std::io::stderr
/// [`stdin`]: std::io::stdin
/// [`stdout`]: std::io::stdout
fn assert_non_tty_prompt_controlled_succeeded(output: Output) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && stdout.contains(NON_TTY_PROMPT_CONTROLLED_OK),
        "Isolated non-TTY prompt controlled process failed ({}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        output.status,
    );
}

async fn run_non_tty_prompt_controlled_async() {
    tokio::task::yield_now().await;
    run_non_tty_prompt_controlled_sync();
}

fn run_non_tty_prompt_controlled_sync() {
    // Arrange.
    assert!(
        matches!(
            check_is_terminal_interactive(),
            TerminalInteractiveStatus::NotAvailable(_)
        ),
        "Non-TTY prompt controlled process must not run with an interactive terminal"
    );
    PerProcessStartLatch::reset_for_testing();
    let temp_dir = try_create_temp_dir().unwrap();
    let res_server_spawn = manifest_server::spawn_success(
        manifest_upgrade_available_open_source(&placeholder_release_base_url()),
    );
    let config = UpgradeConfig::new(
        "r3bl-cmdr",
        CrateVersion::try_parse("0.0.25").unwrap(),
        UserFeedbackChannel::Quiet,
        UpgradePolicy::Enabled(UpgradeStrategy::Deferred(
            UpgradeActionOnExit::PromptToUpgrade,
        )),
        res_server_spawn.endpoint_url.clone(),
        RemoteVersionCheckGate::new_temp_dir(
            TempDirChildPath::try_new(&temp_dir, "").unwrap(),
            None,
        ),
    );

    // Act.
    let start_outcome = UpgradeJourney::new(config.clone()).start();
    let StartOutcome::DeferredUpgrade(deferred) = start_outcome else {
        panic!("Expected StartOutcome::DeferredUpgrade, got {start_outcome:?}");
    };
    assert!(matches!(
        deferred,
        DeferredUpgradeOutcome::DeferredCheckSpawned(_)
    ));
    let exit_outcome = deferred.handle_upgrade_on_exit();

    // Assert.
    res_server_spawn.assert_each_mock_called_once();
    assert!(matches!(
        config
            .get_remote_version_check_gate()
            .try_check_gate_status(),
        Err(GateStatusError::MetadataReadFailed { src_err, .. })
            if src_err.kind() == ErrorKind::NotFound
    ));
    match exit_outcome {
        ExitOutcome::Completed(journey) => {
            assert_eq2!(
                journey.get_state().metadata.version,
                CrateVersion::try_parse("9.9.9").unwrap()
            );
            assert!(matches!(
                journey.get_state().resolution,
                UpgradeResolution::SkippedNonInteractive
            ));
        }
        other => panic!(
            "Expected Completed(SkippedNonInteractive) in non-TTY subprocess, got {other:?}"
        ),
    }

    println!("{NON_TTY_PROMPT_CONTROLLED_OK}");
    io::stdout().flush().ok();
}
