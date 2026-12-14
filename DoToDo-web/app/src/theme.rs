use crate::storage::{StorageScope, UI_KEY, get_json, set_json};
use serde::{Deserialize, Serialize};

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
    get_json::<UiPrefs>(StorageScope::Local, UI_KEY)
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

    set_json(StorageScope::Local, UI_KEY, &UiPrefs { theme: pref });
}

/// Marks the document with a route-specific surface; `Some("plain")` switches the
/// page canvas to plain white (light) / black (dark) for the Done and All pages.
pub fn set_page_surface(surface: Option<&str>) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document())
        && let Some(root) = doc.document_element()
    {
        match surface {
            Some(surface) => {
                let _ = root.set_attribute("data-surface", surface);
            }
            None => {
                let _ = root.remove_attribute("data-surface");
            }
        }
    }
}
