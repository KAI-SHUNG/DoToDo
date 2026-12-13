use crate::error::AppError;
use crate::security::{TOKEN_PREFIX_API, TOKEN_PREFIX_SESSION, generate_token, hash_token};
use crate::store::SqliteStore;
use dotodo_protocol::{
    DeviceKind, SessionId, SessionInfo, SessionKind, Timestamp,
};
use sqlx::Row;

#[derive(Debug, Clone)]
pub struct AuthSessionRecord {
    pub id: SessionId,
    pub kind: SessionKind,
    pub name: String,
    pub created_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub expires_at: Option<Timestamp>,
    pub password_epoch: i64,
}

impl AuthSessionRecord {
    pub fn to_info(&self, current: bool) -> SessionInfo {
        SessionInfo {
            id: self.id,
            name: self.name.clone(),
            kind: self.kind,
            created_at: self.created_at,
            last_seen_at: self.last_seen_at,
            expires_at: self.expires_at,
            current,
        }
    }
}

fn kind_to_str(k: SessionKind) -> &'static str {
    match k {
        SessionKind::Web => "web",
        SessionKind::Win => "win",
        SessionKind::Cli => "cli",
        SessionKind::Api => "api",
    }
}

fn str_to_kind(s: &str) -> SessionKind {
    match s {
        "web" => SessionKind::Web,
        "win" => SessionKind::Win,
        "cli" => SessionKind::Cli,
        _ => SessionKind::Api,
    }
}

impl SqliteStore {
    pub async fn create_session(
        &self,
        device_name: &str,
        device_kind: DeviceKind,
        platform: Option<&str>,
        ip: Option<&str>,
        ttl_days: i64,
        now: Timestamp,
    ) -> Result<(String, SessionInfo), AppError> {
        let id = SessionId::new();
        let token = generate_token(TOKEN_PREFIX_SESSION, 32);
        let token_hash = hash_token(&token);
        let kind = match device_kind {
            DeviceKind::Web => SessionKind::Web,
            DeviceKind::Win => SessionKind::Win,
            DeviceKind::Cli => SessionKind::Cli,
        };
        let expires_at =
            Timestamp::from_millisecond(now.as_millisecond() + ttl_days * 86_400_000)
                .map_err(|e| AppError::Internal(e.to_string()))?;
        let epoch = self.password_epoch().await?;

        sqlx::query(
            "INSERT INTO sessions(id, token_hash, kind, name, platform, created_at, last_seen_at, last_ip, expires_at, password_epoch) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id.to_string())
        .bind(&token_hash)
        .bind(kind_to_str(kind))
        .bind(device_name)
        .bind(platform)
        .bind(now.as_millisecond())
        .bind(now.as_millisecond())
        .bind(ip)
        .bind(expires_at.as_millisecond())
        .bind(epoch)
        .execute(&self.pool)
        .await?;

        let info = SessionInfo {
            id,
            name: device_name.to_string(),
            kind,
            created_at: now,
            last_seen_at: now,
            expires_at: Some(expires_at),
            current: true,
        };
        Ok((token, info))
    }

    pub async fn create_api_token(
        &self,
        name: &str,
        expires_in_days: Option<u32>,
        now: Timestamp,
    ) -> Result<(String, SessionInfo), AppError> {
        let id = SessionId::new();
        let token = generate_token(TOKEN_PREFIX_API, 32);
        let token_hash = hash_token(&token);
        let expires_at = expires_in_days
            .map(|d| {
                Timestamp::from_millisecond(now.as_millisecond() + (d as i64) * 86_400_000)
            })
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let epoch = self.password_epoch().await?;

        sqlx::query(
            "INSERT INTO sessions(id, token_hash, kind, name, created_at, last_seen_at, expires_at, password_epoch) \
             VALUES (?, ?, 'api', ?, ?, ?, ?, ?)",
        )
        .bind(id.to_string())
        .bind(&token_hash)
        .bind(name)
        .bind(now.as_millisecond())
        .bind(now.as_millisecond())
        .bind(expires_at.map(|t| t.as_millisecond()))
        .bind(epoch)
        .execute(&self.pool)
        .await?;

        let info = SessionInfo {
            id,
            name: name.to_string(),
            kind: SessionKind::Api,
            created_at: now,
            last_seen_at: now,
            expires_at,
            current: false,
        };
        Ok((token, info))
    }

    pub async fn find_valid_session_by_token(
        &self,
        token: &str,
        now: Timestamp,
        ttl_days: i64,
    ) -> Result<Option<AuthSessionRecord>, AppError> {
        let token_hash = hash_token(token);
        let row = sqlx::query(
            "SELECT id, kind, name, created_at, last_seen_at, expires_at, revoked_at, password_epoch \
             FROM sessions WHERE token_hash = ?",
        )
        .bind(&token_hash)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };

        let revoked_at: Option<i64> = row.get("revoked_at");
        if revoked_at.is_some() {
            return Ok(None);
        }

        let expires_ms: Option<i64> = row.get("expires_at");
        if let Some(exp) = expires_ms
            && exp <= now.as_millisecond()
        {
            return Ok(None);
        }

        let kind = str_to_kind(row.get::<String, _>("kind").as_str());
        let sess_epoch: i64 = row.get("password_epoch");
        let cur_epoch = self.password_epoch().await?;
        if kind != SessionKind::Api && sess_epoch != cur_epoch {
            return Ok(None);
        }

        let id_str: String = row.get("id");
        let id: SessionId = id_str
            .parse()
            .map_err(|e| AppError::Internal(format!("invalid session id: {e}")))?;
        let last_seen_ms: i64 = row.get("last_seen_at");
        let mut expires_at = expires_ms
            .map(Timestamp::from_millisecond)
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))?;

        // Sliding renewal for non-API sessions when > 1 day since last seen
        if kind != SessionKind::Api && now.as_millisecond() - last_seen_ms > 86_400_000 {
            let new_exp =
                Timestamp::from_millisecond(now.as_millisecond() + ttl_days * 86_400_000)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            sqlx::query("UPDATE sessions SET last_seen_at = ?, expires_at = ? WHERE id = ?")
                .bind(now.as_millisecond())
                .bind(new_exp.as_millisecond())
                .bind(&id_str)
                .execute(&self.pool)
                .await?;
            expires_at = Some(new_exp);
        }

        Ok(Some(AuthSessionRecord {
            id,
            kind,
            name: row.get("name"),
            created_at: Timestamp::from_millisecond(row.get("created_at"))
                .map_err(|e| AppError::Internal(e.to_string()))?,
            last_seen_at: Timestamp::from_millisecond(last_seen_ms)
                .map_err(|e| AppError::Internal(e.to_string()))?,
            expires_at,
            password_epoch: sess_epoch,
        }))
    }

    pub async fn list_sessions(&self, current_id: SessionId) -> Result<Vec<SessionInfo>, AppError> {
        let rows = sqlx::query(
            "SELECT id, kind, name, created_at, last_seen_at, expires_at \
             FROM sessions WHERE revoked_at IS NULL ORDER BY created_at DESC",
        )
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id: SessionId = row
                .get::<String, _>("id")
                .parse()
                .map_err(|e| AppError::Internal(format!("invalid session id: {e}")))?;
            let expires_ms: Option<i64> = row.get("expires_at");
            out.push(SessionInfo {
                id,
                name: row.get("name"),
                kind: str_to_kind(row.get::<String, _>("kind").as_str()),
                created_at: Timestamp::from_millisecond(row.get("created_at"))
                    .map_err(|e| AppError::Internal(e.to_string()))?,
                last_seen_at: Timestamp::from_millisecond(row.get("last_seen_at"))
                    .map_err(|e| AppError::Internal(e.to_string()))?,
                expires_at: expires_ms
                    .map(Timestamp::from_millisecond)
                    .transpose()
                    .map_err(|e| AppError::Internal(e.to_string()))?,
                current: id == current_id,
            });
        }
        Ok(out)
    }

    pub async fn rename_session(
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
        let all = self.list_sessions(current_id).await?;
        all.into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| AppError::NotFound("会话不存在".into()))
    }

    pub async fn revoke_session(&self, id: SessionId, now: Timestamp) -> Result<(), AppError> {
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            "UPDATE sessions SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL",
        )
        .bind(now.as_millisecond())
        .bind(id.to_string())
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound("会话不存在".into()));
        }
        // Automatically disable any desktop channel bound to this session
        sqlx::query(
            "UPDATE channels SET enabled = 0, updated_at = ? WHERE session_id = ? AND type = 'desktop'",
        )
        .bind(now.as_millisecond())
        .bind(id.to_string())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
