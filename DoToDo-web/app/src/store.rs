use dotodo_protocol::{CivilDate, Item, ItemId, Settings, Timestamp, TzName, View};
use dotodo_ui::ConnState;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

const SNAPSHOT_KEY: &str = "dotodo.snapshot.v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoAction {
    Reopen(ItemId),
    Restore(ItemId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastState {
    pub id: u64,
    pub message: String,
    pub undo: Option<UndoAction>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotPayload {
    rev: u64,
    today: CivilDate,
    items: Vec<Item>,
}

#[derive(Clone, Copy)]
pub struct AppStore {
    pub items: RwSignal<HashMap<ItemId, Item>>,
    pub rev: RwSignal<u64>,
    pub today: RwSignal<CivilDate>,
    pub tz: RwSignal<TzName>,
    pub settings: RwSignal<Option<Settings>>,
    pub conn: RwSignal<ConnState>,
    pub active_view: RwSignal<View>,
    pub toast: RwSignal<Option<ToastState>>,
    toast_seq: RwSignal<u64>,
}

impl AppStore {
    pub fn new() -> Self {
        let default_today = Timestamp::now().to_civil_date(&TzName::default());
        Self {
            items: RwSignal::new(HashMap::new()),
            rev: RwSignal::new(0),
            today: RwSignal::new(default_today),
            tz: RwSignal::new(TzName::default()),
            settings: RwSignal::new(None),
            conn: RwSignal::new(ConnState::Syncing),
            active_view: RwSignal::new(View::Today),
            toast: RwSignal::new(None),
            toast_seq: RwSignal::new(0),
        }
    }

    pub fn show_toast(&self, message: impl Into<String>, undo: Option<UndoAction>) {
        let next_id = self.toast_seq.get_untracked().wrapping_add(1);
        self.toast_seq.set(next_id);
        let duration_ms = if undo.is_some() { 4000 } else { 3000 };
        self.toast.set(Some(ToastState {
            id: next_id,
            message: message.into(),
            undo,
        }));
        let toast_sig = self.toast;
        set_timeout(
            move || {
                if toast_sig.get_untracked().is_some_and(|t| t.id == next_id) {
                    toast_sig.set(None);
                }
            },
            Duration::from_millis(duration_ms),
        );
    }

    pub fn dismiss_toast(&self) {
        self.toast.set(None);
    }

    pub fn upsert_item(&self, item: Item) {
        let r = item.rev;
        self.items.update(|map| {
            map.insert(item.id, item);
        });
        if r > self.rev.get_untracked() {
            self.rev.set(r);
        }
        self.save_snapshot();
    }

    pub fn apply_changes(&self, changes: Vec<Item>, next_rev: u64) {
        self.items.update(|map| {
            for item in changes {
                map.insert(item.id, item);
            }
        });
        self.rev.set(next_rev);
        self.save_snapshot();
    }

    pub fn restore_snapshot(&self) {
        let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
            return;
        };
        let Ok(Some(raw)) = storage.get_item(SNAPSHOT_KEY) else {
            return;
        };
        let Ok(snap) = serde_json::from_str::<SnapshotPayload>(&raw) else {
            return;
        };
        let mut map = HashMap::with_capacity(snap.items.len());
        for item in snap.items {
            map.insert(item.id, item);
        }
        self.items.set(map);
        self.rev.set(snap.rev);
        self.today.set(snap.today);
    }

    pub fn save_snapshot(&self) {
        let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
            return;
        };
        let items: Vec<Item> = self
            .items
            .get_untracked()
            .into_values()
            .take(500)
            .collect();
        let payload = SnapshotPayload {
            rev: self.rev.get_untracked(),
            today: self.today.get_untracked(),
            items,
        };
        if let Ok(json) = serde_json::to_string(&payload) {
            let _ = storage.set_item(SNAPSHOT_KEY, &json);
        }
    }

    pub fn clear_all(&self) {
        self.items.set(HashMap::new());
        self.rev.set(0);
        self.toast.set(None);
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.remove_item(SNAPSHOT_KEY);
        }
    }
}
