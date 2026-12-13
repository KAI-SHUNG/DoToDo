use async_trait::async_trait;
use dotodo_client::{ClientError, DoToDoClient, transport_wasm::WasmTransport};
use dotodo_protocol::{Item, ItemId, MoveTarget, NewItem, PatchItem};
use dotodo_ui::{Backend, UiError};

#[derive(Clone)]
pub struct HttpBackend {
    client: DoToDoClient<WasmTransport>,
}

impl HttpBackend {
    pub fn new(client_origin: impl Into<String>, token: Option<String>) -> Self {
        let mut client = DoToDoClient::new(client_origin, WasmTransport);
        client.set_token(token);
        Self { client }
    }

    pub fn client(&self) -> &DoToDoClient<WasmTransport> {
        &self.client
    }
}

fn map_err(err: ClientError) -> UiError {
    match err {
        ClientError::Unauthorized => UiError::Unauthorized,
        ClientError::VersionMismatch(item) => UiError::VersionMismatch(item),
        ClientError::RateLimited(secs) => {
            UiError::Message(format!("请求过于频繁，请 {secs} 秒后再试"))
        }
        ClientError::Api(env) => UiError::Message(env.error.message),
        ClientError::Network(msg) => UiError::Network(msg),
        ClientError::Decode(msg) => UiError::Message(format!("数据解析失败：{msg}")),
    }
}

#[async_trait(?Send)]
impl Backend for HttpBackend {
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
