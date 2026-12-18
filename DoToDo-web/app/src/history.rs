use dotodo_protocol::{Item, ItemId, NewReminder, PatchItem};

const MAX_HISTORY_LEN: usize = 50;

/// User-reversible item action tracked by the in-memory Undo / Redo stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryAction {
    Delete {
        id: ItemId,
    },
    ToggleComplete {
        id: ItemId,
        done: bool,
    },
    Edit {
        id: ItemId,
        before: PatchItem,
        after: PatchItem,
    },
}

/// Snapshot an item's editable fields into a `PatchItem` for undo/redo restoration.
pub fn item_to_patch(item: &Item) -> PatchItem {
    PatchItem {
        kind: Some(item.kind),
        title: Some(item.title.clone()),
        notes: Some(item.notes.clone()),
        schedule: Some(item.schedule.clone()),
        reminders: Some(
            item.reminders
                .iter()
                .map(|r| NewReminder {
                    id: Some(r.id),
                    trigger: r.trigger.clone(),
                })
                .collect(),
        ),
        priority: Some(item.priority),
        tags: Some(item.tags.clone()),
        status: None,
    }
}

/// Pure, UI-framework-independent Undo / Redo stack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryStack {
    undo: Vec<HistoryAction>,
    redo: Vec<HistoryAction>,
}

impl HistoryStack {
    pub fn push(&mut self, action: HistoryAction) {
        self.undo.push(action);
        if self.undo.len() > MAX_HISTORY_LEN {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn pop_undo(&mut self) -> Option<HistoryAction> {
        self.undo.pop()
    }

    pub fn push_undo_without_clearing_redo(&mut self, action: HistoryAction) {
        self.undo.push(action);
        if self.undo.len() > MAX_HISTORY_LEN {
            self.undo.remove(0);
        }
    }

    pub fn pop_redo(&mut self) -> Option<HistoryAction> {
        self.redo.pop()
    }

    pub fn push_redo(&mut self, action: HistoryAction) {
        self.redo.push(action);
        if self.redo.len() > MAX_HISTORY_LEN {
            self.redo.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_stack_tracks_branching_and_capacity() {
        let mut stack = HistoryStack::default();
        assert!(!stack.can_undo());
        assert!(!stack.can_redo());

        let id1 = ItemId::new();
        let id2 = ItemId::new();
        stack.push(HistoryAction::Delete { id: id1 });
        stack.push(HistoryAction::ToggleComplete {
            id: id2,
            done: true,
        });
        assert!(stack.can_undo());
        assert!(!stack.can_redo());

        let a = stack.pop_undo().unwrap();
        assert_eq!(
            a,
            HistoryAction::ToggleComplete {
                id: id2,
                done: true
            }
        );
        stack.push_redo(a);
        assert!(stack.can_redo());

        // New user action clears redo branch
        stack.push(HistoryAction::Delete { id: id2 });
        assert!(!stack.can_redo());

        // Capacity cap
        for _ in 0..80 {
            stack.push(HistoryAction::Delete { id: ItemId::new() });
        }
        assert_eq!(stack.undo.len(), MAX_HISTORY_LEN);
    }
}
