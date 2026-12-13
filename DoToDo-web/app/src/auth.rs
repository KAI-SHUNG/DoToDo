use dotodo_protocol::{SessionId, Timestamp};
use serde::{Deserialize, Serialize};

const AUTH_KEY: &str = "dotodo.auth.v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredCredential {
    pub token: String,
    pub session_id: SessionId,
    pub expires_at: Option<Timestamp>,
    pub api_base: String,
    #[serde(default)]
    pub public_device: bool,
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn session_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok().flatten()
}

/// Load stored credential if present and matching `api_base`.
pub fn load_credential(api_base: &str) -> Option<StoredCredential> {
    let raw = session_storage()
        .and_then(|s| s.get_item(AUTH_KEY).ok().flatten())
        .or_else(|| local_storage().and_then(|s| s.get_item(AUTH_KEY).ok().flatten()))?;
    let cred: StoredCredential = serde_json::from_str(&raw).ok()?;
    if cred.api_base == api_base {
        Some(cred)
    } else {
        clear_credential();
        None
    }
}

pub fn save_credential(cred: &StoredCredential) {
    clear_credential();
    let Ok(json) = serde_json::to_string(cred) else {
        return;
    };
    let target = if cred.public_device {
        session_storage()
    } else {
        local_storage()
    };
    if let Some(storage) = target {
        let _ = storage.set_item(AUTH_KEY, &json);
    }
}

pub fn clear_credential() {
    if let Some(s) = local_storage() {
        let _ = s.remove_item(AUTH_KEY);
    }
    if let Some(s) = session_storage() {
        let _ = s.remove_item(AUTH_KEY);
    }
}
