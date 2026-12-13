use serde::{Serialize, de::DeserializeOwned};

pub const AUTH_KEY: &str = "dotodo.auth.v1";
pub const SNAPSHOT_KEY: &str = "dotodo.snapshot.v1";
pub const UI_KEY: &str = "dotodo.ui.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageScope {
    Local,
    Session,
}

fn storage_for(scope: StorageScope) -> Option<web_sys::Storage> {
    let win = web_sys::window()?;
    match scope {
        StorageScope::Local => win.local_storage().ok().flatten(),
        StorageScope::Session => win.session_storage().ok().flatten(),
    }
}

pub fn get_json<T: DeserializeOwned>(scope: StorageScope, key: &str) -> Option<T> {
    let raw = storage_for(scope)?.get_item(key).ok().flatten()?;
    serde_json::from_str(&raw).ok()
}

pub fn set_json<T: Serialize>(scope: StorageScope, key: &str, value: &T) {
    let Some(storage) = storage_for(scope) else {
        return;
    };
    if let Ok(json) = serde_json::to_string(value) {
        let _ = storage.set_item(key, &json);
    }
}

pub fn remove(scope: StorageScope, key: &str) {
    if let Some(storage) = storage_for(scope) {
        let _ = storage.remove_item(key);
    }
}
