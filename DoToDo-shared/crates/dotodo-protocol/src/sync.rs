use crate::{Item, ItemId, NotificationId, NotificationLevel, SessionId, Timestamp};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SyncResponse {
    pub changes: Vec<Item>,
    pub next_rev: u64,
    pub has_more: bool,
    pub server_time: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SseTicketResponse {
    pub ticket: String,
    pub expires_in: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum SseEvent {
    Hello {
        session_id: SessionId,
        rev: u64,
        server_time: Timestamp,
    },
    Changed {
        rev: u64,
        item_ids: Vec<ItemId>,
        origin_session: Option<SessionId>,
    },
    Notification {
        id: NotificationId,
        item_id: ItemId,
        title: String,
        body: String,
        fire_at: Timestamp,
        level: NotificationLevel,
        actions: Vec<String>,
    },
    SettingsChanged {
        updated_at: Timestamp,
    },
    SessionRevoked {
        session_id: SessionId,
    },
}

impl SseEvent {
    /// Canonical SSE `event:` field name matching serde's `rename_all = "snake_case"`.
    pub fn event_name(&self) -> &'static str {
        match self {
            SseEvent::Hello { .. } => "hello",
            SseEvent::Changed { .. } => "changed",
            SseEvent::Notification { .. } => "notification",
            SseEvent::SettingsChanged { .. } => "settings_changed",
            SseEvent::SessionRevoked { .. } => "session_revoked",
        }
    }

    /// Serialize the event's `data` payload directly from serde without duplicating field mappings.
    pub fn payload_json(&self) -> Result<String, serde_json::Error> {
        let val = serde_json::to_value(self)?;
        serde_json::to_string(&val["data"])
    }

    /// Reconstruct an `SseEvent` from an SSE `event:` name and JSON `data:` payload.
    pub fn from_event_and_data(event_name: &str, data_json: &str) -> Result<Self, serde_json::Error> {
        let data: serde_json::Value = serde_json::from_str(data_json)?;
        serde_json::from_value(serde_json::json!({
            "event": event_name,
            "data": data,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_event_name_and_payload_roundtrip() {
        let sid = SessionId::new();
        let ts: Timestamp = "2026-12-12T10:00:00+08:00".parse().unwrap();
        let events = vec![
            SseEvent::Hello {
                session_id: sid,
                rev: 42,
                server_time: ts,
            },
            SseEvent::Changed {
                rev: 43,
                item_ids: vec![ItemId::new()],
                origin_session: Some(sid),
            },
            SseEvent::Notification {
                id: NotificationId::new(),
                item_id: ItemId::new(),
                title: "开会".into(),
                body: "10 分钟后开始".into(),
                fire_at: ts,
                level: NotificationLevel::TimeSensitive,
                actions: vec!["complete".into(), "snooze".into()],
            },
            SseEvent::SettingsChanged { updated_at: ts },
            SseEvent::SessionRevoked { session_id: sid },
        ];

        for ev in events {
            let payload = ev.payload_json().unwrap();
            let parsed = SseEvent::from_event_and_data(ev.event_name(), &payload).unwrap();
            assert_eq!(parsed, ev);
        }
    }
}
