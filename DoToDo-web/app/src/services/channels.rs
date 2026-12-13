use crate::services::ChannelGateway;
use dotodo_protocol::{
    BarkConfig, Channel, ChannelConfig, ChannelId, ChannelTestResponse, ChannelType, NewChannel,
    NotificationLevel,
};
use dotodo_ui::UiError;
use std::sync::Arc;

/// If user pastes a full Bark URL like `https://api.day.app/AbCdEf123456/test`,
/// extract `(server, device_key)` automatically; otherwise keep `(default_server, trimmed_key)`.
pub fn normalize_bark_input(server: &str, raw_key: &str) -> (String, String) {
    let trimmed = raw_key.trim();
    if let Some(rest) = trimmed
        .strip_prefix("https://")
        .map(|r| ("https://", r))
        .or_else(|| trimmed.strip_prefix("http://").map(|r| ("http://", r)))
    {
        let mut parts = rest.1.split('/').filter(|s| !s.is_empty());
        if let (Some(host), Some(key)) = (parts.next(), parts.next()) {
            return (format!("{}{}", rest.0, host), key.to_string());
        }
    }
    (
        server.trim().trim_end_matches('/').to_string(),
        trimmed.trim_matches('/').to_string(),
    )
}

#[derive(Clone)]
pub struct ChannelService {
    gateway: Arc<dyn ChannelGateway>,
}

impl ChannelService {
    pub fn new(gateway: Arc<dyn ChannelGateway>) -> Self {
        Self { gateway }
    }

    pub async fn list_channels(&self) -> Result<Vec<Channel>, UiError> {
        self.gateway.list_channels().await
    }

    pub async fn create_bark_channel(
        &self,
        name: String,
        server_input: &str,
        key_input: &str,
    ) -> Result<Channel, UiError> {
        let (server, key) = normalize_bark_input(server_input, key_input);
        if key.is_empty() {
            return Err(UiError::Message("请填写 Bark Key".to_string()));
        }
        let input = NewChannel {
            kind: ChannelType::Bark,
            name,
            enabled: true,
            config: ChannelConfig::Bark(BarkConfig {
                server,
                device_key: key,
                level: NotificationLevel::TimeSensitive,
                sound: Some("minuet".to_string()),
                group: Some("DoToDo".to_string()),
                icon: None,
                encryption: None,
            }),
        };
        self.gateway.create_channel(&input).await
    }

    pub async fn test_channel(&self, id: ChannelId) -> Result<ChannelTestResponse, UiError> {
        self.gateway.test_channel(id).await
    }

    pub async fn delete_channel(&self, id: ChannelId) -> Result<(), UiError> {
        self.gateway.delete_channel(id).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_full_bark_urls_and_plain_keys() {
        assert_eq!(
            normalize_bark_input("https://api.day.app", "https://api.day.app/AbCd1234/test"),
            ("https://api.day.app".to_string(), "AbCd1234".to_string())
        );
        assert_eq!(
            normalize_bark_input("https://api.day.app/", "  /MyKey999/  "),
            ("https://api.day.app".to_string(), "MyKey999".to_string())
        );
        assert_eq!(
            normalize_bark_input("https://api.day.app", "http://bark.local:8080/KeyXYZ"),
            ("http://bark.local:8080".to_string(), "KeyXYZ".to_string())
        );
    }
}
