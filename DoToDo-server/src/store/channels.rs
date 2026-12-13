use crate::error::AppError;
use crate::store::SqliteStore;
use crate::store::mapping::{ch_type_str, str_ch_type};
use crate::store::traits::{ChannelRepo, NewStoredChannel, StoredChannel};
use async_trait::async_trait;
use dotodo_protocol::{ChannelId, LastDelivery, SessionId, Timestamp};
use sqlx::Row;

const SELECT_CHANNEL_WITH_LAST_DELIVERY: &str = "\
SELECT c.id, c.type, c.name, c.enabled, c.config, c.session_id, c.created_at, \
       ld.state AS ld_state, ld.last_error AS ld_error, ld.updated_at AS ld_at \
FROM channels c \
LEFT JOIN ( \
    SELECT channel_id, state, last_error, updated_at, \
           ROW_NUMBER() OVER (PARTITION BY channel_id ORDER BY updated_at DESC) AS rn \
    FROM deliveries \
) ld ON ld.channel_id = c.id AND ld.rn = 1";

fn row_to_stored_channel(row: &sqlx::sqlite::SqliteRow) -> Result<StoredChannel, AppError> {
    let id_str: String = row.get("id");
    let id: ChannelId = id_str
        .parse()
        .map_err(|e| AppError::Internal(format!("invalid channel id: {e}")))?;
    let kind = str_ch_type(row.get::<String, _>("type").as_str());
    let sess_str: Option<String> = row.get("session_id");
    let session_id = sess_str
        .map(|s| s.parse::<SessionId>())
        .transpose()
        .map_err(|e| AppError::Internal(e.to_string()))?;

    let ld_state: Option<String> = row.get("ld_state");
    let ld_at: Option<i64> = row.get("ld_at");
    let last_delivery = match (ld_state, ld_at) {
        (Some(state), Some(at_ms)) => Some(LastDelivery {
            at: Timestamp::from_millisecond(at_ms)
                .map_err(|e| AppError::Internal(e.to_string()))?,
            ok: matches!(state.as_str(), "sent" | "acked"),
            error: row.get("ld_error"),
        }),
        _ => None,
    };

    Ok(StoredChannel {
        id,
        kind,
        name: row.get("name"),
        enabled: row.get::<i64, _>("enabled") != 0,
        encrypted_config_json: row.get("config"),
        session_id,
        last_delivery,
        created_at: Timestamp::from_millisecond(row.get("created_at"))
            .map_err(|e| AppError::Internal(e.to_string()))?,
    })
}

#[async_trait]
impl ChannelRepo for SqliteStore {
    async fn list_channels(&self) -> Result<Vec<StoredChannel>, AppError> {
        let sql = format!("{SELECT_CHANNEL_WITH_LAST_DELIVERY} ORDER BY c.created_at ASC");
        let rows = sqlx::query(&sql).fetch_all(&self.pool).await?;
        rows.iter().map(row_to_stored_channel).collect()
    }

    async fn get_channel(&self, id: ChannelId) -> Result<StoredChannel, AppError> {
        let sql = format!("{SELECT_CHANNEL_WITH_LAST_DELIVERY} WHERE c.id = ?");
        let row = sqlx::query(&sql)
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("通道不存在".into()))?;
        row_to_stored_channel(&row)
    }

    async fn find_desktop_channel_by_session(
        &self,
        session_id: SessionId,
    ) -> Result<Option<StoredChannel>, AppError> {
        let sql = format!(
            "{SELECT_CHANNEL_WITH_LAST_DELIVERY} WHERE c.session_id = ? AND c.type = 'desktop'"
        );
        let row = sqlx::query(&sql)
            .bind(session_id.to_string())
            .fetch_optional(&self.pool)
            .await?;
        row.as_ref().map(row_to_stored_channel).transpose()
    }

    async fn insert_channel(&self, rec: &NewStoredChannel) -> Result<StoredChannel, AppError> {
        sqlx::query(
            "INSERT INTO channels(id, type, name, enabled, config, session_id, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(rec.id.to_string())
        .bind(ch_type_str(rec.kind))
        .bind(rec.name.trim())
        .bind(if rec.enabled { 1i64 } else { 0 })
        .bind(&rec.encrypted_config_json)
        .bind(rec.session_id.map(|s| s.to_string()))
        .bind(rec.now.as_millisecond())
        .bind(rec.now.as_millisecond())
        .execute(&self.pool)
        .await?;

        self.get_channel(rec.id).await
    }

    async fn update_channel(
        &self,
        id: ChannelId,
        name: &str,
        enabled: bool,
        encrypted_config_json: &str,
        now: Timestamp,
    ) -> Result<StoredChannel, AppError> {
        let res = sqlx::query(
            "UPDATE channels SET name = ?, enabled = ?, config = ?, updated_at = ? WHERE id = ?",
        )
        .bind(name.trim())
        .bind(if enabled { 1i64 } else { 0 })
        .bind(encrypted_config_json)
        .bind(now.as_millisecond())
        .bind(id.to_string())
        .execute(&self.pool)
        .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound("通道不存在".into()));
        }
        self.get_channel(id).await
    }

    async fn delete_channel(&self, id: ChannelId) -> Result<(), AppError> {
        let res = sqlx::query("DELETE FROM channels WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound("通道不存在".into()));
        }
        Ok(())
    }

    async fn disable_desktop_channels_for_session(
        &self,
        session_id: SessionId,
        now: Timestamp,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE channels SET enabled = 0, updated_at = ? WHERE session_id = ? AND type = 'desktop'",
        )
        .bind(now.as_millisecond())
        .bind(session_id.to_string())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn list_enabled_channel_ids(&self) -> Result<Vec<ChannelId>, AppError> {
        let rows: Vec<String> =
            sqlx::query_scalar("SELECT id FROM channels WHERE enabled = 1")
                .fetch_all(&self.pool)
                .await?;
        rows.into_iter()
            .map(|s| {
                s.parse::<ChannelId>()
                    .map_err(|e| AppError::Internal(format!("invalid channel id: {e}")))
            })
            .collect()
    }
}
