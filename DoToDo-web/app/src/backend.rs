use crate::services::{
    AuthGateway, AuthService, ChannelGateway, ChannelService, ItemService, SettingsGateway,
    SettingsService, SyncError, SyncGateway, WebServices,
};
use crate::store::AppStore;
use async_trait::async_trait;
use dotodo_client::{ClientError, DoToDoClient, transport_wasm::WasmTransport};
use dotodo_protocol::{
    Channel, ChannelId, ChannelTestResponse, ErrorCode, Item, ItemId, LoginRequest, LoginResponse,
    MoveTarget, NewChannel, NewItem, PatchItem, SessionInfo, Settings, SseTicketResponse,
    SyncResponse,
};
use dotodo_ui::{Backend, UiError};
use std::sync::Arc;

#[derive(Clone)]
pub struct HttpBackend {
    client: DoToDoClient<WasmTransport>,
}

impl HttpBackend {
    pub fn new(api_base: impl Into<String>, token: Option<String>) -> Self {
        let mut client = DoToDoClient::new(api_base, WasmTransport);
        client.set_token(token);
        Self { client }
    }

    pub fn into_services(self, store: AppStore) -> WebServices {
        let shared = Arc::new(self);
        WebServices {
            auth: AuthService::new(shared.clone()),
            items: ItemService::new(shared.clone(), store),
            channels: ChannelService::new(shared.clone()),
            settings: SettingsService::new(shared.clone(), store),
            sync_gateway: shared,
        }
    }
}

fn map_err(err: ClientError) -> UiError {
    match err {
        ClientError::Unauthorized => UiError::Unauthorized,
        ClientError::VersionMismatch(item) => UiError::VersionMismatch(item),
        ClientError::RateLimited(secs) => {
            UiError::Message(format!("请求过于频繁，请 {secs} 秒后再试"))
        }
        ClientError::Api(env) if env.error.code == ErrorCode::NotFound => UiError::NotFound,
        ClientError::Api(env) => UiError::Message(env.error.message),
        ClientError::Network(msg) => UiError::Network(msg),
        ClientError::Decode(msg) => UiError::Message(format!("数据解析失败：{msg}")),
    }
}

#[async_trait(?Send)]
impl Backend for HttpBackend {
    async fn get_item(&self, id: ItemId) -> Result<Item, UiError> {
        self.client.get_item(id).await.map_err(map_err)
    }

    async fn create_item(&self, input: NewItem) -> Result<Item, UiError> {
        self.client
            .create_item(&input, None)
            .await
            .map_err(map_err)
    }

    async fn quick_create(&self, text: String) -> Result<Item, UiError> {
        self.client
            .quick_create(text, false)
            .await
            .map(|r| r.item)
            .map_err(map_err)
    }

    async fn patch_item(
        &self,
        id: ItemId,
        patch: PatchItem,
        version: u32,
    ) -> Result<Item, UiError> {
        self.client
            .patch_item(id, &patch, Some(version))
            .await
            .map_err(map_err)
    }

    async fn complete_item(&self, id: ItemId) -> Result<Item, UiError> {
        self.client.complete_item(id).await.map_err(map_err)
    }

    async fn reopen_item(&self, id: ItemId) -> Result<Item, UiError> {
        self.client.reopen_item(id).await.map_err(map_err)
    }

    async fn delete_item(&self, id: ItemId) -> Result<(), UiError> {
        self.client.delete_item(id, None).await.map_err(map_err)
    }

    async fn restore_item(&self, id: ItemId) -> Result<Item, UiError> {
        self.client.restore_item(id).await.map_err(map_err)
    }

    async fn move_item(&self, id: ItemId, target: MoveTarget) -> Result<Item, UiError> {
        self.client.move_item(id, &target).await.map_err(map_err)
    }
}

#[async_trait(?Send)]
impl AuthGateway for HttpBackend {
    async fn login(&self, req: &LoginRequest) -> Result<LoginResponse, UiError> {
        self.client.login(req).await.map_err(|e| match e {
            ClientError::Unauthorized => UiError::Message("密码错误，请重试".to_string()),
            other => map_err(other),
        })
    }

    async fn verify_session(&self) -> Result<SessionInfo, UiError> {
        self.client.session().await.map_err(map_err)
    }

    async fn logout(&self) -> Result<(), UiError> {
        self.client.logout().await.map_err(map_err)
    }
}

#[async_trait(?Send)]
impl ChannelGateway for HttpBackend {
    async fn list_channels(&self) -> Result<Vec<Channel>, UiError> {
        self.client.list_channels().await.map_err(map_err)
    }

    async fn create_channel(&self, input: &NewChannel) -> Result<Channel, UiError> {
        self.client.create_channel(input).await.map_err(map_err)
    }

    async fn test_channel(&self, id: ChannelId) -> Result<ChannelTestResponse, UiError> {
        self.client.test_channel(id).await.map_err(map_err)
    }

    async fn delete_channel(&self, id: ChannelId) -> Result<(), UiError> {
        self.client.delete_channel(id).await.map_err(map_err)
    }
}

#[async_trait(?Send)]
impl SettingsGateway for HttpBackend {
    async fn get_settings(&self) -> Result<Settings, UiError> {
        self.client.get_settings().await.map_err(map_err)
    }
}

#[async_trait(?Send)]
impl SyncGateway for HttpBackend {
    async fn sync(&self, since: u64, limit: Option<u32>) -> Result<SyncResponse, SyncError> {
        self.client.sync(since, limit).await.map_err(|e| match e {
            ClientError::Api(env) if env.error.code == ErrorCode::ResyncRequired => {
                SyncError::ResyncRequired
            }
            ClientError::Unauthorized => SyncError::Unauthorized,
            other => SyncError::Other(map_err(other)),
        })
    }

    async fn events_ticket(&self) -> Result<SseTicketResponse, UiError> {
        self.client.events_ticket().await.map_err(map_err)
    }

    fn events_url(&self, ticket: &str) -> String {
        self.client.events_url(ticket)
    }
}
