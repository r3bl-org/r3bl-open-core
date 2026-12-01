// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Env-var keys and values shared between [`MockToolchainSandbox`] (controller) and the
//! compiled mock binary (child).
//!
//! [`MockToolchainSandbox`]: super::MockToolchainSandbox

/// Env var key carrying the active [`MockToolchain`] string value to the mock binary.
///
/// [`MockToolchain`]: super::MockToolchain
pub const ENV_VAR_KEY_MOCK_BEHAVIOR: &str = "R3BL_MOCK_BEHAVIOR";

/// Env var key carrying the path to `invocations.log` where each mock invocation appends
/// its recorded command line.
pub const ENV_VAR_KEY_MOCK_LOG_PATH: &str = "R3BL_MOCK_LOG_PATH";

/// Env var value for [`MockToolchain::Happy`].
///
/// [`MockToolchain::Happy`]: super::MockToolchain::Happy
pub const ENV_VAR_VAL_HAPPY: &str = "happy";

/// Env var value for [`MockToolchain::RustupNonZeroAfterProbe`].
///
/// [`MockToolchain::RustupNonZeroAfterProbe`]: super::MockToolchain::RustupNonZeroAfterProbe
pub const ENV_VAR_VAL_RUSTUP_FAIL_AFTER_PROBE: &str = "rustup_fail_after_probe";

/// Env var value for [`MockToolchain::CargoBuildErrorOscNonZero`].
///
/// [`MockToolchain::CargoBuildErrorOscNonZero`]: super::MockToolchain::CargoBuildErrorOscNonZero
pub const ENV_VAR_VAL_CARGO_BUILD_ERROR_OSC: &str = "cargo_build_error_osc";
