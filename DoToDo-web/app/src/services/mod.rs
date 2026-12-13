pub mod auth;
pub mod channels;
pub mod items;
pub mod settings;

use async_trait::async_trait;
use dotodo_protocol::{
    Channel, ChannelId, ChannelTestResponse, LoginRequest, LoginResponse, NewChannel,
    SessionInfo, Settings, SseTicketResponse, SyncResponse,
};
use dotodo_ui::UiError;
use std::sync::Arc;

pub use auth::AuthService;
pub use channels::ChannelService;
pub use items::ItemService;
pub use settings::SettingsService;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncError {
    ResyncRequired,
    Unauthorized,
    Other(UiError),
}

#[async_trait(?Send)]
pub trait AuthGateway: Send + Sync {
    async fn login(&self, req: &LoginRequest) -> Result<LoginResponse, UiError>;
    async fn verify_session(&self) -> Result<SessionInfo, UiError>;
    async fn logout(&self) -> Result<(), UiError>;
}

#[async_trait(?Send)]
pub trait ChannelGateway: Send + Sync {
    async fn list_channels(&self) -> Result<Vec<Channel>, UiError>;
    async fn create_channel(&self, input: &NewChannel) -> Result<Channel, UiError>;
    async fn test_channel(&self, id: ChannelId) -> Result<ChannelTestResponse, UiError>;
    async fn delete_channel(&self, id: ChannelId) -> Result<(), UiError>;
}

#[async_trait(?Send)]
pub trait SettingsGateway: Send + Sync {
    async fn get_settings(&self) -> Result<Settings, UiError>;
}

#[async_trait(?Send)]
pub trait SyncGateway: Send + Sync {
    async fn sync(&self, since: u64, limit: Option<u32>) -> Result<SyncResponse, SyncError>;
    async fn events_ticket(&self) -> Result<SseTicketResponse, UiError>;
    fn events_url(&self, ticket: &str) -> String;
}

/// Application-level service bundle injected via Leptos context.
#[derive(Clone)]
pub struct WebServices {
    pub auth: AuthService,
    pub items: ItemService,
    pub channels: ChannelService,
    pub settings: SettingsService,
    pub sync_gateway: Arc<dyn SyncGateway>,
}
