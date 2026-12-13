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
