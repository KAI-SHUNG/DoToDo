use crate::storage::{AUTH_KEY, StorageScope, get_json, remove, set_json};
use dotodo_protocol::{SessionId, Timestamp};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredCredential {
    pub token: String,
    pub session_id: SessionId,
    pub expires_at: Option<Timestamp>,
    pub api_base: String,
    #[serde(default)]
    pub public_device: bool,
}

/// Load stored credential if present and matching `api_base`.
pub fn load_credential(api_base: &str) -> Option<StoredCredential> {
    let cred: StoredCredential = get_json(StorageScope::Session, AUTH_KEY)
        .or_else(|| get_json(StorageScope::Local, AUTH_KEY))?;
    if cred.api_base == api_base {
        Some(cred)
    } else {
        clear_credential();
        None
    }
}

pub fn save_credential(cred: &StoredCredential) {
    clear_credential();
    let scope = if cred.public_device {
        StorageScope::Session
    } else {
        StorageScope::Local
    };
    set_json(scope, AUTH_KEY, cred);
}

pub fn clear_credential() {
    remove(StorageScope::Local, AUTH_KEY);
    remove(StorageScope::Session, AUTH_KEY);
}
