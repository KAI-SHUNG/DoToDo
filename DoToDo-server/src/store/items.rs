use crate::domain::{
    ScheduleColumns, compute_fire_at, default_triggers_for_item, expand_schedule, rebuild_schedule,
};
use crate::error::AppError;
use crate::store::SqliteStore;
use dotodo_protocol::{
    Item, ItemId, ItemKind, ItemStatus, MoveTarget, NewItem, NewReminder, PatchItem, Priority,
    Reminder, ReminderId, ReminderState, Settings, SortKey, Timestamp, Trigger, key_between,
    validate_new_item, validate_patch_item,
};
use sqlx::{Row, Sqlite, Transaction};
use std::collections::HashMap;

fn kind_str(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Todo => "todo",
        ItemKind::Event => "event",
    }
}

fn str_kind(s: &str) -> ItemKind {
    match s {
        "event" => ItemKind::Event,
        _ => ItemKind::Todo,
    }
}

fn status_str(s: ItemStatus) -> &'static str {
    match s {
        ItemStatus::Open => "open",
        ItemStatus::Done => "done",
    }
}

fn str_status(s: &str) -> ItemStatus {
    match s {
        "done" => ItemStatus::Done,
        _ => ItemStatus::Open,
    }
}

fn rem_state_str(s: ReminderState) -> &'static str {
    match s {
        ReminderState::Pending => "pending",
        ReminderState::Fired => "fired",
        ReminderState::Missed => "missed",
        ReminderState::Cancelled => "cancelled",
    }
}

fn str_rem_state(s: &str) -> ReminderState {
    match s {
        "fired" => ReminderState::Fired,
        "missed" => ReminderState::Missed,
        "cancelled" => ReminderState::Cancelled,
        _ => ReminderState::Pending,
    }
}

fn row_to_item(
    row: &sqlx::sqlite::SqliteRow,
    tags: Vec<String>,
    reminders: Vec<Reminder>,
) -> Result<Item, AppError> {
    let id: ItemId = row
        .get::<String, _>("id")
        .parse()
        .map_err(|e| AppError::Internal(format!("invalid item id: {e}")))?;

    let cols = ScheduleColumns {
        sched_type: row.get("sched_type"),
        start_date: row.get("start_date"),
        end_date: row.get("end_date"),
        start_at: row.get("start_at"),
        end_at: row.get("end_at"),
        tz: row.get("tz"),
    };
    let schedule = rebuild_schedule(&cols);

    let completed_at: Option<i64> = row.get("completed_at");
    let deleted_at: Option<i64> = row.get("deleted_at");

    Ok(Item {
        id,
        kind: str_kind(row.get::<String, _>("kind").as_str()),
        title: row.get("title"),
        notes: row.get("notes"),
        status: str_status(row.get::<String, _>("status").as_str()),
        schedule,
        reminders,
        priority: Priority(row.get::<i64, _>("priority") as u8),
        tags,
        sort_key: SortKey(row.get("sort_key")),
        completed_at: completed_at
            .map(Timestamp::from_millisecond)
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))?,
        deleted_at: deleted_at
            .map(Timestamp::from_millisecond)
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))?,
        created_at: Timestamp::from_millisecond(row.get("created_at"))
            .map_err(|e| AppError::Internal(e.to_string()))?,
        updated_at: Timestamp::from_millisecond(row.get("updated_at"))
            .map_err(|e| AppError::Internal(e.to_string()))?,
        version: row.get::<i64, _>("version") as u32,
        rev: row.get::<i64, _>("rev") as u64,
    })
}

async fn load_tags_for_item(
    tx: &mut Transaction<'_, Sqlite>,
    item_id: &str,
) -> Result<Vec<String>, AppError> {
    let tags: Vec<String> =
        sqlx::query_scalar("SELECT tag FROM item_tags WHERE item_id = ? ORDER BY tag")
            .bind(item_id)
            .fetch_all(&mut **tx)
            .await?;
    Ok(tags)
}

async fn load_reminders_for_item(
    tx: &mut Transaction<'_, Sqlite>,
    item_id: &str,
) -> Result<Vec<Reminder>, AppError> {
    let rows = sqlx::query(
        "SELECT id, trigger_type, minutes, at, fire_at, state \
         FROM reminders WHERE item_id = ? ORDER BY created_at ASC",
    )
    .bind(item_id)
    .fetch_all(&mut **tx)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id: ReminderId = row
            .get::<String, _>("id")
            .parse()
            .map_err(|e| AppError::Internal(format!("invalid reminder id: {e}")))?;
        let ttype: String = row.get("trigger_type");
        let trigger = if ttype == "before" {
            Trigger::Before {
                minutes: row.get::<i64, _>("minutes") as u32,
            }
        } else {
            let at_ms: i64 = row.get("at");
            Trigger::At {
                at: Timestamp::from_millisecond(at_ms)
                    .map_err(|e| AppError::Internal(e.to_string()))?,
            }
        };
        let fire_ms: i64 = row.get::<Option<i64>, _>("fire_at").unwrap_or(0);
        let fire_at = Timestamp::from_millisecond(fire_ms)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        out.push(Reminder {
            id,
            trigger,
            fire_at,
            state: str_rem_state(row.get::<String, _>("state").as_str()),
        });
    }
    Ok(out)
}

async fn get_item_tx(tx: &mut Transaction<'_, Sqlite>, id: ItemId) -> Result<Item, AppError> {
    let id_str = id.to_string();
    let row = sqlx::query("SELECT * FROM items WHERE id = ?")
        .bind(&id_str)
        .fetch_optional(&mut **tx)
        .await?
        .ok_or_else(|| AppError::NotFound("条目不存在".into()))?;
    let tags = load_tags_for_item(tx, &id_str).await?;
    let reminders = load_reminders_for_item(tx, &id_str).await?;
    row_to_item(&row, tags, reminders)
}

async fn replace_tags_tx(
    tx: &mut Transaction<'_, Sqlite>,
    item_id: &str,
    tags: &[String],
) -> Result<(), AppError> {
    sqlx::query("DELETE FROM item_tags WHERE item_id = ?")
        .bind(item_id)
        .execute(&mut **tx)
        .await?;
    for tag in tags {
        let trimmed = tag.trim();
        if !trimmed.is_empty() {
            sqlx::query("INSERT OR IGNORE INTO item_tags(item_id, tag) VALUES (?, ?)")
                .bind(item_id)
                .bind(trimmed)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}

async fn insert_reminders_tx(
    tx: &mut Transaction<'_, Sqlite>,
    item_id: &str,
    schedule: Option<&dotodo_protocol::Schedule>,
    reminders: &[NewReminder],
    settings: &Settings,
    now: Timestamp,
) -> Result<(), AppError> {
    for rem in reminders {
        let Some(fire_at) = compute_fire_at(schedule, &rem.trigger, settings) else {
            continue;
        };
        let state = if fire_at <= now {
            ReminderState::Missed
        } else {
            ReminderState::Pending
        };
        let rid = rem.id.unwrap_or_else(ReminderId::new);
        let (ttype, mins, at_ms) = match &rem.trigger {
            Trigger::Before { minutes } => ("before", Some(*minutes as i64), None),
            Trigger::At { at } => ("at", None, Some(at.as_millisecond())),
        };
        sqlx::query(
            "INSERT INTO reminders(id, item_id, trigger_type, minutes, at, fire_at, state, is_snooze, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?)",
        )
        .bind(rid.to_string())
        .bind(item_id)
        .bind(ttype)
        .bind(mins)
        .bind(at_ms)
        .bind(fire_at.as_millisecond())
        .bind(rem_state_str(state))
        .bind(now.as_millisecond())
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

impl SqliteStore {
    pub async fn get_item(&self, id: ItemId) -> Result<Item, AppError> {
        let mut tx = self.pool.begin().await?;
        let item = get_item_tx(&mut tx, id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn list_all_items(&self) -> Result<Vec<Item>, AppError> {
        let rows = sqlx::query("SELECT * FROM items ORDER BY sort_key ASC")
            .fetch_all(&self.pool)
            .await?;

        let tag_rows = sqlx::query("SELECT item_id, tag FROM item_tags ORDER BY tag")
            .fetch_all(&self.pool)
            .await?;
        let mut tags_map: HashMap<String, Vec<String>> = HashMap::new();
        for r in tag_rows {
            tags_map
                .entry(r.get("item_id"))
                .or_default()
                .push(r.get("tag"));
        }

        let rem_rows = sqlx::query(
            "SELECT id, item_id, trigger_type, minutes, at, fire_at, state \
             FROM reminders ORDER BY created_at ASC",
        )
        .fetch_all(&self.pool)
        .await?;
        let mut rem_map: HashMap<String, Vec<Reminder>> = HashMap::new();
        for r in rem_rows {
            let item_id: String = r.get("item_id");
            let id: ReminderId = r
                .get::<String, _>("id")
                .parse::<ReminderId>()
                .map_err(|e| AppError::Internal(e.to_string()))?;
            let ttype: String = r.get("trigger_type");
            let trigger = if ttype == "before" {
                Trigger::Before {
                    minutes: r.get::<i64, _>("minutes") as u32,
                }
            } else {
                Trigger::At {
                    at: Timestamp::from_millisecond(r.get::<i64, _>("at"))
                        .map_err(|e| AppError::Internal(e.to_string()))?,
                }
            };
            let fire_at = Timestamp::from_millisecond(
                r.get::<Option<i64>, _>("fire_at").unwrap_or(0),
            )
            .map_err(|e| AppError::Internal(e.to_string()))?;
            rem_map.entry(item_id).or_default().push(Reminder {
                id,
                trigger,
                fire_at,
                state: str_rem_state(r.get::<String, _>("state").as_str()),
            });
        }

        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let id_str: String = row.get("id");
            let tags = tags_map.remove(&id_str).unwrap_or_default();
            let rems = rem_map.remove(&id_str).unwrap_or_default();
            out.push(row_to_item(row, tags, rems)?);
        }
        Ok(out)
    }

    pub async fn create_item(
        &self,
        input: NewItem,
        settings: &Settings,
        now: Timestamp,
    ) -> Result<Item, AppError> {
        validate_new_item(&input)?;

        let mut tx = self.pool.begin().await?;
        let rev = Self::next_rev_tx(&mut tx).await?;
        let last_key: Option<String> =
            sqlx::query_scalar("SELECT sort_key FROM items ORDER BY sort_key DESC LIMIT 1")
                .fetch_optional(&mut *tx)
                .await?;
        let sort_key = key_between(last_key.as_deref(), None);

        let id = ItemId::new();
        let id_str = id.to_string();
        let cols = expand_schedule(input.schedule.as_ref(), &settings.timezone);

        sqlx::query(
            "INSERT INTO items(id, kind, title, notes, status, sched_type, start_date, end_date, start_at, end_at, tz, priority, sort_key, created_at, updated_at, version, rev) \
             VALUES (?, ?, ?, ?, 'open', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, ?)",
        )
        .bind(&id_str)
        .bind(kind_str(input.kind))
        .bind(input.title.trim())
        .bind(&input.notes)
        .bind(&cols.sched_type)
        .bind(&cols.start_date)
        .bind(&cols.end_date)
        .bind(cols.start_at)
        .bind(cols.end_at)
        .bind(&cols.tz)
        .bind(input.priority.0 as i64)
        .bind(sort_key.as_str())
        .bind(now.as_millisecond())
        .bind(now.as_millisecond())
        .bind(rev as i64)
        .execute(&mut *tx)
        .await?;

        replace_tags_tx(&mut tx, &id_str, &input.tags).await?;

        let reminders_to_create: Vec<NewReminder> = match input.reminders {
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
        insert_reminders_tx(
            &mut tx,
            &id_str,
            input.schedule.as_ref(),
            &reminders_to_create,
            settings,
            now,
        )
        .await?;

        let item = get_item_tx(&mut tx, id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn patch_item(
        &self,
        id: ItemId,
        patch: PatchItem,
        if_match: Option<u32>,
        settings: &Settings,
        now: Timestamp,
    ) -> Result<Item, AppError> {
        let mut tx = self.pool.begin().await?;
        let current = get_item_tx(&mut tx, id).await?;

        if let Some(expected) = if_match
            && current.version != expected
        {
            return Err(AppError::VersionMismatch(Box::new(current)));
        }

        validate_patch_item(&patch, current.kind, current.schedule.as_ref())?;

        let new_kind = patch.kind.unwrap_or(current.kind);
        let new_title = patch.title.unwrap_or(current.title);
        let new_notes = patch.notes.unwrap_or(current.notes);
        let new_status = patch.status.unwrap_or(current.status);
        let new_priority = patch.priority.unwrap_or(current.priority);
        let schedule_changed = patch.schedule.is_some();
        let new_schedule = match patch.schedule {
            Some(s) => s,
            None => current.schedule,
        };
        let completed_at = match (current.status, new_status) {
            (ItemStatus::Open, ItemStatus::Done) => Some(now.as_millisecond()),
            (ItemStatus::Done, ItemStatus::Open) => None,
            _ => current.completed_at.map(|t| t.as_millisecond()),
        };

        let rev = Self::next_rev_tx(&mut tx).await?;
        let id_str = id.to_string();
        let cols = expand_schedule(new_schedule.as_ref(), &settings.timezone);

        sqlx::query(
            "UPDATE items SET kind = ?, title = ?, notes = ?, status = ?, \
             sched_type = ?, start_date = ?, end_date = ?, start_at = ?, end_at = ?, tz = ?, \
             priority = ?, completed_at = ?, updated_at = ?, version = version + 1, rev = ? \
             WHERE id = ?",
        )
        .bind(kind_str(new_kind))
        .bind(new_title.trim())
        .bind(&new_notes)
        .bind(status_str(new_status))
        .bind(&cols.sched_type)
        .bind(&cols.start_date)
        .bind(&cols.end_date)
        .bind(cols.start_at)
        .bind(cols.end_at)
        .bind(&cols.tz)
        .bind(new_priority.0 as i64)
        .bind(completed_at)
        .bind(now.as_millisecond())
        .bind(rev as i64)
        .bind(&id_str)
        .execute(&mut *tx)
        .await?;

        if let Some(tags) = &patch.tags {
            replace_tags_tx(&mut tx, &id_str, tags).await?;
        }

        if let Some(reminders) = &patch.reminders {
            sqlx::query("DELETE FROM reminders WHERE item_id = ?")
                .bind(&id_str)
                .execute(&mut *tx)
                .await?;
            insert_reminders_tx(
                &mut tx,
                &id_str,
                new_schedule.as_ref(),
                reminders,
                settings,
                now,
            )
            .await?;
        } else if schedule_changed {
            // Recalculate pending `before` reminders; delete them if schedule cleared
            if new_schedule.is_none() {
                sqlx::query("DELETE FROM reminders WHERE item_id = ? AND trigger_type = 'before'")
                    .bind(&id_str)
                    .execute(&mut *tx)
                    .await?;
            } else {
                let rems = load_reminders_for_item(&mut tx, &id_str).await?;
                for r in rems {
                    if r.state == ReminderState::Pending
                        && let Some(fire_at) =
                            compute_fire_at(new_schedule.as_ref(), &r.trigger, settings)
                    {
                        let state = if fire_at <= now { "missed" } else { "pending" };
                        sqlx::query("UPDATE reminders SET fire_at = ?, state = ? WHERE id = ?")
                            .bind(fire_at.as_millisecond())
                            .bind(state)
                            .bind(r.id.to_string())
                            .execute(&mut *tx)
                            .await?;
                    }
                }
            }
        }

        let updated = get_item_tx(&mut tx, id).await?;
        tx.commit().await?;
        Ok(updated)
    }

    pub async fn delete_item(
        &self,
        id: ItemId,
        if_match: Option<u32>,
        now: Timestamp,
    ) -> Result<u64, AppError> {
        let mut tx = self.pool.begin().await?;
        let current = get_item_tx(&mut tx, id).await?;
        if let Some(expected) = if_match
            && current.version != expected
        {
            return Err(AppError::VersionMismatch(Box::new(current)));
        }
        let rev = Self::next_rev_tx(&mut tx).await?;
        let id_str = id.to_string();
        sqlx::query(
            "UPDATE items SET deleted_at = ?, updated_at = ?, version = version + 1, rev = ? WHERE id = ?",
        )
        .bind(now.as_millisecond())
        .bind(now.as_millisecond())
        .bind(rev as i64)
        .bind(&id_str)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE reminders SET state = 'cancelled' WHERE item_id = ? AND state = 'pending'",
        )
        .bind(&id_str)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(rev)
    }

    pub async fn complete_item(&self, id: ItemId, now: Timestamp) -> Result<Item, AppError> {
        let mut tx = self.pool.begin().await?;
        let _ = get_item_tx(&mut tx, id).await?;
        let rev = Self::next_rev_tx(&mut tx).await?;
        let id_str = id.to_string();
        sqlx::query(
            "UPDATE items SET status = 'done', completed_at = ?, updated_at = ?, version = version + 1, rev = ? WHERE id = ?",
        )
        .bind(now.as_millisecond())
        .bind(now.as_millisecond())
        .bind(rev as i64)
        .bind(&id_str)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE reminders SET state = 'cancelled' WHERE item_id = ? AND state = 'pending'",
        )
        .bind(&id_str)
        .execute(&mut *tx)
        .await?;
        let item = get_item_tx(&mut tx, id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn reopen_item(&self, id: ItemId, now: Timestamp) -> Result<Item, AppError> {
        let mut tx = self.pool.begin().await?;
        let _ = get_item_tx(&mut tx, id).await?;
        let rev = Self::next_rev_tx(&mut tx).await?;
        let id_str = id.to_string();
        sqlx::query(
            "UPDATE items SET status = 'open', completed_at = NULL, updated_at = ?, version = version + 1, rev = ? WHERE id = ?",
        )
        .bind(now.as_millisecond())
        .bind(rev as i64)
        .bind(&id_str)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE reminders SET state = 'pending' WHERE item_id = ? AND state = 'cancelled' AND fire_at > ?",
        )
        .bind(&id_str)
        .bind(now.as_millisecond())
        .execute(&mut *tx)
        .await?;
        let item = get_item_tx(&mut tx, id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn restore_item(&self, id: ItemId, now: Timestamp) -> Result<Item, AppError> {
        let mut tx = self.pool.begin().await?;
        let _ = get_item_tx(&mut tx, id).await?;
        let rev = Self::next_rev_tx(&mut tx).await?;
        let id_str = id.to_string();
        sqlx::query(
            "UPDATE items SET deleted_at = NULL, updated_at = ?, version = version + 1, rev = ? WHERE id = ?",
        )
        .bind(now.as_millisecond())
        .bind(rev as i64)
        .bind(&id_str)
        .execute(&mut *tx)
        .await?;
        let item = get_item_tx(&mut tx, id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn move_item(
        &self,
        id: ItemId,
        target: MoveTarget,
        now: Timestamp,
    ) -> Result<Item, AppError> {
        let mut tx = self.pool.begin().await?;
        let _ = get_item_tx(&mut tx, id).await?;
        let new_key = match target {
            MoveTarget::AfterId(anchor_id) => {
                let anchor_key: String =
                    sqlx::query_scalar("SELECT sort_key FROM items WHERE id = ?")
                        .bind(anchor_id.to_string())
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or_else(|| AppError::NotFound("目标条目不存在".into()))?;
                let next_key: Option<String> = sqlx::query_scalar(
                    "SELECT sort_key FROM items WHERE sort_key > ? ORDER BY sort_key ASC LIMIT 1",
                )
                .bind(&anchor_key)
                .fetch_optional(&mut *tx)
                .await?;
                key_between(Some(&anchor_key), next_key.as_deref())
            }
            MoveTarget::BeforeId(anchor_id) => {
                let anchor_key: String =
                    sqlx::query_scalar("SELECT sort_key FROM items WHERE id = ?")
                        .bind(anchor_id.to_string())
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or_else(|| AppError::NotFound("目标条目不存在".into()))?;
                let prev_key: Option<String> = sqlx::query_scalar(
                    "SELECT sort_key FROM items WHERE sort_key < ? ORDER BY sort_key DESC LIMIT 1",
                )
                .bind(&anchor_key)
                .fetch_optional(&mut *tx)
                .await?;
                key_between(prev_key.as_deref(), Some(&anchor_key))
            }
        };

        let rev = Self::next_rev_tx(&mut tx).await?;
        sqlx::query(
            "UPDATE items SET sort_key = ?, updated_at = ?, version = version + 1, rev = ? WHERE id = ?",
        )
        .bind(new_key.as_str())
        .bind(now.as_millisecond())
        .bind(rev as i64)
        .bind(id.to_string())
        .execute(&mut *tx)
        .await?;
        let item = get_item_tx(&mut tx, id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn sync_changes(
        &self,
        since: u64,
        limit: u32,
    ) -> Result<(Vec<Item>, u64, bool), AppError> {
        let min_rev = self.min_available_rev().await?;
        if since > 0 && since < min_rev {
            return Err(AppError::ResyncRequired);
        }

        let limit = limit.clamp(1, 500) as i64;
        let rows = sqlx::query("SELECT * FROM items WHERE rev > ? ORDER BY rev ASC LIMIT ?")
            .bind(since as i64)
            .bind(limit + 1)
            .fetch_all(&self.pool)
            .await?;

        let has_more = rows.len() as i64 > limit;
        let take_rows = &rows[..(rows.len().min(limit as usize))];

        let mut tx = self.pool.begin().await?;
        let mut items = Vec::with_capacity(take_rows.len());
        let mut max_rev = since;
        for row in take_rows {
            let id_str: String = row.get("id");
            let tags = load_tags_for_item(&mut tx, &id_str).await?;
            let rems = load_reminders_for_item(&mut tx, &id_str).await?;
            let item = row_to_item(row, tags, rems)?;
            if item.rev > max_rev {
                max_rev = item.rev;
            }
            items.push(item);
        }
        tx.commit().await?;

        let next_rev = if has_more {
            max_rev
        } else {
            self.current_rev().await?.max(max_rev)
        };
        Ok((items, next_rev, has_more))
    }
}
