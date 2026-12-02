// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Runs commands in isolated child processes with a temporary working directory and a
//! sanitized environment variable table (unless you choose otherwise):
//!
//! - [`HermeticExecContext`] works on Linux, macOS, and Windows without root privileges.
//! - It uses RAII ([`Drop`]) to delete its temporary directory automatically when it goes
//!   out of scope.
//!
//! # Why Use [`HermeticExecContext`]?
//!
//! Spawning scripts or CLI tools directly in the parent process's environment has two
//! common hazards:
//!
//! 1. Process-global `cwd` mutation:
//!     - Macros like [`try_create_temp_dir_and_cd!`] call [`std::env::set_current_dir`],
//!       which mutates the entire process and races across concurrent Tokio tasks or
//!       parallel test threads.
//! 2. Ambient environment leakage:
//!     - Child tools (`git`, `cargo`, shells) inherit host `PATH`, `HOME`, `~/.config`,
//!       and `~/.cargo/bin`, making runs non-deterministic or causing accidental host
//!       side effects.
//!
//! [`HermeticExecContext`] solves both problems without touching the parent process:
//!
//! 1. Per-command working directory:
//!     - Instead of changing the parent process's `cwd`, each command runs inside its own
//!       temporary [`HermeticExecContext::current_dir`] folder.
//! 2. Explicit environment and `PATH` policies:
//!     - [`HermeticExecContext::try_new`] requires an explicit [`EnvScope`]
//!       ([`EnvScope::Hermetic`] wipes the parent env and creates disposable `home/` and
//!       `tmp/` subfolders inside [`HermeticExecContext::temp_dir`];
//!       [`EnvScope::Inherit`] keeps the parent env) and [`PathScope`] (configuring
//!       `PATH` from [`HermeticExecContext::bin_dir`] independently of [`EnvScope`]).
//!     - For shell-script evaluation via [`try_env_source`],
//!       [`HermeticExecContext::to_base_env`] converts the context's environment into a
//!       [`BaseEnv`] without dropping any overrides.
//!
//! Note that [`HermeticExecContext`] provides **process-level environment and directory
//! hygiene**, not a kernel security jail (for full OS/kernel-namespace sandboxing on
//! Linux, use `systemd-nspawn`).
//!
//! # Example
//!
//! ```no_run
//! use r3bl_tui::{EnvScope, HermeticExecContext, PathScope, Run};
//!
//! async fn example() -> miette::Result<()> {
//!     let mut ctx = HermeticExecContext::try_new(
//!         EnvScope::Hermetic,
//!         PathScope::BinDirAndSystem,
//!     )?;
//!     ctx.set_env_var("MY_FLAG", "1");
//!
//!     // Runs in `ctx.current_dir()` with quarantined `HOME`, `TMPDIR`, and `PATH`.
//!     let stdout = ctx.tokio_command("sh").args(["-c", "pwd"]).run().await?;
//!     println!("{}", String::from_utf8_lossy(&stdout));
//!     Ok(())
//! }
//! ```
//!
//! [`BaseEnv`]: crate::BaseEnv
//! [`try_create_temp_dir_and_cd!`]: macro@crate::try_create_temp_dir_and_cd
//! [`try_env_source`]: crate::try_env_source

// Attach.
mod constants;
mod context;
mod types;

// Re-export.
pub use context::*;
pub use types::*;
