// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::cross_platform_commands;
use crate::{PtyInputEvent, PtyOutputEvent};

#[test]
fn test_session_with_shell() {
    let session = cross_platform_commands::sh()
        .try_start()
        .expect("Failed to spawn session");

    // 1. Send arithmetic probe chained with `exit`. The orchestrator tears down the
    //    writer thread automatically once the shell exits.
    session
        .tx_input_event
        .try_send(PtyInputEvent::Write(
            cross_platform_commands::arithmetic_probe_and_exit_bytes(),
        ))
        .expect("Failed to send input");

    // 2. Wait for completion.
    let status = session
        .orchestrator_task_handle
        .join()
        .expect("Join error")
        .expect("Session error");
    assert!(status.success());

    // 3. Drain the channel.
    // All events are already in the channel buffer: the completion handle
    // joins the reader thread and sends Exit before returning.
    let mut captured_output = Vec::new();
    while let Ok(event) = session.rx_output_event.try_recv() {
        if let PtyOutputEvent::Output(bytes) = event {
            captured_output.extend_from_slice(&bytes);
        }
    }

    let output_str = String::from_utf8_lossy(&captured_output);
    assert!(
        output_str.contains(cross_platform_commands::ARITHMETIC_PROBE_EXPECTED),
        "Output did not contain '{}'. Actual output: {output_str}",
        cross_platform_commands::ARITHMETIC_PROBE_EXPECTED,
    );
}
