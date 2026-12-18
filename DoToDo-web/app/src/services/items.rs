use crate::store::AppStore;
use async_trait::async_trait;
use dotodo_protocol::{Item, ItemId, NewItem, PatchItem, Timestamp};
use dotodo_ui::{Backend, UiError};
use std::sync::Arc;

#[async_trait(?Send)]
pub trait ItemBackendPort: Send + Sync {
    async fn get_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn create_item(&self, input: NewItem) -> Result<Item, UiError>;
    async fn patch_item(&self, id: ItemId, patch: PatchItem, version: u32)
        -> Result<Item, UiError>;
    async fn complete_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn reopen_item(&self, id: ItemId) -> Result<Item, UiError>;
    async fn delete_item(&self, id: ItemId) -> Result<(), UiError>;
    async fn restore_item(&self, id: ItemId) -> Result<Item, UiError>;
}

#[async_trait(?Send)]
impl<B: Backend + Send + Sync> ItemBackendPort for B {
    async fn get_item(&self, id: ItemId) -> Result<Item, UiError> {
        Backend::get_item(self, id).await
    }

    async fn create_item(&self, input: NewItem) -> Result<Item, UiError> {
        Backend::create_item(self, input).await
    }

    async fn patch_item(
        &self,
        id: ItemId,
        patch: PatchItem,
        version: u32,
    ) -> Result<Item, UiError> {
        Backend::patch_item(self, id, patch, version).await
    }

    async fn complete_item(&self, id: ItemId) -> Result<Item, UiError> {
        Backend::complete_item(self, id).await
    }

    async fn reopen_item(&self, id: ItemId) -> Result<Item, UiError> {
        Backend::reopen_item(self, id).await
    }

    async fn delete_item(&self, id: ItemId) -> Result<(), UiError> {
        Backend::delete_item(self, id).await
    }

    async fn restore_item(&self, id: ItemId) -> Result<Item, UiError> {
        Backend::restore_item(self, id).await
    }
}

/// Coordinates item mutations between `Backend` and local `AppStore` cache.
#[derive(Clone)]
pub struct ItemService {
    backend: Arc<dyn ItemBackendPort>,
    store: AppStore,
}

impl ItemService {
    pub fn new(backend: Arc<dyn ItemBackendPort>, store: AppStore) -> Self {
        Self { backend, store }
    }

    pub async fn fetch_item(&self, id: ItemId) -> Result<Item, UiError> {
        let item = self.backend.get_item(id).await?;
        self.store.upsert_item(item.clone());
        Ok(item)
    }

    pub async fn create_item(&self, input: NewItem) -> Result<Item, UiError> {
        let created = self.backend.create_item(input).await?;
        self.store.upsert_item(created.clone());
        Ok(created)
    }

    pub async fn patch_item(
        &self,
        id: ItemId,
        patch: PatchItem,
        version: u32,
    ) -> Result<Item, UiError> {
        let updated = self.backend.patch_item(id, patch, version).await?;
        self.store.upsert_item(updated.clone());
        Ok(updated)
    }

    pub async fn toggle_complete(&self, id: ItemId, done: bool) -> Result<Item, UiError> {
        let previous = self.store.set_item_status_local(id, done, Timestamp::now());
        let res = if done {
            self.backend.complete_item(id).await
        } else {
            self.backend.reopen_item(id).await
        };
        match res {
            Ok(updated) => {
                self.store.upsert_item(updated.clone());
                Ok(updated)
            }
            Err(err) => {
                if let Some(prev) = previous {
                    self.store.upsert_item(prev);
                }
                Err(err)
            }
        }
    }

    pub async fn delete_item(&self, id: ItemId) -> Result<(), UiError> {
        self.backend.delete_item(id).await?;
        self.store.mark_item_deleted(id, Timestamp::now());
        Ok(())
    }

    pub async fn restore_item(&self, id: ItemId) -> Result<Item, UiError> {
        let restored = self.backend.restore_item(id).await?;
        self.store.upsert_item(restored.clone());
        Ok(restored)
    }
}
