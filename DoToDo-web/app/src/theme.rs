use serde::{Deserialize, Serialize};

const UI_KEY: &str = "dotodo.ui.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct UiPrefs {
    #[serde(default)]
    theme: ThemePreference,
}

pub fn load_theme() -> ThemePreference {
    let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
        return ThemePreference::System;
    };
    storage
        .get_item(UI_KEY)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<UiPrefs>(&raw).ok())
        .map(|p| p.theme)
        .unwrap_or_default()
}

pub fn apply_and_save_theme(pref: ThemePreference) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document())
        && let Some(root) = doc.document_element()
    {
        match pref {
            ThemePreference::System => {
                let _ = root.remove_attribute("data-theme");
            }
            ThemePreference::Light => {
                let _ = root.set_attribute("data-theme", "light");
            }
            ThemePreference::Dark => {
                let _ = root.set_attribute("data-theme", "dark");
            }
        }
    }

    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let prefs = UiPrefs { theme: pref };
        if let Ok(json) = serde_json::to_string(&prefs) {
            let _ = storage.set_item(UI_KEY, &json);
        }
    }
}
