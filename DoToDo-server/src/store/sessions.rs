use crate::error::AppError;
use crate::store::SqliteStore;
use crate::store::mapping::{session_kind_str, str_session_kind};
use crate::store::traits::{NewSessionRecord, SessionRepo, StoredSessionRecord};
use async_trait::async_trait;
use dotodo_protocol::{SessionId, SessionInfo, Timestamp};
use sqlx::Row;

fn row_to_session_info(
    row: &sqlx::sqlite::SqliteRow,
    current_id: SessionId,
) -> Result<SessionInfo, AppError> {
    let id: SessionId = row
        .get::<String, _>("id")
        .parse()
        .map_err(|e| AppError::Internal(format!("invalid session id: {e}")))?;
    let expires_ms: Option<i64> = row.get("expires_at");
    Ok(SessionInfo {
        id,
        name: row.get("name"),
        kind: str_session_kind(row.get::<String, _>("kind").as_str()),
        created_at: Timestamp::from_millisecond(row.get("created_at"))
            .map_err(|e| AppError::Internal(e.to_string()))?,
        last_seen_at: Timestamp::from_millisecond(row.get("last_seen_at"))
            .map_err(|e| AppError::Internal(e.to_string()))?,
        expires_at: expires_ms
            .map(Timestamp::from_millisecond)
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))?,
        current: id == current_id,
    })
}

#[async_trait]
impl SessionRepo for SqliteStore {
    async fn insert_session(&self, rec: &NewSessionRecord) -> Result<SessionInfo, AppError> {
        sqlx::query(
            "INSERT INTO sessions(id, token_hash, kind, name, platform, created_at, last_seen_at, last_ip, expires_at, password_epoch) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(rec.id.to_string())
        .bind(&rec.token_hash)
        .bind(session_kind_str(rec.kind))
        .bind(&rec.name)
        .bind(rec.platform.as_deref())
        .bind(rec.created_at.as_millisecond())
        .bind(rec.created_at.as_millisecond())
        .bind(rec.ip.as_deref())
        .bind(rec.expires_at.map(|t| t.as_millisecond()))
        .bind(rec.password_epoch)
        .execute(&self.pool)
        .await?;

        Ok(SessionInfo {
            id: rec.id,
            name: rec.name.clone(),
            kind: rec.kind,
            created_at: rec.created_at,
            last_seen_at: rec.created_at,
            expires_at: rec.expires_at,
            current: rec.current,
        })
    }

    async fn find_session_by_token_hash(
        &self,
        token_hash: &[u8],
    ) -> Result<Option<StoredSessionRecord>, AppError> {
        let row = sqlx::query(
            "SELECT id, kind, name, created_at, last_seen_at, expires_at, revoked_at, password_epoch \
             FROM sessions WHERE token_hash = ?",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let id: SessionId = row
            .get::<String, _>("id")
            .parse()
            .map_err(|e| AppError::Internal(format!("invalid session id: {e}")))?;
        let expires_ms: Option<i64> = row.get("expires_at");
        let revoked_ms: Option<i64> = row.get("revoked_at");

        Ok(Some(StoredSessionRecord {
            id,
            kind: str_session_kind(row.get::<String, _>("kind").as_str()),
            name: row.get("name"),
            created_at: Timestamp::from_millisecond(row.get("created_at"))
                .map_err(|e| AppError::Internal(e.to_string()))?,
            last_seen_at: Timestamp::from_millisecond(row.get("last_seen_at"))
                .map_err(|e| AppError::Internal(e.to_string()))?,
            expires_at: expires_ms
                .map(Timestamp::from_millisecond)
                .transpose()
                .map_err(|e| AppError::Internal(e.to_string()))?,
            revoked_at: revoked_ms
                .map(Timestamp::from_millisecond)
                .transpose()
                .map_err(|e| AppError::Internal(e.to_string()))?,
            password_epoch: row.get("password_epoch"),
        }))
    }

    async fn touch_session(
        &self,
        id: SessionId,
        last_seen_at: Timestamp,
        expires_at: Timestamp,
    ) -> Result<(), AppError> {
        sqlx::query("UPDATE sessions SET last_seen_at = ?, expires_at = ? WHERE id = ?")
            .bind(last_seen_at.as_millisecond())
            .bind(expires_at.as_millisecond())
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn list_sessions(&self, current_id: SessionId) -> Result<Vec<SessionInfo>, AppError> {
        let rows = sqlx::query(
            "SELECT id, kind, name, created_at, last_seen_at, expires_at \
             FROM sessions WHERE revoked_at IS NULL ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;

        rows.iter()
            .map(|row| row_to_session_info(row, current_id))
            .collect()
    }

    async fn rename_session(
        &self,
        id: SessionId,
        name: &str,
        current_id: SessionId,
    ) -> Result<SessionInfo, AppError> {
        let res = sqlx::query("UPDATE sessions SET name = ? WHERE id = ? AND revoked_at IS NULL")
            .bind(name)
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound("会话不存在".into()));
        }
        let row = sqlx::query(
            "SELECT id, kind, name, created_at, last_seen_at, expires_at \
             FROM sessions WHERE id = ? AND revoked_at IS NULL",
        )
        .bind(id.to_string())
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("会话不存在".into()))?;
        row_to_session_info(&row, current_id)
    }

    async fn revoke_session(&self, id: SessionId, now: Timestamp) -> Result<(), AppError> {
        let res = sqlx::query(
            "UPDATE sessions SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL",
        )
        .bind(now.as_millisecond())
        .bind(id.to_string())
        .execute(&self.pool)
        .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound("会话不存在".into()));
        }
        Ok(())
    }

    async fn password_epoch(&self) -> Result<i64, AppError> {
        self.get_kv_i64("password_epoch").await
    }

    async fn bump_password_epoch(&self) -> Result<i64, AppError> {
        SqliteStore::bump_password_epoch(self).await
    }
}
