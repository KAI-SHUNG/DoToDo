use crate::domain::compute_fire_at;
use crate::error::AppError;
use crate::store::SqliteStore;
use dotodo_protocol::{
    DefaultReminders, PatchSettings, QuietHours, Settings, Timestamp, TzName,
};

impl SqliteStore {
    pub async fn get_settings(&self, now: Timestamp) -> Result<Settings, AppError> {
        let row: Option<(String, i64)> =
            sqlx::query_as("SELECT data, updated_at FROM settings WHERE id = 1")
                .fetch_optional(&self.pool)
                .await?;

        if let Some((data, updated_at)) = row {
            let mut s: Settings = serde_json::from_str(&data)
                .map_err(|e| AppError::Internal(format!("corrupt settings json: {e}")))?;
            if let Ok(ts) = Timestamp::from_millisecond(updated_at) {
                s.updated_at = ts;
            }
            return Ok(s);
        }

        let default = Settings {
            timezone: TzName::default(),
            week_start: 1,
            all_day_reminder_time: "09:00".to_string(),
            default_reminders: DefaultReminders::default(),
            quiet_hours: QuietHours::default(),
            web_base_url: None,
            updated_at: now,
        };
        let json = serde_json::to_string(&default)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        sqlx::query("INSERT OR IGNORE INTO settings(id, data, updated_at) VALUES (1, ?, ?)")
            .bind(&json)
            .bind(now.as_millisecond())
            .execute(&self.pool)
            .await?;
        Ok(default)
    }

    pub async fn patch_settings(
        &self,
        patch: PatchSettings,
        now: Timestamp,
    ) -> Result<Settings, AppError> {
        let mut current = self.get_settings(now).await?;
        let mut recalc_reminders = false;

        if let Some(tz) = patch.timezone {
            if !tz.is_valid() {
                return Err(AppError::BadRequest("无效的时区名称".into()));
            }
            if tz != current.timezone {
                recalc_reminders = true;
                current.timezone = tz;
            }
        }
        if let Some(ws) = patch.week_start {
            if !(1..=7).contains(&ws) {
                return Err(AppError::BadRequest("week_start 必须在 1 到 7 之间".into()));
            }
            current.week_start = ws;
        }
        if let Some(t) = patch.all_day_reminder_time {
            if t != current.all_day_reminder_time {
                recalc_reminders = true;
                current.all_day_reminder_time = t;
            }
        }
        if let Some(dr) = patch.default_reminders {
            current.default_reminders = dr;
        }
        if let Some(qh) = patch.quiet_hours {
            current.quiet_hours = qh;
        }
        if let Some(url) = patch.web_base_url {
            current.web_base_url = url;
        }
        current.updated_at = now;

        let json = serde_json::to_string(&current)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        sqlx::query(
            "INSERT INTO settings(id, data, updated_at) VALUES (1, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
        )
        .bind(&json)
        .bind(now.as_millisecond())
        .execute(&self.pool)
        .await?;

        if recalc_reminders {
            self.recalculate_all_day_reminders(&current, now).await?;
        }

        Ok(current)
    }

    async fn recalculate_all_day_reminders(
        &self,
        settings: &Settings,
        now: Timestamp,
    ) -> Result<(), AppError> {
        let items = self.list_all_items().await?;
        for item in items {
            if item.deleted_at.is_some() {
                continue;
            }
            for rem in &item.reminders {
                if rem.state != dotodo_protocol::ReminderState::Pending {
                    continue;
                }
                if let Some(fire_at) = compute_fire_at(item.schedule.as_ref(), &rem.trigger, settings) {
                    let state = if fire_at <= now { "missed" } else { "pending" };
                    sqlx::query("UPDATE reminders SET fire_at = ?, state = ? WHERE id = ?")
                        .bind(fire_at.as_millisecond())
                        .bind(state)
                        .bind(rem.id.to_string())
                        .execute(&self.pool)
                        .await?;
                }
            }
        }
        Ok(())
    }
}
