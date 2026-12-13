use crate::domain::{
    build_notification_text, next_allowed_delivery_time, notification_level_for_item,
};
use crate::error::AppError;
use crate::store::SqliteStore;
use dotodo_protocol::{
    AckRequest, ChannelId, Delivery, DeliveryState, ItemId, ItemStatus, Notification,
    NotificationId, NotificationLevel, ReminderId, Settings, Timestamp, Trigger,
};
use sqlx::Row;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DueDelivery {
    pub delivery_id: String,
    pub notification_id: NotificationId,
    pub item_id: Option<ItemId>,
    pub channel_id: ChannelId,
    pub title: String,
    pub body: String,
    pub level: NotificationLevel,
    pub fire_at: Timestamp,
    pub attempts: u32,
}

fn level_str(l: NotificationLevel) -> &'static str {
    match l {
        NotificationLevel::Passive => "passive",
        NotificationLevel::Active => "active",
        NotificationLevel::TimeSensitive => "time_sensitive",
        NotificationLevel::Critical => "critical",
    }
}

fn str_level(s: &str) -> NotificationLevel {
    match s {
        "passive" => NotificationLevel::Passive,
        "active" => NotificationLevel::Active,
        "critical" => NotificationLevel::Critical,
        _ => NotificationLevel::TimeSensitive,
    }
}

fn str_deliv_state(s: &str) -> DeliveryState {
    match s {
        "sent" => DeliveryState::Sent,
        "acked" => DeliveryState::Acked,
        "failed" => DeliveryState::Failed,
        "expired" => DeliveryState::Expired,
        _ => DeliveryState::Queued,
    }
}

impl SqliteStore {
    /// Atomically claim due pending reminders, create deduplicated notifications,
    /// and fan out queued deliveries to all enabled channels.
    pub async fn claim_due_reminders(
        &self,
        now: Timestamp,
        missed_grace_minutes: i64,
        settings: &Settings,
        limit: u32,
    ) -> Result<Vec<NotificationId>, AppError> {
        let rows = sqlx::query(
            "SELECT id, item_id, trigger_type, minutes, at, fire_at, is_snooze \
             FROM reminders WHERE state = 'pending' AND fire_at <= ? ORDER BY fire_at ASC LIMIT ?",
        )
        .bind(now.as_millisecond())
        .bind(limit as i64)
        .fetch_all(&self.pool)
        .await?;

        if rows.is_empty() {
            return Ok(vec![]);
        }

        let grace_ms = missed_grace_minutes * 60_000;
        let enabled_channels: Vec<String> =
            sqlx::query_scalar("SELECT id FROM channels WHERE enabled = 1")
                .fetch_all(&self.pool)
                .await?;

        let mut created_ids = Vec::new();
        for row in rows {
            let rem_id: String = row.get("id");
            let item_id_str: String = row.get("item_id");
            let fire_ms: i64 = row.get("fire_at");
            let is_snooze = row.get::<i64, _>("is_snooze") != 0;

            let item_id: ItemId = match item_id_str.parse() {
                Ok(id) => id,
                Err(_) => continue,
            };
            let item = match self.get_item(item_id).await {
                Ok(it) => it,
                Err(_) => continue,
            };

            // If item is done or deleted, cancel reminder instead of notifying
            if item.status != ItemStatus::Open || item.deleted_at.is_some() {
                sqlx::query("UPDATE reminders SET state = 'cancelled' WHERE id = ?")
                    .bind(&rem_id)
                    .execute(&self.pool)
                    .await?;
                continue;
            }

            // If older than grace period, mark missed
            if now.as_millisecond() - fire_ms > grace_ms {
                sqlx::query("UPDATE reminders SET state = 'missed' WHERE id = ?")
                    .bind(&rem_id)
                    .execute(&self.pool)
                    .await?;
                continue;
            }

            let delayed = now.as_millisecond() - fire_ms > 120_000;
            let trigger = if row.get::<String, _>("trigger_type") == "before" {
                Trigger::Before {
                    minutes: row.get::<i64, _>("minutes") as u32,
                }
            } else {
                Trigger::At {
                    at: Timestamp::from_millisecond(row.get::<i64, _>("at"))
                        .unwrap_or(now),
                }
            };

            let level = notification_level_for_item(&item);
            let (title, body) =
                build_notification_text(&item, &trigger, is_snooze, delayed, &settings.timezone);
            let fire_at = Timestamp::from_millisecond(fire_ms).unwrap_or(now);
            let next_attempt = next_allowed_delivery_time(
                now,
                level,
                &settings.quiet_hours,
                &settings.timezone,
            );

            let mut tx = self.pool.begin().await?;
            let claimed = sqlx::query(
                "UPDATE reminders SET state = 'fired' WHERE id = ? AND state = 'pending'",
            )
            .bind(&rem_id)
            .execute(&mut *tx)
            .await?;
            if claimed.rows_affected() == 0 {
                tx.rollback().await?;
                continue;
            }

            let notif_id = NotificationId::new();
            let notif_id_str = notif_id.to_string();
            let inserted = sqlx::query(
                "INSERT OR IGNORE INTO notifications(id, item_id, reminder_id, title, body, level, fire_at, created_at) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(&notif_id_str)
            .bind(&item_id_str)
            .bind(&rem_id)
            .bind(&title)
            .bind(&body)
            .bind(level_str(level))
            .bind(fire_at.as_millisecond())
            .bind(now.as_millisecond())
            .execute(&mut *tx)
            .await?;

            if inserted.rows_affected() > 0 {
                for ch_id in &enabled_channels {
                    let deliv_id = Uuid::now_v7().to_string();
                    sqlx::query(
                        "INSERT OR IGNORE INTO deliveries(id, notification_id, channel_id, state, attempts, next_attempt_at, updated_at) \
                         VALUES (?, ?, ?, 'queued', 0, ?, ?)",
                    )
                    .bind(&deliv_id)
                    .bind(&notif_id_str)
                    .bind(ch_id)
                    .bind(next_attempt.as_millisecond())
                    .bind(now.as_millisecond())
                    .execute(&mut *tx)
                    .await?;
                }
                created_ids.push(notif_id);
            }
            tx.commit().await?;
        }

        Ok(created_ids)
    }

    pub async fn next_pending_reminder_fire_at(&self) -> Result<Option<Timestamp>, AppError> {
        let ms: Option<i64> = sqlx::query_scalar(
            "SELECT MIN(fire_at) FROM reminders WHERE state = 'pending' AND fire_at IS NOT NULL",
        )
        .fetch_one(&self.pool)
        .await?;
        ms.map(Timestamp::from_millisecond)
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))
    }

    pub async fn list_due_deliveries(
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

    pub async fn update_delivery(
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

    pub async fn list_notifications(&self, limit: u32) -> Result<Vec<Notification>, AppError> {
        let rows = sqlx::query(
            "SELECT id, item_id, title, body, level, fire_at, created_at \
             FROM notifications ORDER BY created_at DESC LIMIT ?",
        )
        .bind(limit.clamp(1, 200) as i64)
        .fetch_all(&self.pool)
        .await?;

        let deliv_rows = sqlx::query(
            "SELECT notification_id, channel_id, state, attempts, last_error, updated_at \
             FROM deliveries ORDER BY updated_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;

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
                acked_at: if state == DeliveryState::Acked { upd } else { None },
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

    pub async fn ack_notification(
        &self,
        id: NotificationId,
        req: &AckRequest,
        now: Timestamp,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE deliveries SET state = 'acked', updated_at = ? \
             WHERE notification_id = ? AND channel_id = ?",
        )
        .bind(now.as_millisecond())
        .bind(id.to_string())
        .bind(req.channel_id.to_string())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn snooze_notification(
        &self,
        id: NotificationId,
        minutes: u32,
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

        let fire_ms = now.as_millisecond() + (minutes.clamp(1, 1440) as i64) * 60_000;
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
}
