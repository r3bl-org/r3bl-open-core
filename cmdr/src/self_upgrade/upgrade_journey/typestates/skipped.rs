// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{StateMarker, state_machine::Witness};

/// Typestate when an [`UpgradeStrategy::Deferred`] check is bypassed because the
/// `1h` [`mtime`] cooldown timestamp file is still active.
///
/// [`mtime`]: https://en.wikipedia.org/wiki/MAC_times
/// [`UpgradeStrategy::Deferred`]: crate::self_upgrade::UpgradeStrategy::Deferred
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skipped {
    /// Zero-sized witness enforcing construction inside `typestates`.
    pub(in crate::self_upgrade::upgrade_journey::typestates) _witness: Witness,
}
impl StateMarker for Skipped {}
