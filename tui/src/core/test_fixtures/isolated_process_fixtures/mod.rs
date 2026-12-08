// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

// Attach. Upward #[macro_use] propagation (must precede modules below that invoke their macros).
#[macro_use]
mod generate_isolated_process_test;

// Re-export.
pub use generate_isolated_process_test::*;
