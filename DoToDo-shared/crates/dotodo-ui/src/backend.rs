use async_trait::async_trait;
use dotodo_protocol::{Item, ItemId, MoveTarget, NewItem, PatchItem};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum UiError {
    #[error("{0}")]
    Message(String),

    #[error("会话已过期，请重新登录")]
    Unauthorized,

    #[error("事项不存在或已删除")]
    NotFound,

    #[error("内容已在其他设备修改，请刷新后重试")]
    VersionMismatch(Box<Item>),

    #[error("网络连接失败：{0}")]
    Network(String),
}

/// Narrow boundary decoupling shared UI components from HTTP (Web) or Tauri IPC (Win).
#[async_trait(?Send)]
pub trait Backend: Clone + 'static {
    async fn get_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn create_item(&self, input: NewItem) -> Result<Item, UiError>;
    async fn quick_create(&self, text: String) -> Result<Item, UiError>;
    async fn patch_item(&self, id: ItemId, patch: PatchItem, version: u32)
        -> Result<Item, UiError>;
    async fn complete_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn reopen_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn delete_item(&self, id: ItemId) -> Result<(), UiError>;
    async fn restore_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn move_item(&self, id: ItemId, target: MoveTarget) -> Result<Item, UiError>;
}
