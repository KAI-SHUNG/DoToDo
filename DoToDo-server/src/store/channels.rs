use crate::error::AppError;
use crate::security::{SecretBox, redact_secret};
use crate::store::SqliteStore;
use dotodo_protocol::{
    Channel, ChannelConfig, ChannelId, ChannelType, LastDelivery, NewChannel, PatchChannel,
    SessionId, Timestamp, validate_channel,
};
use sqlx::Row;

fn ch_type_str(t: ChannelType) -> &'static str {
    match t {
        ChannelType::Bark => "bark",
        ChannelType::Desktop => "desktop",
        ChannelType::Webhook => "webhook",
    }
}

fn str_ch_type(s: &str) -> ChannelType {
    match s {
        "bark" => ChannelType::Bark,
        "desktop" => ChannelType::Desktop,
        _ => ChannelType::Webhook,
    }
}

fn encrypt_config(cfg: &ChannelConfig, aad: &[u8], sb: &SecretBox) -> Result<String, AppError> {
    let mut cloned = cfg.clone();
    match &mut cloned {
        ChannelConfig::Bark(b) => {
            b.device_key = sb
                .encrypt(&b.device_key, aad)
                .map_err(AppError::Internal)?;
            if let Some(enc) = &mut b.encryption {
                enc.key = sb.encrypt(&enc.key, aad).map_err(AppError::Internal)?;
            }
        }
        ChannelConfig::Webhook(w) => {
            if let Some(sec) = &mut w.secret {
                *sec = sb.encrypt(sec, aad).map_err(AppError::Internal)?;
            }
        }
        ChannelConfig::Desktop(_) => {}
    }
    serde_json::to_string(&cloned).map_err(|e| AppError::Internal(e.to_string()))
}

fn decrypt_config(
    kind: ChannelType,
    raw: &str,
    aad: &[u8],
    sb: &SecretBox,
) -> Result<ChannelConfig, AppError> {
    let mut cfg: ChannelConfig = match kind {
        ChannelType::Bark => ChannelConfig::Bark(
            serde_json::from_str(raw).map_err(|e| AppError::Internal(e.to_string()))?,
        ),
        ChannelType::Desktop => ChannelConfig::Desktop(
            serde_json::from_str(raw).unwrap_or_default(),
        ),
        ChannelType::Webhook => ChannelConfig::Webhook(
            serde_json::from_str(raw).map_err(|e| AppError::Internal(e.to_string()))?,
        ),
    };

    match &mut cfg {
        ChannelConfig::Bark(b) => {
            b.device_key = sb
                .decrypt(&b.device_key, aad)
                .map_err(AppError::Internal)?;
            if let Some(enc) = &mut b.encryption {
                enc.key = sb.decrypt(&enc.key, aad).map_err(AppError::Internal)?;
            }
        }
        ChannelConfig::Webhook(w) => {
            if let Some(sec) = &mut w.secret {
                *sec = sb.decrypt(sec, aad).map_err(AppError::Internal)?;
            }
        }
        ChannelConfig::Desktop(_) => {}
    }
    Ok(cfg)
}

pub fn redact_channel_config(cfg: &ChannelConfig) -> ChannelConfig {
    let mut cloned = cfg.clone();
    match &mut cloned {
        ChannelConfig::Bark(b) => {
            b.device_key = redact_secret(&b.device_key);
            if let Some(enc) = &mut b.encryption {
                enc.key = redact_secret(&enc.key);
            }
        }
        ChannelConfig::Webhook(w) => {
            if let Some(sec) = &mut w.secret {
                *sec = redact_secret(sec);
            }
        }
        ChannelConfig::Desktop(_) => {}
    }
    cloned
}

impl SqliteStore {
    async fn last_delivery_for_channel(
        &self,
        channel_id: &str,
    ) -> Result<Option<LastDelivery>, AppError> {
        let row = sqlx::query(
            "SELECT state, last_error, updated_at FROM deliveries \
             WHERE channel_id = ? ORDER BY updated_at DESC LIMIT 1",
        )
        .bind(channel_id)
        .fetch_optional(&self.pool)
        .await?;

        let Some(row) = row else {
            return Ok(None);
        };
        let state: String = row.get("state");
        Ok(Some(LastDelivery {
            at: Timestamp::from_millisecond(row.get("updated_at"))
                .map_err(|e| AppError::Internal(e.to_string()))?,
            ok: matches!(state.as_str(), "sent" | "acked"),
            error: row.get("last_error"),
        }))
    }

    pub async fn list_channels(
        &self,
        sb: &SecretBox,
        redact: bool,
    ) -> Result<Vec<Channel>, AppError> {
        let rows = sqlx::query("SELECT * FROM channels ORDER BY created_at ASC")
            .fetch_all(&self.pool)
            .await?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let id_str: String = row.get("id");
            let id: ChannelId = id_str
                .parse()
                .map_err(|e| AppError::Internal(format!("invalid channel id: {e}")))?;
            let kind = str_ch_type(row.get::<String, _>("type").as_str());
            let raw_cfg: String = row.get("config");
            let dec = decrypt_config(kind, &raw_cfg, id_str.as_bytes(), sb)?;
            let config = if redact {
                redact_channel_config(&dec)
            } else {
                dec
            };
            let sess_str: Option<String> = row.get("session_id");
            let session_id = sess_str
                .map(|s| s.parse::<SessionId>())
                .transpose()
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let last_delivery = self.last_delivery_for_channel(&id_str).await?;

            out.push(Channel {
                id,
                kind,
                name: row.get("name"),
                enabled: row.get::<i64, _>("enabled") != 0,
                config,
                session_id,
                last_delivery,
                created_at: Timestamp::from_millisecond(row.get("created_at"))
                    .map_err(|e| AppError::Internal(e.to_string()))?,
            });
        }
        Ok(out)
    }

    pub async fn get_channel(
        &self,
        id: ChannelId,
        sb: &SecretBox,
        redact: bool,
    ) -> Result<Channel, AppError> {
        let all = self.list_channels(sb, redact).await?;
        all.into_iter()
            .find(|c| c.id == id)
            .ok_or_else(|| AppError::NotFound("通道不存在".into()))
    }

    pub async fn create_channel(
        &self,
        input: NewChannel,
        session_id: SessionId,
        sb: &SecretBox,
        now: Timestamp,
    ) -> Result<Channel, AppError> {
        validate_channel(&input)?;

        // Desktop channels are uniquely bound to session_id (idempotent)
        let bound_session = if input.kind == ChannelType::Desktop {
            let existing_id: Option<String> = sqlx::query_scalar(
                "SELECT id FROM channels WHERE session_id = ? AND type = 'desktop'",
            )
            .bind(session_id.to_string())
            .fetch_optional(&self.pool)
            .await?;
            if let Some(eid) = existing_id {
                let cid: ChannelId = eid
                    .parse()
                    .map_err(|e| AppError::Internal(format!("invalid channel id: {e}")))?;
                return self.get_channel(cid, sb, true).await;
            }
            Some(session_id.to_string())
        } else {
            None
        };

        let id = ChannelId::new();
        let id_str = id.to_string();
        let enc_cfg = encrypt_config(&input.config, id_str.as_bytes(), sb)?;

        sqlx::query(
            "INSERT INTO channels(id, type, name, enabled, config, session_id, created_at, updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id_str)
        .bind(ch_type_str(input.kind))
        .bind(input.name.trim())
        .bind(if input.enabled { 1i64 } else { 0 })
        .bind(&enc_cfg)
        .bind(&bound_session)
        .bind(now.as_millisecond())
        .bind(now.as_millisecond())
        .execute(&self.pool)
        .await?;

        self.get_channel(id, sb, true).await
    }

    pub async fn patch_channel(
        &self,
        id: ChannelId,
        patch: PatchChannel,
        sb: &SecretBox,
        now: Timestamp,
    ) -> Result<Channel, AppError> {
        let current = self.get_channel(id, sb, false).await?;
        let new_name = patch.name.unwrap_or(current.name);
        let new_enabled = patch.enabled.unwrap_or(current.enabled);
        let new_config = patch.config.unwrap_or(current.config);

        let id_str = id.to_string();
        let enc_cfg = encrypt_config(&new_config, id_str.as_bytes(), sb)?;
        sqlx::query(
            "UPDATE channels SET name = ?, enabled = ?, config = ?, updated_at = ? WHERE id = ?",
        )
        .bind(new_name.trim())
        .bind(if new_enabled { 1i64 } else { 0 })
        .bind(&enc_cfg)
        .bind(now.as_millisecond())
        .bind(&id_str)
        .execute(&self.pool)
        .await?;

        self.get_channel(id, sb, true).await
    }

    pub async fn delete_channel(&self, id: ChannelId) -> Result<(), AppError> {
        let res = sqlx::query("DELETE FROM channels WHERE id = ?")
            .bind(id.to_string())
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound("通道不存在".into()));
        }
        Ok(())
    }
}
