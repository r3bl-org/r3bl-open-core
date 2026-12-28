// Copyright (c) 2025 R3BL LLC. Licensed under Apache License, Version 2.0.

// Enforce strict error handling in production library code only. Tests and examples are
// allowed to use .unwrap() (workspace `Cargo.toml` config allows it). The cfg_attr
// ensures test code within the library can also use .unwrap() freely.
#![cfg_attr(not(test), deny(clippy::unwrap_in_result))]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

//! # Why R3BL?
//!
//! <img src="https://r3bl.com/images/logos/r3bl-tui-icon.svg" height="128px">
//!
//! <!-- R3BL TUI library & suite of apps focused on developer productivity -->
//!
//! <span style="color: #FD2F53; background: linear-gradient(90deg, #FD2F53, #285BFB);
//! -webkit-background-clip: text; background-clip: text; -webkit-text-fill-color:
//! transparent;">R3BL TUI library &amp; suite of apps focused on developer
//! productivity</span>
//!
//! Please read the main [README.md] of the `r3bl-open-core` monorepo and workspace to get
//! a better understanding of the context in which this crate is meant to exist.
//!
//! # Introduction
//!
//! This crate defines the type-safe, serializable data structures used for anonymized
//! analytics collection within the [R3BL] ecosystem. These data
//! structures are created with anonymity in mind, and purposefully avoid including any
//! personally identifiable information (PII). Instead of adding privacy after the fact,
//! these data structures don't really allow for PII to be included in the first place.
//! The intention and philosophy behind these data structures is to be privacy-first, and
//! provide a way for [R3BL] to understand which products need more care and attention
//! first, to be able to deliver the best user experience to end users. All of the
//! infrastructure supports opting out of this anonymized telemetry data collection.
//!
//! Here are some other crates for which this crate is a dependency (run `rg
//! "r3bl_analytics_schema" -g "Cargo.toml"` to get a full list):
//! 1. [`r3bl-cmdr`] crate.
//! 2. The analytics backend for [R3BL], which is closed source.
//!
//! ## Core Types
//!
//! - `ClientAnalyticsEvent`: Anonymized event payload sent from clients to the server
//! - `ServerEventMetadata`: Server-assigned UTC receipt timestamp (`DateTime<Utc>`) and
//!   time-ordered `UUIDv7` (`event_id`)
//! - `AnalyticsEvent`: Composed server-side event combining `client` and `server` fields
//!
//! ## Features
//!
//! - **Privacy-focused**: `maybe_proxy_user_id` is `None` by default (omitted from JSON)
//! - **Lightweight**: Minimal dependencies (`chrono`, `serde`, and `uuid` only)
//! - **Serializable**: All types implement Serde traits with clean nested client/server
//!   JSON
//! - **Type-safe**: Strong typing (`chrono::DateTime<Utc>` and `uuid::Uuid` v7) prevents
//!   invalid data
//!
//! ## Usage
//!
//! > ⚠️ **Nightly Rust Required**: All `r3bl-open-core` workspace crates target **Rust
//! > nightly** (configure via `rust-toolchain.toml` or `cargo +nightly`).
//!
//! ```
//! use r3bl_analytics_schema::{AnalyticsEvent, ClientAnalyticsEvent};
//!
//! // Client side: construct and serialize the payload without timestamp or event ID.
//! let client_event = ClientAnalyticsEvent::new(
//!     "rocky-kiwi-550e8400e29b41d4",
//!     "edi file save",
//!     None,
//! );
//!
//! // Server side: stamp receipt timestamp and UUIDv7 onto the incoming client event.
//! let stamped_event = AnalyticsEvent::stamp_now(client_event);
//! assert_eq!(stamped_event.server.event_id.get_version_num(), 7);
//! ```
//!
//! # Changelog
//!
//! Please check out the [changelog] to see how the library has evolved over time.
//!
//! # Learn how these crates are built, provide feedback
//!
//! To learn how we built this crate, please take a look at the following resources:
//! - If you like consuming video content, here's our [YT channel]. Please consider
//!   [subscribing].
//! - If you like consuming written content, here's our developer [site].
//! - To understand our documentation and real-code testing philosophy, read
//!   [`why-good-docs-and-tests-matter.md`].
//!
//! [`r3bl-cmdr`]: https://crates.io/crates/r3bl-cmdr
//! [`why-good-docs-and-tests-matter.md`]:
//!     https://github.com/r3bl-org/r3bl-open-core/blob/main/docs/why-good-docs-and-tests-matter.md
//! [changelog]:
//!     https://github.com/r3bl-org/r3bl-open-core/blob/main/CHANGELOG.md#r3bl_analytics_schema
//! [R3BL]: https://r3bl.com
//! [README.md]: https://github.com/r3bl-org/r3bl-open-core/blob/main/README.md
//! [site]: https://developerlife.com/
//! [subscribing]:
//!     https://www.youtube.com/channel/UCMcsxfCwzwDevc3NRqFgfEg?sub_confirmation=1
//! [YT channel]: https://www.youtube.com/@developerlifecom

// Attach.
mod client_event;
mod server_event;

// Re-export.
pub use chrono::{DateTime, Utc};
pub use client_event::*;
pub use server_event::*;
pub use uuid::Uuid;
