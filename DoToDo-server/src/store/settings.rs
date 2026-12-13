use crate::error::AppError;
use crate::store::SqliteStore;
use crate::store::traits::SettingsRepo;
use async_trait::async_trait;
use dotodo_protocol::{DefaultReminders, QuietHours, Settings, Timestamp, TzName};

#[async_trait]
impl SettingsRepo for SqliteStore {
    async fn get_settings(&self, now: Timestamp) -> Result<Settings, AppError> {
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
        let json =
            serde_json::to_string(&default).map_err(|e| AppError::Internal(e.to_string()))?;
        sqlx::query("INSERT OR IGNORE INTO settings(id, data, updated_at) VALUES (1, ?, ?)")
            .bind(&json)
            .bind(now.as_millisecond())
            .execute(&self.pool)
            .await?;
        Ok(default)
    }

    async fn save_settings(&self, settings: &Settings) -> Result<(), AppError> {
        let json =
            serde_json::to_string(settings).map_err(|e| AppError::Internal(e.to_string()))?;
        sqlx::query(
            "INSERT INTO settings(id, data, updated_at) VALUES (1, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
        )
        .bind(&json)
        .bind(settings.updated_at.as_millisecond())
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
