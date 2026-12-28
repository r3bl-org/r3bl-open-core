// Copyright (c) 2025-2026 R3BL LLC. Licensed under Apache License, Version 2.0.

//! Server-side analytics event metadata and composed event record. See
//! [`ServerEventMetadata`] and [`AnalyticsEvent`].

use crate::ClientAnalyticsEvent;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

/// Server-assigned metadata stamped onto an incoming [`ClientAnalyticsEvent`].
///
/// Both `timestamp` and `event_id` are derived from a single server UTC clock reading so
/// the explicit [`DateTime<Utc>`] timestamp and the [`UUIDv7`] embedded timestamp always
/// agree.
///
/// [`UUIDv7`]: https://www.rfc-editor.org/rfc/rfc9562.html#name-uuid-version-7
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct ServerEventMetadata {
    /// Server receipt UTC timestamp (serialized as RFC 3339).
    pub timestamp: DateTime<Utc>,

    /// Time-ordered [`UUIDv7`] primary identifier for this event.
    ///
    /// [`UUIDv7`]: https://www.rfc-editor.org/rfc/rfc9562.html#name-uuid-version-7
    pub event_id: Uuid,
}

impl ServerEventMetadata {
    /// Stamps the current server UTC time and generates a matching [`UUIDv7`] event ID.
    ///
    /// Derives `timestamp` and `event_id` from a single [`Utc::now()`] reading so both
    /// fields remain consistent across millisecond boundaries.
    ///
    /// [`UUIDv7`]: https://www.rfc-editor.org/rfc/rfc9562.html#name-uuid-version-7
    #[must_use]
    pub fn now() -> Self { Self::from_datetime(Utc::now()) }

    /// Builds [`ServerEventMetadata`] from an explicit UTC [`DateTime`].
    ///
    /// Derives the [`UUIDv7`] embedded timestamp directly from `timestamp`. Pre-epoch
    /// timestamps fall back to Unix epoch (`0`) inside the [`UUIDv7`] prefix while
    /// preserving the exact `timestamp` field.
    ///
    /// [`UUIDv7`]: https://www.rfc-editor.org/rfc/rfc9562.html#name-uuid-version-7
    #[must_use]
    pub fn from_datetime(timestamp: DateTime<Utc>) -> Self {
        let (secs, subsec_nanos) = match u64::try_from(timestamp.timestamp()) {
            Ok(secs) => (secs, timestamp.timestamp_subsec_nanos().min(999_999_999)),
            Err(_) => (0, 0),
        };

        let ts = Timestamp::from_unix(NoContext, secs, subsec_nanos);
        let event_id = Uuid::new_v7(ts);

        Self {
            timestamp,
            event_id,
        }
    }
}

/// A complete server-stamped analytics event composing the client payload and server
/// metadata.
///
/// Serializes as nested JSON (`{ "client": { ... }, "server": { ... } }`) so
/// client-supplied fields and server-stamped metadata stay cleanly separated on the wire
/// and in storage.
///
/// # Examples
///
/// ```
/// use r3bl_analytics_schema::{AnalyticsEvent, ClientAnalyticsEvent};
///
/// let client = ClientAnalyticsEvent::new(
///     "rocky-kiwi-550e8400e29b41d4",
///     "edi file save",
///     None,
/// );
/// let event = AnalyticsEvent::stamp_now(client);
/// assert_eq!(event.client.action, "edi file save");
/// assert_eq!(event.server.event_id.get_version_num(), 7);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AnalyticsEvent {
    /// Payload received from the client.
    pub client: ClientAnalyticsEvent,

    /// Authoritative UTC timestamp and [`UUIDv7`] stamped by the server.
    ///
    /// [`UUIDv7`]: https://www.rfc-editor.org/rfc/rfc9562.html#name-uuid-version-7
    pub server: ServerEventMetadata,
}

impl AnalyticsEvent {
    /// Creates a composed [`AnalyticsEvent`] from an existing client payload and server
    /// metadata.
    #[must_use]
    pub const fn new(client: ClientAnalyticsEvent, server: ServerEventMetadata) -> Self {
        Self { client, server }
    }

    /// Stamps an incoming [`ClientAnalyticsEvent`] with [`ServerEventMetadata::now()`].
    #[must_use]
    pub fn stamp_now(client: ClientAnalyticsEvent) -> Self {
        Self {
            client,
            server: ServerEventMetadata::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, SecondsFormat};

    #[test]
    fn test_server_metadata_syncs_timestamp_with_uuid_v7() {
        let fixed_time =
            DateTime::from_timestamp_millis(1_735_000_123_456).expect("valid timestamp");
        let meta = ServerEventMetadata::from_datetime(fixed_time);

        assert_eq!(meta.timestamp, fixed_time);
        assert_eq!(meta.event_id.get_version_num(), 7);

        let uuid_ts = meta
            .event_id
            .get_timestamp()
            .expect("UUIDv7 embeds a Unix timestamp");
        let (secs, nanos) = uuid_ts.to_unix();
        let uuid_ms = i64::try_from(secs * 1_000 + u64::from(nanos / 1_000_000))
            .expect("timestamp fits i64");
        assert_eq!(uuid_ms, fixed_time.timestamp_millis());
    }

    #[test]
    fn test_server_metadata_pre_epoch_falls_back_to_zero_in_uuid_v7() {
        let pre_epoch =
            DateTime::from_timestamp_millis(-10_000).expect("valid pre-epoch timestamp");
        let meta = ServerEventMetadata::from_datetime(pre_epoch);

        assert_eq!(meta.timestamp, pre_epoch);
        assert_eq!(meta.event_id.get_version_num(), 7);

        let uuid_ts = meta
            .event_id
            .get_timestamp()
            .expect("UUIDv7 embeds a Unix timestamp");
        assert_eq!(uuid_ts.to_unix(), (0, 0));
    }

    #[test]
    fn test_server_metadata_leap_second_clamps_subsec_nanos_in_uuid_v7() {
        let leap_second = NaiveDate::from_ymd_opt(2016, 12, 31)
            .expect("valid date")
            .and_hms_nano_opt(23, 59, 59, 1_500_000_000)
            .expect("valid leap second")
            .and_utc();
        let meta = ServerEventMetadata::from_datetime(leap_second);

        assert_eq!(meta.timestamp, leap_second);
        assert_eq!(meta.event_id.get_version_num(), 7);

        let uuid_ts = meta
            .event_id
            .get_timestamp()
            .expect("UUIDv7 embeds a Unix timestamp");
        let expected_secs =
            u64::try_from(leap_second.timestamp()).expect("post-epoch timestamp");
        assert_eq!(uuid_ts.to_unix(), (expected_secs, 999_000_000));
    }

    #[test]
    fn test_server_metadata_now_generates_unique_v7_ids() {
        let first = ServerEventMetadata::now();
        let second = ServerEventMetadata::now();

        assert!(second.timestamp >= first.timestamp);
        assert_eq!(first.event_id.get_version_num(), 7);
        assert_eq!(second.event_id.get_version_num(), 7);
        assert_ne!(first.event_id, second.event_id);
    }

    #[test]
    fn test_analytics_event_stamp_now_preserves_client_and_stamps_v7_metadata() {
        let client = ClientAnalyticsEvent::new(
            "rocky-kiwi-550e8400e29b41d4",
            "edi file save",
            None,
        );
        let event = AnalyticsEvent::stamp_now(client.clone());

        assert_eq!(event.client, client);
        assert_eq!(event.server.event_id.get_version_num(), 7);

        let uuid_ts = event
            .server
            .event_id
            .get_timestamp()
            .expect("UUIDv7 embeds a Unix timestamp");
        let (secs, nanos) = uuid_ts.to_unix();
        let uuid_ms = i64::try_from(secs * 1_000 + u64::from(nanos / 1_000_000))
            .expect("timestamp fits i64");
        assert_eq!(uuid_ms, event.server.timestamp.timestamp_millis());
    }

    #[test]
    fn test_analytics_event_nested_json_wire_shape_and_round_trip() {
        let client = ClientAnalyticsEvent::new(
            "rocky-kiwi-550e8400e29b41d4",
            "edi file save",
            None,
        );
        let fixed_time =
            DateTime::from_timestamp_millis(1_735_000_123_456).expect("valid timestamp");
        let server = ServerEventMetadata::from_datetime(fixed_time);
        let event = AnalyticsEvent::new(client, server);

        let json_val = serde_json::to_value(&event).expect("serialize analytics event");
        assert_eq!(
            json_val["client"]["proxy_machine_id"],
            "rocky-kiwi-550e8400e29b41d4"
        );
        assert_eq!(json_val["client"]["action"], "edi file save");
        assert_eq!(
            json_val["server"]["timestamp"],
            fixed_time.to_rfc3339_opts(SecondsFormat::AutoSi, true)
        );
        assert_eq!(json_val["server"]["event_id"], server.event_id.to_string());

        let deserialized: AnalyticsEvent =
            serde_json::from_value(json_val).expect("deserialize analytics event");
        assert_eq!(deserialized, event);
    }
}
