use crate::services::SettingsGateway;
use crate::store::AppStore;
use dotodo_protocol::Settings;
use dotodo_ui::UiError;
use std::sync::Arc;

#[derive(Clone)]
pub struct SettingsService {
    gateway: Arc<dyn SettingsGateway>,
    store: AppStore,
}

impl SettingsService {
    pub fn new(gateway: Arc<dyn SettingsGateway>, store: AppStore) -> Self {
        Self { gateway, store }
    }

    pub async fn refresh(&self) -> Result<Settings, UiError> {
        let settings = self.gateway.get_settings().await?;
        self.store.apply_settings(settings.clone());
        Ok(settings)
    }
}
