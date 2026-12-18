use crate::history::HistoryStack;
use crate::storage::{SNAPSHOT_KEY, StorageScope, get_json, remove, set_json};
use dotodo_protocol::{CivilDate, Item, ItemId, ItemStatus, Settings, Timestamp, TzName, View};
use dotodo_ui::ConnState;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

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
    pub history: RwSignal<HistoryStack>,
    persist_snapshot: RwSignal<bool>,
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
            history: RwSignal::new(HistoryStack::default()),
            persist_snapshot: RwSignal::new(false),
        }
    }

    /// Control whether offline snapshots may be persisted in `localStorage`
    /// (disabled on public devices per security policy).
    pub fn set_persist_snapshot(&self, enabled: bool) {
        self.persist_snapshot.set(enabled);
        if !enabled {
            remove(StorageScope::Local, SNAPSHOT_KEY);
        }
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

    /// Optimistically update an item's completion status locally, returning the previous snapshot for rollback.
    pub fn set_item_status_local(&self, id: ItemId, done: bool, now: Timestamp) -> Option<Item> {
        let mut previous = None;
        self.items.update(|map| {
            if let Some(item) = map.get_mut(&id) {
                previous = Some(item.clone());
                item.status = if done {
                    ItemStatus::Done
                } else {
                    ItemStatus::Open
                };
                item.completed_at = if done { Some(now) } else { None };
                item.updated_at = now;
            }
        });
        if previous.is_some() {
            self.save_snapshot();
        }
        previous
    }

    /// Mirror server-side soft delete locally so Trash view remains immediately consistent.
    pub fn mark_item_deleted(&self, id: ItemId, now: Timestamp) {
        self.items.update(|map| {
            if let Some(item) = map.get_mut(&id) {
                item.deleted_at = Some(now);
                item.updated_at = now;
            }
        });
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

    pub fn apply_settings(&self, s: Settings) {
        self.tz.set(s.timezone.clone());
        self.settings.set(Some(s));
    }

    pub fn restore_snapshot(&self) {
        let Some(snap) = get_json::<SnapshotPayload>(StorageScope::Local, SNAPSHOT_KEY) else {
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
        if !self.persist_snapshot.get_untracked() {
            return;
        }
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
        set_json(StorageScope::Local, SNAPSHOT_KEY, &payload);
    }

    pub fn clear_all(&self) {
        self.items.set(HashMap::new());
        self.rev.set(0);
        self.settings.set(None);
        self.history.update(|h| h.clear());
        remove(StorageScope::Local, SNAPSHOT_KEY);
    }
}
