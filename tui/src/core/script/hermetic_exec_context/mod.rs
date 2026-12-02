// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Isolated execution context for running a command in a child process without mutating
//! the parent process. See [`HermeticExecContext`] for full documentation and examples.
//!
//! - [`context`]: [`HermeticExecContext`] implementation and command builders.
//! - [`types`]: [`EnvScope`], [`PathScope`], and [`HermeticExecContextError`].
//! - [`constants`]: OS baseline environment keys and directory names.
//!
//! [`constants`]: mod@constants
//! [`context`]: mod@context
//! [`types`]: mod@types

// Attach.
mod constants;
mod context;
mod types;

// Re-export.
pub use context::*;
pub use types::*;
