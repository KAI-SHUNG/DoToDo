use crate::error::AppError;
use crate::store::SqliteStore;
use crate::store::mapping::{level_str, rem_state_str, str_deliv_state, str_level};
use crate::store::traits::{
    ClaimedNotification, DueDelivery, NotificationRepo, PendingReminderRow,
};
use async_trait::async_trait;
use dotodo_protocol::{
    AckRequest, ChannelId, Delivery, DeliveryState, ItemId, Notification, NotificationId,
    ReminderId, ReminderState, Timestamp, Trigger,
};
use sqlx::Row;
use std::collections::HashMap;
use uuid::Uuid;

#[async_trait]
impl NotificationRepo for SqliteStore {
    async fn list_due_pending_reminders(
        &self,
        now: Timestamp,
        limit: u32,
    ) -> Result<Vec<PendingReminderRow>, AppError> {
        let rows = sqlx::query(
            "SELECT id, item_id, trigger_type, minutes, at, fire_at, is_snooze \
             FROM reminders WHERE state = 'pending' AND fire_at <= ? ORDER BY fire_at ASC LIMIT ?",
        )
        .bind(now.as_millisecond())
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id: ReminderId = row
                .get::<String, _>("id")
                .parse()
                .map_err(|e| AppError::Internal(format!("invalid reminder id: {e}")))?;
            let item_id: ItemId = row
                .get::<String, _>("item_id")
                .parse()
                .map_err(|e| AppError::Internal(format!("invalid item id: {e}")))?;
            let trigger = if row.get::<String, _>("trigger_type") == "before" {
                Trigger::Before {
                    minutes: row.get::<i64, _>("minutes") as u32,
                }
            } else {
                Trigger::At {
                    at: Timestamp::from_millisecond(row.get::<i64, _>("at")).unwrap_or(now),
                }
            };
            let fire_at = Timestamp::from_millisecond(row.get::<i64, _>("fire_at")).unwrap_or(now);
            out.push(PendingReminderRow {
                id,
                item_id,
                trigger,
                fire_at,
                is_snooze: row.get::<i64, _>("is_snooze") != 0,
            });
        }
        Ok(out)
    }

    async fn set_reminder_state(
        &self,
        reminder_id: ReminderId,
        state: ReminderState,
    ) -> Result<(), AppError> {
        sqlx::query("UPDATE reminders SET state = ? WHERE id = ?")
            .bind(rem_state_str(state))
            .bind(reminder_id.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn claim_reminder_and_enqueue(
        &self,
        claim: &ClaimedNotification,
        channel_ids: &[ChannelId],
        now: Timestamp,
    ) -> Result<bool, AppError> {
        let mut tx = self.pool.begin().await?;
        let claimed = sqlx::query(
            "UPDATE reminders SET state = 'fired' WHERE id = ? AND state = 'pending'",
        )
        .bind(claim.reminder_id.to_string())
        .execute(&mut *tx)
        .await?;
        if claimed.rows_affected() == 0 {
            tx.rollback().await?;
            return Ok(false);
        }

        let notif_id_str = claim.notification_id.to_string();
        let inserted = sqlx::query(
            "INSERT OR IGNORE INTO notifications(id, item_id, reminder_id, title, body, level, fire_at, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&notif_id_str)
        .bind(claim.item_id.to_string())
        .bind(claim.reminder_id.to_string())
        .bind(&claim.title)
        .bind(&claim.body)
        .bind(level_str(claim.level))
        .bind(claim.fire_at.as_millisecond())
        .bind(now.as_millisecond())
        .execute(&mut *tx)
        .await?;

        let created = inserted.rows_affected() > 0;
        if created {
            for ch_id in channel_ids {
                let deliv_id = Uuid::now_v7().to_string();
                sqlx::query(
                    "INSERT OR IGNORE INTO deliveries(id, notification_id, channel_id, state, attempts, next_attempt_at, updated_at) \
                     VALUES (?, ?, ?, 'queued', 0, ?, ?)",
                )
                .bind(&deliv_id)
                .bind(&notif_id_str)
                .bind(ch_id.to_string())
                .bind(claim.next_attempt_at.as_millisecond())
                .bind(now.as_millisecond())
                .execute(&mut *tx)
                .await?;
            }
        }
        tx.commit().await?;
        Ok(created)
    }

    async fn next_pending_reminder_fire_at(&self) -> Result<Option<Timestamp>, AppError> {
        let ms: Option<i64> = sqlx::query_scalar(
            "SELECT MIN(fire_at) FROM reminders WHERE state = 'pending' AND fire_at IS NOT NULL",
        )
        .fetch_one(&self.pool)
        .await?;
        ms.map(Timestamp::from_millisecond)
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))
    }

    async fn next_due_delivery_at(&self) -> Result<Option<Timestamp>, AppError> {
        let ms: Option<i64> = sqlx::query_scalar(
            "SELECT MIN(next_attempt_at) FROM deliveries WHERE state = 'queued' AND next_attempt_at IS NOT NULL",
        )
        .fetch_one(&self.pool)
        .await?;
        ms.map(Timestamp::from_millisecond)
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))
    }

    async fn wake_queued_deliveries_for_channel(
        &self,
        channel_id: ChannelId,
        now: Timestamp,
    ) -> Result<u64, AppError> {
        let res = sqlx::query(
            "UPDATE deliveries SET next_attempt_at = ?, updated_at = ? \
             WHERE channel_id = ? AND state = 'queued' AND (next_attempt_at IS NULL OR next_attempt_at > ?)",
        )
        .bind(now.as_millisecond())
        .bind(now.as_millisecond())
        .bind(channel_id.to_string())
        .bind(now.as_millisecond())
        .execute(&self.pool)
        .await?;
        Ok(res.rows_affected())
    }

    async fn list_due_deliveries(
        &self,
        now: Timestamp,
        limit: u32,
    ) -> Result<Vec<DueDelivery>, AppError> {
        let rows = sqlx::query(
            "SELECT d.id AS deliv_id, d.notification_id, d.channel_id, d.attempts, \
                    n.item_id, n.title, n.body, n.level, n.fire_at \
             FROM deliveries d \
             JOIN notifications n ON n.id = d.notification_id \
             WHERE d.state = 'queued' AND (d.next_attempt_at IS NULL OR d.next_attempt_at <= ?) \
             ORDER BY d.next_attempt_at ASC LIMIT ?",
        )
        .bind(now.as_millisecond())
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let item_str: Option<String> = r.get("item_id");
            out.push(DueDelivery {
                delivery_id: r.get("deliv_id"),
                notification_id: r
                    .get::<String, _>("notification_id")
                    .parse()
                    .map_err(|e| AppError::Internal(format!("{e}")))?,
                item_id: item_str.and_then(|s| s.parse().ok()),
                channel_id: r
                    .get::<String, _>("channel_id")
                    .parse()
                    .map_err(|e| AppError::Internal(format!("{e}")))?,
                title: r.get("title"),
                body: r.get("body"),
                level: str_level(r.get::<String, _>("level").as_str()),
                fire_at: Timestamp::from_millisecond(r.get("fire_at")).unwrap_or(now),
                attempts: r.get::<i64, _>("attempts") as u32,
            });
        }
        Ok(out)
    }

    async fn update_delivery(
        &self,
        delivery_id: &str,
        state: &str,
        attempts: u32,
        next_attempt_at: Option<Timestamp>,
        last_error: Option<&str>,
        now: Timestamp,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE deliveries SET state = ?, attempts = ?, next_attempt_at = ?, last_error = ?, updated_at = ? \
             WHERE id = ?",
        )
        .bind(state)
        .bind(attempts as i64)
        .bind(next_attempt_at.map(|t| t.as_millisecond()))
        .bind(last_error)
        .bind(now.as_millisecond())
        .bind(delivery_id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list_notifications(&self, limit: u32) -> Result<Vec<Notification>, AppError> {
        let rows = sqlx::query(
            "SELECT id, item_id, title, body, level, fire_at, created_at \
             FROM notifications ORDER BY created_at DESC LIMIT ?",
        )
        .bind(limit.clamp(1, 200) as i64)
        .fetch_all(&self.pool)
        .await?;

        if rows.is_empty() {
            return Ok(Vec::new());
        }

        let notif_ids: Vec<String> = rows.iter().map(|r| r.get::<String, _>("id")).collect();
        let placeholders = vec!["?"; notif_ids.len()].join(", ");
        let deliv_sql = format!(
            "SELECT notification_id, channel_id, state, attempts, last_error, updated_at \
             FROM deliveries WHERE notification_id IN ({placeholders}) ORDER BY updated_at DESC"
        );
        let mut deliv_q = sqlx::query(&deliv_sql);
        for nid in &notif_ids {
            deliv_q = deliv_q.bind(nid);
        }
        let deliv_rows = deliv_q.fetch_all(&self.pool).await?;

        let mut dmap: HashMap<String, Vec<Delivery>> = HashMap::new();
        for r in deliv_rows {
            let nid: String = r.get("notification_id");
            let cid: ChannelId = r
                .get::<String, _>("channel_id")
                .parse()
                .map_err(|e| AppError::Internal(format!("{e}")))?;
            let state = str_deliv_state(r.get::<String, _>("state").as_str());
            let upd = Timestamp::from_millisecond(r.get("updated_at")).ok();
            dmap.entry(nid).or_default().push(Delivery {
                channel_id: cid,
                state,
                attempts: r.get::<i64, _>("attempts") as u32,
                last_error: r.get("last_error"),
                sent_at: if matches!(state, DeliveryState::Sent | DeliveryState::Acked) {
                    upd
                } else {
                    None
                },
                acked_at: if state == DeliveryState::Acked {
                    upd
                } else {
                    None
                },
            });
        }

        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let id_str: String = r.get("id");
            let id: NotificationId = id_str
                .parse()
                .map_err(|e| AppError::Internal(format!("{e}")))?;
            let item_str: Option<String> = r.get("item_id");
            let item_id = item_str
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(ItemId::new);
            out.push(Notification {
                id,
                item_id,
                title: r.get("title"),
                body: r.get("body"),
                level: str_level(r.get::<String, _>("level").as_str()),
                fire_at: Timestamp::from_millisecond(r.get("fire_at"))
                    .map_err(|e| AppError::Internal(e.to_string()))?,
                created_at: Timestamp::from_millisecond(r.get("created_at"))
                    .map_err(|e| AppError::Internal(e.to_string()))?,
                deliveries: dmap.remove(&id_str).unwrap_or_default(),
            });
        }
        Ok(out)
    }

    async fn ack_notification(
        &self,
        id: NotificationId,
        req: &AckRequest,
        now: Timestamp,
    ) -> Result<(), AppError> {
        let res = sqlx::query(
            "UPDATE deliveries SET state = 'acked', next_attempt_at = NULL, updated_at = ? \
             WHERE notification_id = ? AND channel_id = ?",
        )
        .bind(now.as_millisecond())
        .bind(id.to_string())
        .bind(req.channel_id.to_string())
        .execute(&self.pool)
        .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound("通知投递记录不存在".into()));
        }
        Ok(())
    }

    async fn snooze_notification(
        &self,
        id: NotificationId,
        fire_at: Timestamp,
        now: Timestamp,
    ) -> Result<(), AppError> {
        let item_id_str: Option<String> =
            sqlx::query_scalar("SELECT item_id FROM notifications WHERE id = ?")
                .bind(id.to_string())
                .fetch_optional(&self.pool)
                .await?
                .flatten();
        let Some(item_id_str) = item_id_str else {
            return Err(AppError::NotFound("通知或其关联条目不存在".into()));
        };

        let fire_ms = fire_at.as_millisecond();
        let rid = ReminderId::new();
        sqlx::query(
            "INSERT INTO reminders(id, item_id, trigger_type, at, fire_at, state, is_snooze, created_at) \
             VALUES (?, ?, 'at', ?, ?, 'pending', 1, ?)",
        )
        .bind(rid.to_string())
        .bind(&item_id_str)
        .bind(fire_ms)
        .bind(fire_ms)
        .bind(now.as_millisecond())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn schedule_followup_reminder(
        &self,
        item_id: ItemId,
        fire_at: Timestamp,
        now: Timestamp,
    ) -> Result<(), AppError> {
        let fire_ms = fire_at.as_millisecond();
        let rid = ReminderId::new();
        sqlx::query(
            "INSERT INTO reminders(id, item_id, trigger_type, at, fire_at, state, is_snooze, created_at) \
             VALUES (?, ?, 'at', ?, ?, 'pending', 1, ?)",
        )
        .bind(rid.to_string())
        .bind(item_id.to_string())
        .bind(fire_ms)
        .bind(fire_ms)
        .bind(now.as_millisecond())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
