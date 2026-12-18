use crate::clock::Clock;
use crate::domain::{
    build_notification_text, next_allowed_delivery_time, notification_level_for_item,
};
use crate::error::AppError;
use crate::store::traits::{
    ChannelRepo, ClaimedNotification, ItemRepo, NotificationRepo, SettingsRepo,
};
use dotodo_protocol::{
    AckRequest, ItemKind, ItemStatus, Notification, NotificationId, ReminderState, SessionId,
    Timestamp,
};
use std::sync::Arc;
use tokio::sync::Notify;

pub struct ReminderService {
    notifications: Arc<dyn NotificationRepo>,
    items: Arc<dyn ItemRepo>,
    channels: Arc<dyn ChannelRepo>,
    settings: Arc<dyn SettingsRepo>,
    clock: Arc<dyn Clock>,
    scheduler_wake: Arc<Notify>,
}

impl ReminderService {
    pub fn new(
        notifications: Arc<dyn NotificationRepo>,
        items: Arc<dyn ItemRepo>,
        channels: Arc<dyn ChannelRepo>,
        settings: Arc<dyn SettingsRepo>,
        clock: Arc<dyn Clock>,
        scheduler_wake: Arc<Notify>,
    ) -> Self {
        Self {
            notifications,
            items,
            channels,
            settings,
            clock,
            scheduler_wake,
        }
    }

    /// Evaluate due pending reminders against domain rules (cancelled/missed/delayed/quiet hours)
    /// and atomically enqueue deliveries via repository primitives.
    pub async fn claim_due_reminders(
        &self,
        missed_grace_minutes: i64,
        limit: u32,
    ) -> Result<Vec<NotificationId>, AppError> {
        let now = self.clock.now();
        let due = self.notifications.list_due_pending_reminders(now, limit).await?;
        if due.is_empty() {
            return Ok(vec![]);
        }

        let settings = self.settings.get_settings(now).await?;
        let enabled_channels = self.channels.list_enabled_channel_ids().await?;
        let grace_ms = missed_grace_minutes * 60_000;

        let mut created_ids = Vec::new();
        for rem in due {
            let item = match self.items.get_item(rem.item_id).await {
                Ok(it) => it,
                Err(_) => continue,
            };

            if item.status != ItemStatus::Open || item.deleted_at.is_some() {
                self.notifications
                    .set_reminder_state(rem.id, ReminderState::Cancelled)
                    .await?;
                continue;
            }

            if now.as_millisecond() - rem.fire_at.as_millisecond() > grace_ms {
                self.notifications
                    .set_reminder_state(rem.id, ReminderState::Missed)
                    .await?;
                continue;
            }

            let delayed = now.as_millisecond() - rem.fire_at.as_millisecond() > 120_000;
            let level = notification_level_for_item(&item);
            let (title, body) = build_notification_text(
                &item,
                &rem.trigger,
                rem.is_snooze,
                delayed,
                &settings.timezone,
            );
            let next_attempt_at =
                next_allowed_delivery_time(now, level, &settings.quiet_hours, &settings.timezone);

            let notification_id = NotificationId::new();
            let claim = ClaimedNotification {
                notification_id,
                item_id: rem.item_id,
                reminder_id: rem.id,
                title,
                body,
                level,
                fire_at: rem.fire_at,
                next_attempt_at,
            };

            if self
                .notifications
                .claim_reminder_and_enqueue(&claim, &enabled_channels, now)
                .await?
            {
                created_ids.push(notification_id);
                // Unfinished todos automatically re-remind every 1 hour until completed or deleted.
                if item.kind == ItemKind::Todo
                    && let Ok(next_fire) =
                        Timestamp::from_millisecond(now.as_millisecond() + 3_600_000)
                {
                    let _ = self
                        .notifications
                        .schedule_followup_reminder(rem.item_id, next_fire, now)
                        .await;
                }
            }
        }

        Ok(created_ids)
    }

    pub async fn next_pending_reminder_fire_at(&self) -> Result<Option<Timestamp>, AppError> {
        self.notifications.next_pending_reminder_fire_at().await
    }

    pub async fn next_due_delivery_at(&self) -> Result<Option<Timestamp>, AppError> {
        self.notifications.next_due_delivery_at().await
    }

    /// Wake queued offline deliveries bound to a desktop session when its SSE stream reconnects.
    pub async fn on_session_connected(&self, session_id: SessionId) {
        let channel = match self
            .channels
            .find_desktop_channel_by_session(session_id)
            .await
        {
            Ok(Some(ch)) if ch.enabled => ch,
            _ => return,
        };
        let now = self.clock.now();
        if let Ok(woken) = self
            .notifications
            .wake_queued_deliveries_for_channel(channel.id, now)
            .await
            && woken > 0
        {
            self.scheduler_wake.notify_one();
        }
    }

    pub async fn list_notifications(&self, limit: u32) -> Result<Vec<Notification>, AppError> {
        self.notifications.list_notifications(limit).await
    }

    pub async fn ack_notification(
        &self,
        id: NotificationId,
        req: &AckRequest,
    ) -> Result<(), AppError> {
        let now = self.clock.now();
        self.notifications.ack_notification(id, req, now).await
    }

    pub async fn snooze_notification(
        &self,
        id: NotificationId,
        minutes: u32,
    ) -> Result<(), AppError> {
        let now = self.clock.now();
        let fire_ms = now.as_millisecond() + (minutes.clamp(1, 1440) as i64) * 60_000;
        let fire_at = Timestamp::from_millisecond(fire_ms)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        self.notifications.snooze_notification(id, fire_at, now).await?;
        self.scheduler_wake.notify_one();
        Ok(())
    }
}
