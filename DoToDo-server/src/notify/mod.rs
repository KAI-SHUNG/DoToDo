pub mod bark;
pub mod desktop;
pub mod dispatcher;
pub mod webhook;

use async_trait::async_trait;
use dotodo_protocol::{Channel, ChannelType, ItemId, NotificationId, NotificationLevel, Timestamp};

#[derive(Debug, Clone)]
pub struct DeliveryContext {
    pub notification_id: NotificationId,
    pub item_id: Option<ItemId>,
    pub title: String,
    pub body: String,
    pub level: NotificationLevel,
    pub fire_at: Timestamp,
    pub channel: Channel,
    pub web_base_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendOutcome {
    Sent,
    PushedPendingAck,
    DeferredOffline,
}

#[derive(Debug, Clone)]
pub enum NotifyError {
    Transient(String),
    Permanent(String),
}

#[async_trait]
pub trait Notifier: Send + Sync {
    fn channel_type(&self) -> ChannelType;
    async fn send(&self, ctx: &DeliveryContext) -> Result<SendOutcome, NotifyError>;
}
