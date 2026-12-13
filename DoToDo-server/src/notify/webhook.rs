use crate::notify::{DeliveryContext, Notifier, NotifyError, SendOutcome};
use async_trait::async_trait;
use dotodo_protocol::{ChannelConfig, ChannelType};
use std::time::Duration;

pub struct WebhookNotifier {
    client: reqwest::Client,
}

impl WebhookNotifier {
    pub fn new(timeout_secs: u64) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("reqwest client");
        Self { client }
    }
}

#[async_trait]
impl Notifier for WebhookNotifier {
    fn channel_type(&self) -> ChannelType {
        ChannelType::Webhook
    }

    async fn send(&self, ctx: &DeliveryContext) -> Result<SendOutcome, NotifyError> {
        let ChannelConfig::Webhook(cfg) = &ctx.channel.config else {
            return Err(NotifyError::Permanent("channel config is not webhook".into()));
        };

        let payload = serde_json::json!({
            "notification_id": ctx.notification_id,
            "item_id": ctx.item_id,
            "title": ctx.title,
            "body": ctx.body,
            "level": ctx.level,
            "fire_at": ctx.fire_at,
        });

        let resp = self
            .client
            .post(&cfg.url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| NotifyError::Transient(e.to_string()))?;

        if resp.status().is_success() {
            Ok(SendOutcome::Sent)
        } else if resp.status().is_client_error() && resp.status().as_u16() != 429 {
            Err(NotifyError::Permanent(format!("HTTP {}", resp.status())))
        } else {
            Err(NotifyError::Transient(format!("HTTP {}", resp.status())))
        }
    }
}
