use crate::clock::Clock;
use crate::error::AppError;
use crate::notify::{NotifyError, dispatcher::Dispatcher};
use crate::security::SecretBox;
use crate::store::traits::{ChannelRepo, NewStoredChannel, StoredChannel};
use dotodo_protocol::{
    Channel, ChannelConfig, ChannelId, ChannelTestResponse, ChannelType, NewChannel, PatchChannel,
    SessionId, validate_channel,
};
use std::sync::Arc;

pub fn encrypt_channel_config(
    cfg: &ChannelConfig,
    aad: &[u8],
    sb: &SecretBox,
) -> Result<String, AppError> {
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

pub fn decrypt_stored_channel(
    stored: StoredChannel,
    sb: &SecretBox,
) -> Result<Channel, AppError> {
    let aad = stored.id.to_string();
    let mut cfg: ChannelConfig = match stored.kind {
        ChannelType::Bark => ChannelConfig::Bark(
            serde_json::from_str(&stored.encrypted_config_json)
                .map_err(|e| AppError::Internal(e.to_string()))?,
        ),
        ChannelType::Desktop => ChannelConfig::Desktop(
            serde_json::from_str(&stored.encrypted_config_json).unwrap_or_default(),
        ),
        ChannelType::Webhook => ChannelConfig::Webhook(
            serde_json::from_str(&stored.encrypted_config_json)
                .map_err(|e| AppError::Internal(e.to_string()))?,
        ),
    };

    match &mut cfg {
        ChannelConfig::Bark(b) => {
            b.device_key = sb
                .decrypt(&b.device_key, aad.as_bytes())
                .map_err(AppError::Internal)?;
            if let Some(enc) = &mut b.encryption {
                enc.key = sb
                    .decrypt(&enc.key, aad.as_bytes())
                    .map_err(AppError::Internal)?;
            }
        }
        ChannelConfig::Webhook(w) => {
            if let Some(sec) = &mut w.secret {
                *sec = sb
                    .decrypt(sec, aad.as_bytes())
                    .map_err(AppError::Internal)?;
            }
        }
        ChannelConfig::Desktop(_) => {}
    }

    Ok(Channel {
        id: stored.id,
        kind: stored.kind,
        name: stored.name,
        enabled: stored.enabled,
        config: cfg,
        session_id: stored.session_id,
        last_delivery: stored.last_delivery,
        created_at: stored.created_at,
    })
}

pub struct ChannelService {
    channels: Arc<dyn ChannelRepo>,
    clock: Arc<dyn Clock>,
    secret_box: SecretBox,
    dispatcher: Arc<Dispatcher>,
}

impl ChannelService {
    pub fn new(
        channels: Arc<dyn ChannelRepo>,
        clock: Arc<dyn Clock>,
        secret_box: SecretBox,
        dispatcher: Arc<Dispatcher>,
    ) -> Self {
        Self {
            channels,
            clock,
            secret_box,
            dispatcher,
        }
    }

    pub async fn list_channels(&self) -> Result<Vec<Channel>, AppError> {
        let rows = self.channels.list_channels().await?;
        rows.into_iter()
            .map(|r| decrypt_stored_channel(r, &self.secret_box))
            .collect()
    }

    pub async fn get_channel(&self, id: ChannelId) -> Result<Channel, AppError> {
        let row = self.channels.get_channel(id).await?;
        decrypt_stored_channel(row, &self.secret_box)
    }

    pub async fn create_channel(
        &self,
        input: NewChannel,
        session_id: SessionId,
    ) -> Result<Channel, AppError> {
        validate_channel(&input)?;

        let bound_session = if input.kind == ChannelType::Desktop {
            if let Some(existing) = self
                .channels
                .find_desktop_channel_by_session(session_id)
                .await?
            {
                return decrypt_stored_channel(existing, &self.secret_box);
            }
            Some(session_id)
        } else {
            None
        };

        let now = self.clock.now();
        let id = ChannelId::new();
        let enc_cfg = encrypt_channel_config(&input.config, id.to_string().as_bytes(), &self.secret_box)?;
        let stored = self
            .channels
            .insert_channel(&NewStoredChannel {
                id,
                kind: input.kind,
                name: input.name,
                enabled: input.enabled,
                encrypted_config_json: enc_cfg,
                session_id: bound_session,
                now,
            })
            .await?;
        decrypt_stored_channel(stored, &self.secret_box)
    }

    pub async fn patch_channel(
        &self,
        id: ChannelId,
        patch: PatchChannel,
    ) -> Result<Channel, AppError> {
        let current = self.get_channel(id).await?;
        let new_name = patch.name.unwrap_or(current.name);
        let new_enabled = patch.enabled.unwrap_or(current.enabled);
        let new_config = match patch.config {
            Some(incoming) => merge_channel_config(current.kind, current.config, incoming)?,
            None => current.config,
        };

        validate_channel(&NewChannel {
            kind: current.kind,
            name: new_name.clone(),
            enabled: new_enabled,
            config: new_config.clone(),
        })?;

        let now = self.clock.now();
        let enc_cfg =
            encrypt_channel_config(&new_config, id.to_string().as_bytes(), &self.secret_box)?;
        let stored = self
            .channels
            .update_channel(id, &new_name, new_enabled, &enc_cfg, now)
            .await?;
        decrypt_stored_channel(stored, &self.secret_box)
    }

    pub async fn delete_channel(&self, id: ChannelId) -> Result<(), AppError> {
        self.channels.delete_channel(id).await
    }

    pub async fn test_channel(&self, id: ChannelId) -> Result<ChannelTestResponse, AppError> {
        let ch = self.get_channel(id).await?;
        match self.dispatcher.send_test(ch).await {
            Ok(latency_ms) => Ok(ChannelTestResponse {
                ok: true,
                latency_ms,
            }),
            Err(NotifyError::Permanent(msg) | NotifyError::Transient(msg)) => {
                Err(AppError::UpstreamFailed(msg))
            }
        }
    }
}

fn is_redacted_or_empty(val: &str) -> bool {
    let trimmed = val.trim();
    trimmed.is_empty() || trimmed == "****" || trimmed.contains('…')
}

fn merge_channel_config(
    expected_kind: ChannelType,
    current: ChannelConfig,
    incoming: ChannelConfig,
) -> Result<ChannelConfig, AppError> {
    match (expected_kind, current, incoming) {
        (ChannelType::Bark, ChannelConfig::Bark(cur), ChannelConfig::Bark(mut inc)) => {
            if is_redacted_or_empty(&inc.device_key) {
                inc.device_key = cur.device_key;
            }
            if let Some(inc_enc) = &mut inc.encryption
                && is_redacted_or_empty(&inc_enc.key)
                && let Some(cur_enc) = &cur.encryption
            {
                inc_enc.key = cur_enc.key.clone();
            }
            Ok(ChannelConfig::Bark(inc))
        }
        (ChannelType::Webhook, ChannelConfig::Webhook(cur), ChannelConfig::Webhook(mut inc)) => {
            match &mut inc.secret {
                Some(sec) if is_redacted_or_empty(sec) => inc.secret = cur.secret,
                None => inc.secret = cur.secret,
                Some(_) => {}
            }
            Ok(ChannelConfig::Webhook(inc))
        }
        (ChannelType::Desktop, ChannelConfig::Desktop(_), ChannelConfig::Desktop(inc)) => {
            Ok(ChannelConfig::Desktop(inc))
        }
        _ => Err(AppError::BadRequest("不允许修改已有通道的类型".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotodo_protocol::{BarkConfig, NotificationLevel, WebhookConfig};

    #[test]
    fn merge_channel_config_preserves_redacted_secrets() {
        let cur = ChannelConfig::Bark(BarkConfig {
            server: "https://api.day.app".into(),
            device_key: "real-secret-device-key".into(),
            level: NotificationLevel::Active,
            sound: None,
            group: None,
            icon: None,
            encryption: None,
        });
        let inc = ChannelConfig::Bark(BarkConfig {
            server: "https://api.day.app".into(),
            device_key: "real…-key".into(),
            level: NotificationLevel::TimeSensitive,
            sound: Some("minuet".into()),
            group: Some("DoToDo".into()),
            icon: None,
            encryption: None,
        });
        let merged = merge_channel_config(ChannelType::Bark, cur, inc).unwrap();
        let ChannelConfig::Bark(b) = merged else {
            panic!("expected bark");
        };
        assert_eq!(b.device_key, "real-secret-device-key");
        assert_eq!(b.level, NotificationLevel::TimeSensitive);

        let bad = merge_channel_config(
            ChannelType::Bark,
            ChannelConfig::Bark(BarkConfig {
                server: "https://api.day.app".into(),
                device_key: "k".into(),
                level: NotificationLevel::Active,
                sound: None,
                group: None,
                icon: None,
                encryption: None,
            }),
            ChannelConfig::Webhook(WebhookConfig {
                url: "https://example.com/hook".into(),
                secret: None,
            }),
        );
        assert!(bad.is_err());
    }
}
