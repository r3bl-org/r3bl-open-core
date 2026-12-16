// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

// Attach. Public (Inter-crate).
pub mod report_analytics;
pub mod upgrade_check;

// Attach. Folder-local (Intra-module).
mod analytics_action;
mod analytics_cli_arg;
mod proxy_machine_id;
mod ui_str;

// Re-export.
pub use analytics_action::*;
pub use analytics_cli_arg::*;
