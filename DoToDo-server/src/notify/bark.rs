use crate::notify::{DeliveryContext, Notifier, NotifyError, SendOutcome};
use async_trait::async_trait;
use dotodo_protocol::{ChannelConfig, ChannelType, NotificationLevel};
use std::time::Duration;

pub struct BarkNotifier {
    client: reqwest::Client,
}

impl BarkNotifier {
    pub fn new(timeout_secs: u64) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("reqwest client");
        Self { client }
    }
}

fn bark_level(level: NotificationLevel) -> &'static str {
    match level {
        NotificationLevel::Passive => "passive",
        NotificationLevel::Active => "active",
        NotificationLevel::TimeSensitive => "timeSensitive",
        NotificationLevel::Critical => "critical",
    }
}

#[async_trait]
impl Notifier for BarkNotifier {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Bark
    }

    async fn send(&self, ctx: &DeliveryContext) -> Result<SendOutcome, NotifyError> {
        let ChannelConfig::Bark(cfg) = &ctx.channel.config else {
            return Err(NotifyError::Permanent("channel config is not bark".into()));
        };

        let server = cfg.server.trim_end_matches('/');
        let url = format!("{server}/push");

        let mut payload = serde_json::json!({
            "device_key": cfg.device_key,
            "title": ctx.title,
            "body": ctx.body,
            "level": bark_level(ctx.level),
            "isArchive": "1",
        });

        if let Some(group) = &cfg.group {
            payload["group"] = serde_json::json!(group);
        } else {
            payload["group"] = serde_json::json!("DoToDo");
        }
        if let Some(sound) = &cfg.sound {
            payload["sound"] = serde_json::json!(sound);
        }
        if let Some(icon) = &cfg.icon {
            payload["icon"] = serde_json::json!(icon);
        }
        if let (Some(base), Some(item_id)) = (&ctx.web_base_url, ctx.item_id) {
            let link = format!("{}/item/{}", base.trim_end_matches('/'), item_id);
            payload["url"] = serde_json::json!(link);
        }

        let resp = self
            .client
            .post(&url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| NotifyError::Transient(e.to_string()))?;

        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();

        if status.is_success() {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text)
                && let Some(code) = json.get("code").and_then(|v| v.as_i64())
                && code == 400
            {
                return Err(NotifyError::Permanent(format!("bark 400: {text}")));
            }
            return Ok(SendOutcome::Sent);
        }

        if status.as_u16() == 400 || status.as_u16() == 404 {
            Err(NotifyError::Permanent(format!("HTTP {status}: {text}")))
        } else {
            Err(NotifyError::Transient(format!("HTTP {status}: {text}")))
        }
    }
}
