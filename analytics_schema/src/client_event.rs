// Copyright (c) 2025-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Client-side analytics event payload sent from R3BL tools to the analytics backend.
//! See [`ClientAnalyticsEvent`].

use serde::{Deserialize, Serialize};

/// An anonymized analytics event payload sent by a client to the analytics server.
///
/// Clients construct and serialize this struct over the wire. Server-assigned fields
/// (`timestamp` and `event_id`) are intentionally absent here so clients cannot spoof
/// timestamps or collide identifiers. The server stamps incoming client events into an
/// [`AnalyticsEvent`].
///
/// # Examples
///
/// ```
/// use r3bl_analytics_schema::ClientAnalyticsEvent;
///
/// let event = ClientAnalyticsEvent::new(
///     "rocky-kiwi-550e8400e29b41d4",
///     "edi file save",
///     None,
/// );
/// assert_eq!(event.proxy_machine_id, "rocky-kiwi-550e8400e29b41d4");
/// assert_eq!(event.action, "edi file save");
/// assert_eq!(event.maybe_proxy_user_id, None);
/// ```
///
/// [`AnalyticsEvent`]: crate::AnalyticsEvent
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ClientAnalyticsEvent {
    /// Anonymous per-installation machine identifier (e.g.,
    /// `rocky-kiwi-550e8400e29b41d4`).
    pub proxy_machine_id: String,

    /// Description of the user action (e.g., `giti branch delete` or `edi file save`).
    pub action: String,

    /// Optional opaque user or license identifier.
    ///
    /// `None` in open-source tools (omitted from serialized JSON) and reserved for
    /// future paid R3BL products.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maybe_proxy_user_id: Option<String>,
}

impl ClientAnalyticsEvent {
    /// Creates a new [`ClientAnalyticsEvent`] from the given machine ID, action, and
    /// optional proxy user ID.
    #[must_use]
    pub fn new(
        arg_proxy_machine_id: impl Into<String>,
        arg_action: impl Into<String>,
        maybe_proxy_user_id: Option<String>,
    ) -> Self {
        Self {
            proxy_machine_id: arg_proxy_machine_id.into(),
            action: arg_action.into(),
            maybe_proxy_user_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_client_event_omits_none_proxy_user_id_and_defaults_on_deserialize() {
        let event = ClientAnalyticsEvent::new(
            "rocky-kiwi-550e8400e29b41d4",
            "edi file save",
            None,
        );

        let json = serde_json::to_string(&event).expect("serialize client event");
        assert!(!json.contains("maybe_proxy_user_id"));

        let deserialized: ClientAnalyticsEvent =
            serde_json::from_str(&json).expect("deserialize client event");
        assert_eq!(deserialized, event);
    }

    #[test]
    fn test_client_event_round_trips_some_proxy_user_id() {
        let event = ClientAnalyticsEvent::new(
            "rocky-kiwi-550e8400e29b41d4",
            "giti branch delete",
            Some("license-token-123".to_string()),
        );

        let json = serde_json::to_string(&event).expect("serialize client event");
        assert!(json.contains("\"maybe_proxy_user_id\":\"license-token-123\""));

        let deserialized: ClientAnalyticsEvent =
            serde_json::from_str(&json).expect("deserialize client event");
        assert_eq!(deserialized, event);
    }
}
