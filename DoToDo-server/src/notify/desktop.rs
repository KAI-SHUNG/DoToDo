use crate::events::EventHub;
use crate::notify::{DeliveryContext, Notifier, NotifyError, SendOutcome};
use async_trait::async_trait;
use dotodo_protocol::{ChannelType, ItemId, SseEvent};
use std::sync::Arc;

pub struct DesktopNotifier {
    hub: Arc<EventHub>,
}

impl DesktopNotifier {
    pub fn new(hub: Arc<EventHub>) -> Self {
        Self { hub }
    }
}

#[async_trait]
impl Notifier for DesktopNotifier {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Desktop
    }

    async fn send(&self, ctx: &DeliveryContext) -> Result<SendOutcome, NotifyError> {
        let Some(session_id) = ctx.channel.session_id else {
            return Err(NotifyError::Permanent("desktop channel has no bound session".into()));
        };

        if !self.hub.is_session_online(session_id) {
            return Ok(SendOutcome::DeferredOffline);
        }

        self.hub.publish_to(
            session_id,
            SseEvent::Notification {
                id: ctx.notification_id,
                item_id: ctx.item_id.unwrap_or_else(ItemId::new),
                title: ctx.title.clone(),
                body: ctx.body.clone(),
                fire_at: ctx.fire_at,
                level: ctx.level,
                actions: vec!["complete".into(), "snooze".into()],
            },
        );

        Ok(SendOutcome::PushedPendingAck)
    }
}
