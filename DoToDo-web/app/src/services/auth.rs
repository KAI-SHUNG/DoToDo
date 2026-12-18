use crate::auth::{StoredCredential, clear_credential, save_credential};
use crate::services::AuthGateway;
use dotodo_protocol::{DeviceInfo, DeviceKind, LoginRequest, SessionInfo};
use dotodo_ui::UiError;
use std::sync::Arc;

#[derive(Clone)]
pub struct AuthService {
    gateway: Arc<dyn AuthGateway>,
}

impl AuthService {
    pub fn new(gateway: Arc<dyn AuthGateway>) -> Self {
        Self { gateway }
    }

    pub async fn login(
        &self,
        api_base: &str,
        password: String,
        public_device: bool,
    ) -> Result<StoredCredential, UiError> {
        if password.is_empty() {
            return Err(UiError::Message("请输入访问密码".to_string()));
        }
        let req = LoginRequest {
            password,
            device: DeviceInfo {
                name: "DoToDo Web".to_string(),
                kind: DeviceKind::Web,
                platform: Some("Browser".to_string()),
            },
        };
        let resp = self.gateway.login(&req).await?;
        let cred = StoredCredential {
            token: resp.token,
            session_id: resp.session.id,
            expires_at: resp.session.expires_at,
            api_base: api_base.to_string(),
            public_device,
        };
        save_credential(&cred);
        Ok(cred)
    }

    pub async fn verify_session(&self) -> Result<SessionInfo, UiError> {
        self.gateway.verify_session().await
    }

    pub async fn logout(&self) {
        // Clear local credential synchronously before network I/O so an immediate reload
        // can never leave a stale token behind in browser storage.
        clear_credential();
        let _ = self.gateway.logout().await;
    }
}
