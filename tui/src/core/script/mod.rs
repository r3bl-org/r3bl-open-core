// Copyright (c) 2024-2025 R3BL LLC. Licensed under Apache License, Version 2.0.

// Attach. Upward #[macro_use] propagation (must precede modules below that invoke their
// macros).
#[macro_use]
mod command_impl;
#[macro_use]
mod directory_change;

// Attach. Crate-wide (Intra-crate).
pub(crate) mod exec_file; // Cross-folder rustdoc module links (friendly_random_id).

// Attach. Folder-local (Intra-module).
mod crates_api;
mod directory_create;
mod download;
mod env_source;
mod fs_path;
mod git;
mod github_api;
mod hermetic_exec_context;
mod http_client;
mod package_manager;
mod permissions;
mod temp_dir;

// Re-export.
pub use command_impl::*;
pub use crates_api::*;
pub use directory_change::*;
pub use directory_create::*;
pub use download::*;
pub use env_source::*;
pub use exec_file::*;
pub use fs_path::*;
pub use git::*;
pub use github_api::*;
pub use hermetic_exec_context::*;
pub use http_client::*;
pub use package_manager::*;
pub use permissions::*;
pub use temp_dir::*;
