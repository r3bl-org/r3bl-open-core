// Copyright (c) 2026 R3BL LLC. Licensed under Apache License, Version 2.0.

use super::{StateMarker, state_machine::Witness};

/// Typestate when upgrade checks are disabled via [`UpgradePolicy::Disabled`].
///
/// [`UpgradePolicy::Disabled`]: crate::self_upgrade::UpgradePolicy::Disabled
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disabled {
    /// Zero-sized witness enforcing construction inside `typestates`.
    pub(in crate::self_upgrade::upgrade_journey::typestates) _witness: Witness,
}
impl StateMarker for Disabled {}
