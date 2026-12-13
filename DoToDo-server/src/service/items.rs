use crate::clock::Clock;
use crate::domain::{compute_fire_at, default_triggers_for_item};
use crate::error::AppError;
use crate::events::EventHub;
use crate::store::idempotency::{IdempotencyHit, hash_request_body};
use crate::store::traits::{
    IdempotencyRepo, ItemQueryFilter, ItemRepo, NewItemRecord, PreparedBatchOp, PreparedReminder,
    ReminderMutation, SettingsRepo, UpdateItemRecord,
};
use dotodo_protocol::{
    BatchOp, BatchRequest, BatchResponse, CivilDate, Item, ItemId, ItemKind, ItemStatus,
    ListItemsResponse, MoveTarget, NewItem, NewReminder, PatchItem, QuickCreateResponse,
    QuickParsedSummary, ReminderId, ReminderState, Schedule, SessionId, Settings, SortKey,
    SseEvent, SyncResponse, Timestamp, View, filter_view, sort_items, validate_new_item,
    validate_patch_item,
};
use std::sync::Arc;
use tokio::sync::Notify;

#[derive(Debug, Clone, Default)]
pub struct ItemListQuery {
    pub view: Option<View>,
    pub kind: Option<ItemKind>,
    pub from: Option<CivilDate>,
    pub to: Option<CivilDate>,
    pub days: Option<u32>,
    pub q: Option<String>,
    pub tag: Option<String>,
    pub limit: Option<u32>,
}

pub enum CreateItemOutcome {
    Created(Item),
    Replayed { status: u16, body: String },
}

pub enum QuickCreateOutcome {
    DryRun(QuickCreateResponse),
    Created(QuickCreateResponse),
}

pub struct ItemService {
    items: Arc<dyn ItemRepo>,
    settings: Arc<dyn SettingsRepo>,
    idempotency: Arc<dyn IdempotencyRepo>,
    clock: Arc<dyn Clock>,
    hub: Arc<EventHub>,
    scheduler_wake: Arc<Notify>,
}

impl ItemService {
    pub fn new(
        items: Arc<dyn ItemRepo>,
        settings: Arc<dyn SettingsRepo>,
        idempotency: Arc<dyn IdempotencyRepo>,
        clock: Arc<dyn Clock>,
        hub: Arc<EventHub>,
        scheduler_wake: Arc<Notify>,
    ) -> Self {
        Self {
            items,
            settings,
            idempotency,
            clock,
            hub,
            scheduler_wake,
        }
    }

    pub async fn ping(&self) -> Result<(), AppError> {
        self.items.ping().await
    }

    pub async fn current_rev(&self) -> Result<u64, AppError> {
        self.items.current_rev().await
    }

    pub async fn get_item(&self, id: ItemId) -> Result<Item, AppError> {
        self.items.get_item(id).await
    }

    pub async fn list_items(&self, params: ItemListQuery) -> Result<ListItemsResponse, AppError> {
        let now = self.clock.now();
        let settings = self.settings.get_settings(now).await?;
        let today = now.to_civil_date(&settings.timezone);
        let view = params.view.unwrap_or(View::Today);

        let filter = ItemQueryFilter {
            deleted_only: params.from.is_none() && view == View::Trash,
            kind: params.kind,
            tag: params.tag,
            search_q: params.q,
            date_from: params.from,
            date_to: params.to,
        };
        let candidates = self.items.query_items(&filter).await?;

        let mut items: Vec<Item> = if params.from.is_some() && params.to.is_some() {
            candidates
        } else {
            filter_view(
                &candidates,
                view,
                today,
                &settings.timezone,
                params.days.unwrap_or(7),
            )
            .into_iter()
            .cloned()
            .collect()
        };

        sort_items(&mut items, view, today, now, &settings.timezone);

        let limit = params.limit.unwrap_or(50).clamp(1, 200) as usize;
        items.truncate(limit);

        let rev = self.items.current_rev().await?;
        Ok(ListItemsResponse {
            items,
            next_cursor: None,
            rev,
            today,
        })
    }

    pub async fn create_item(
        &self,
        session_id: SessionId,
        input: NewItem,
        idempotency_key: Option<&str>,
    ) -> Result<CreateItemOutcome, AppError> {
        let now = self.clock.now();
        let req_bytes = serde_json::to_vec(&input).unwrap_or_default();
        let req_hash = hash_request_body(&req_bytes);

        if let Some(key) = idempotency_key {
            match self
                .idempotency
                .check_idempotency(session_id, key, &req_hash, now)
                .await?
            {
                IdempotencyHit::Replay { status, body } => {
                    return Ok(CreateItemOutcome::Replayed { status, body });
                }
                IdempotencyHit::Conflict => return Err(AppError::IdempotencyConflict),
                IdempotencyHit::Miss => {}
            }
        }

        validate_new_item(&input)?;
        let settings = self.settings.get_settings(now).await?;
        let record = build_new_item_record(input, &settings, now);
        let item = self.items.insert_item(&record).await?;

        self.publish_change(item.rev, vec![item.id], Some(session_id), true);

        if let Some(key) = idempotency_key
            && let Ok(body_str) = serde_json::to_string(&item)
        {
            let _ = self
                .idempotency
                .save_idempotency(session_id, key, &req_hash, 201, &body_str, now)
                .await;
        }

        Ok(CreateItemOutcome::Created(item))
    }

    pub async fn quick_create(
        &self,
        session_id: SessionId,
        text: &str,
        dry_run: bool,
    ) -> Result<QuickCreateOutcome, AppError> {
        let now = self.clock.now();
        let settings = self.settings.get_settings(now).await?;
        let today = now.to_civil_date(&settings.timezone);
        let parsed = dotodo_quickadd::parse(text, today, &settings.timezone);
        let summary = QuickParsedSummary {
            title: parsed.title.clone(),
            matched: parsed.spans.iter().map(|s| s.text.clone()).collect(),
        };

        let new_item = parsed.into_new_item();
        validate_new_item(&new_item)?;

        if dry_run {
            let preview_item = Item {
                id: ItemId::new(),
                kind: new_item.kind,
                title: new_item.title,
                notes: new_item.notes,
                status: ItemStatus::Open,
                schedule: new_item.schedule,
                reminders: vec![],
                priority: new_item.priority,
                tags: new_item.tags,
                sort_key: SortKey::default(),
                completed_at: None,
                deleted_at: None,
                created_at: now,
                updated_at: now,
                version: 0,
                rev: 0,
            };
            return Ok(QuickCreateOutcome::DryRun(QuickCreateResponse {
                item: preview_item,
                parsed: summary,
            }));
        }

        let record = build_new_item_record(new_item, &settings, now);
        let item = self.items.insert_item(&record).await?;
        self.publish_change(item.rev, vec![item.id], Some(session_id), true);

        Ok(QuickCreateOutcome::Created(QuickCreateResponse {
            item,
            parsed: summary,
        }))
    }

    pub async fn patch_item(
        &self,
        session_id: SessionId,
        id: ItemId,
        patch: PatchItem,
        if_match: Option<u32>,
    ) -> Result<Item, AppError> {
        let now = self.clock.now();
        let current = self.items.get_item(id).await?;
        if let Some(expected) = if_match
            && current.version != expected
        {
            return Err(AppError::VersionMismatch(Box::new(current)));
        }

        let settings = self.settings.get_settings(now).await?;
        let update = prepare_update_record(&current, patch, &settings, now)?;
        let item = self.items.update_item(id, &update, if_match).await?;
        self.publish_change(item.rev, vec![item.id], Some(session_id), true);
        Ok(item)
    }

    pub async fn delete_item(
        &self,
        session_id: SessionId,
        id: ItemId,
        if_match: Option<u32>,
    ) -> Result<(), AppError> {
        let now = self.clock.now();
        let rev = self.items.soft_delete_item(id, if_match, now).await?;
        self.publish_change(rev, vec![id], Some(session_id), false);
        Ok(())
    }

    pub async fn complete_item(
        &self,
        session_id: SessionId,
        id: ItemId,
    ) -> Result<Item, AppError> {
        let now = self.clock.now();
        let item = self.items.complete_item(id, now).await?;
        self.publish_change(item.rev, vec![item.id], Some(session_id), false);
        Ok(item)
    }

    pub async fn reopen_item(
        &self,
        session_id: SessionId,
        id: ItemId,
    ) -> Result<Item, AppError> {
        let now = self.clock.now();
        let item = self.items.reopen_item(id, now).await?;
        self.publish_change(item.rev, vec![item.id], Some(session_id), true);
        Ok(item)
    }

    pub async fn restore_item(
        &self,
        session_id: SessionId,
        id: ItemId,
    ) -> Result<Item, AppError> {
        let now = self.clock.now();
        let item = self.items.restore_item(id, now).await?;
        self.publish_change(item.rev, vec![item.id], Some(session_id), true);
        Ok(item)
    }

    pub async fn move_item(
        &self,
        session_id: SessionId,
        id: ItemId,
        target: MoveTarget,
    ) -> Result<Item, AppError> {
        let now = self.clock.now();
        let item = self.items.move_item(id, target, now).await?;
        self.publish_change(item.rev, vec![item.id], Some(session_id), false);
        Ok(item)
    }

    pub async fn batch_items(
        &self,
        session_id: SessionId,
        req: BatchRequest,
    ) -> Result<BatchResponse, AppError> {
        if req.ops.len() > 100 {
            return Err(AppError::BadRequest("批量操作最多 100 条".into()));
        }
        let now = self.clock.now();
        let settings = self.settings.get_settings(now).await?;

        let mut prepared = Vec::with_capacity(req.ops.len());
        for op in req.ops {
            match op {
                BatchOp::Complete { id } => prepared.push(PreparedBatchOp::Complete { id }),
                BatchOp::Reopen { id } => prepared.push(PreparedBatchOp::Reopen { id }),
                BatchOp::Delete { id } => prepared.push(PreparedBatchOp::Delete { id }),
                BatchOp::Restore { id } => prepared.push(PreparedBatchOp::Restore { id }),
                BatchOp::Patch { id, patch } => {
                    let current = self.items.get_item(id).await?;
                    let update = prepare_update_record(&current, patch, &settings, now)?;
                    prepared.push(PreparedBatchOp::Update { id, update });
                }
            }
        }

        let (items, rev) = self.items.apply_batch(&prepared, now).await?;
        let changed_ids: Vec<ItemId> = items.iter().map(|i| i.id).collect();
        if !changed_ids.is_empty() {
            self.publish_change(rev, changed_ids, Some(session_id), true);
        }

        Ok(BatchResponse { items, rev })
    }

    pub async fn sync_changes(&self, since: u64, limit: u32) -> Result<SyncResponse, AppError> {
        let (changes, next_rev, has_more) = self.items.sync_changes(since, limit).await?;
        Ok(SyncResponse {
            changes,
            next_rev,
            has_more,
            server_time: self.clock.now(),
        })
    }

    fn publish_change(
        &self,
        rev: u64,
        item_ids: Vec<ItemId>,
        origin_session: Option<SessionId>,
        wake_scheduler: bool,
    ) {
        self.hub.publish_all(SseEvent::Changed {
            rev,
            item_ids,
            origin_session,
        });
        if wake_scheduler {
            self.scheduler_wake.notify_one();
        }
    }
}

fn prepare_reminders(
    schedule: Option<&Schedule>,
    reminders: &[NewReminder],
    settings: &Settings,
    now: Timestamp,
) -> Vec<PreparedReminder> {
    reminders
        .iter()
        .filter_map(|rem| {
            let fire_at = compute_fire_at(schedule, &rem.trigger, settings)?;
            let state = if fire_at <= now {
                ReminderState::Missed
            } else {
                ReminderState::Pending
            };
            Some(PreparedReminder {
                id: rem.id.unwrap_or_else(ReminderId::new),
                trigger: rem.trigger.clone(),
                fire_at,
                state,
            })
        })
        .collect()
}

fn build_new_item_record(input: NewItem, settings: &Settings, now: Timestamp) -> NewItemRecord {
    let raw_reminders: Vec<NewReminder> = match input.reminders {
        Some(list) => list,
        None => default_triggers_for_item(
            input.kind,
            input.schedule.as_ref(),
            &settings.default_reminders,
        )
        .into_iter()
        .map(|trigger| NewReminder { id: None, trigger })
        .collect(),
    };
    let reminders = prepare_reminders(input.schedule.as_ref(), &raw_reminders, settings, now);

    NewItemRecord {
        id: ItemId::new(),
        kind: input.kind,
        title: input.title,
        notes: input.notes,
        schedule: input.schedule,
        default_tz: settings.timezone.clone(),
        priority: input.priority,
        tags: input.tags,
        reminders,
        now,
    }
}

fn prepare_update_record(
    current: &Item,
    patch: PatchItem,
    settings: &Settings,
    now: Timestamp,
) -> Result<UpdateItemRecord, AppError> {
    validate_patch_item(&patch, current.kind, current.schedule.as_ref())?;

    let new_kind = patch.kind.unwrap_or(current.kind);
    let new_title = patch.title.unwrap_or_else(|| current.title.clone());
    let new_notes = patch.notes.unwrap_or_else(|| current.notes.clone());
    let new_status = patch.status.unwrap_or(current.status);
    let new_priority = patch.priority.unwrap_or(current.priority);
    let schedule_changed = patch.schedule.is_some();
    let new_schedule = match patch.schedule {
        Some(s) => s,
        None => current.schedule.clone(),
    };
    let completed_at = match (current.status, new_status) {
        (ItemStatus::Open, ItemStatus::Done) => Some(now),
        (ItemStatus::Done, ItemStatus::Open) => None,
        _ => current.completed_at,
    };

    let reminders = if let Some(list) = &patch.reminders {
        ReminderMutation::Replace(prepare_reminders(new_schedule.as_ref(), list, settings, now))
    } else if schedule_changed {
        if new_schedule.is_none() {
            ReminderMutation::DeleteBeforeTriggers
        } else {
            let mut updates = Vec::new();
            for r in &current.reminders {
                if r.state == ReminderState::Pending
                    && let Some(fire_at) =
                        compute_fire_at(new_schedule.as_ref(), &r.trigger, settings)
                {
                    let state = if fire_at <= now {
                        ReminderState::Missed
                    } else {
                        ReminderState::Pending
                    };
                    updates.push((r.id, fire_at, state));
                }
            }
            ReminderMutation::UpdateStates(updates)
        }
    } else {
        ReminderMutation::Keep
    };

    Ok(UpdateItemRecord {
        kind: new_kind,
        title: new_title,
        notes: new_notes,
        status: new_status,
        schedule: new_schedule,
        default_tz: settings.timezone.clone(),
        priority: new_priority,
        completed_at,
        tags: patch.tags,
        reminders,
        now,
    })
}
