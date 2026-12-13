use crate::error::AppError;
use dotodo_protocol::{
    ChannelType, CivilDate, DeliveryState, Item, ItemId, ItemKind, ItemStatus, NotificationLevel,
    Priority, Reminder, ReminderId, ReminderState, Schedule, SessionKind, SortKey, Timestamp,
    Trigger, TzName, schedule_date_span,
};
use sqlx::Row;

#[derive(Debug, Clone, Default)]
pub struct ScheduleColumns {
    pub sched_type: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub start_at: Option<i64>,
    pub end_at: Option<i64>,
    pub tz: Option<String>,
}

pub fn expand_schedule(schedule: Option<&Schedule>, default_tz: &TzName) -> ScheduleColumns {
    let Some(s) = schedule else {
        return ScheduleColumns::default();
    };
    let (start_date, end_date) = schedule_date_span(s, default_tz);
    match s {
        Schedule::Date { .. } => ScheduleColumns {
            sched_type: Some("date".into()),
            start_date: Some(start_date.to_string()),
            end_date: Some(end_date.to_string()),
            start_at: None,
            end_at: None,
            tz: None,
        },
        Schedule::DateRange { .. } => ScheduleColumns {
            sched_type: Some("date_range".into()),
            start_date: Some(start_date.to_string()),
            end_date: Some(end_date.to_string()),
            start_at: None,
            end_at: None,
            tz: None,
        },
        Schedule::Datetime { at, tz } => ScheduleColumns {
            sched_type: Some("datetime".into()),
            start_date: Some(start_date.to_string()),
            end_date: Some(end_date.to_string()),
            start_at: Some(at.as_millisecond()),
            end_at: None,
            tz: tz.as_ref().map(|t| t.0.clone()),
        },
        Schedule::TimeRange { start, end, tz } => ScheduleColumns {
            sched_type: Some("time_range".into()),
            start_date: Some(start_date.to_string()),
            end_date: Some(end_date.to_string()),
            start_at: Some(start.as_millisecond()),
            end_at: Some(end.as_millisecond()),
            tz: tz.as_ref().map(|t| t.0.clone()),
        },
    }
}

pub fn rebuild_schedule(cols: &ScheduleColumns) -> Option<Schedule> {
    match cols.sched_type.as_deref()? {
        "date" => {
            let date = cols.start_date.as_deref()?.parse::<CivilDate>().ok()?;
            Some(Schedule::Date { date })
        }
        "date_range" => {
            let start = cols.start_date.as_deref()?.parse::<CivilDate>().ok()?;
            let end = cols.end_date.as_deref()?.parse::<CivilDate>().ok()?;
            Some(Schedule::DateRange { start, end })
        }
        "datetime" => {
            let at = Timestamp::from_millisecond(cols.start_at?).ok()?;
            let tz = cols.tz.clone().map(TzName);
            Some(Schedule::Datetime { at, tz })
        }
        "time_range" => {
            let start = Timestamp::from_millisecond(cols.start_at?).ok()?;
            let end = Timestamp::from_millisecond(cols.end_at?).ok()?;
            let tz = cols.tz.clone().map(TzName);
            Some(Schedule::TimeRange { start, end, tz })
        }
        _ => None,
    }
}

pub fn kind_str(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Todo => "todo",
        ItemKind::Event => "event",
    }
}

pub fn str_kind(s: &str) -> ItemKind {
    match s {
        "event" => ItemKind::Event,
        _ => ItemKind::Todo,
    }
}

pub fn status_str(s: ItemStatus) -> &'static str {
    match s {
        ItemStatus::Open => "open",
        ItemStatus::Done => "done",
    }
}

pub fn str_status(s: &str) -> ItemStatus {
    match s {
        "done" => ItemStatus::Done,
        _ => ItemStatus::Open,
    }
}

pub fn rem_state_str(s: ReminderState) -> &'static str {
    match s {
        ReminderState::Pending => "pending",
        ReminderState::Fired => "fired",
        ReminderState::Missed => "missed",
        ReminderState::Cancelled => "cancelled",
    }
}

pub fn str_rem_state(s: &str) -> ReminderState {
    match s {
        "fired" => ReminderState::Fired,
        "missed" => ReminderState::Missed,
        "cancelled" => ReminderState::Cancelled,
        _ => ReminderState::Pending,
    }
}

pub fn ch_type_str(t: ChannelType) -> &'static str {
    match t {
        ChannelType::Bark => "bark",
        ChannelType::Desktop => "desktop",
        ChannelType::Webhook => "webhook",
    }
}

pub fn str_ch_type(s: &str) -> ChannelType {
    match s {
        "bark" => ChannelType::Bark,
        "desktop" => ChannelType::Desktop,
        _ => ChannelType::Webhook,
    }
}

pub fn session_kind_str(k: SessionKind) -> &'static str {
    match k {
        SessionKind::Web => "web",
        SessionKind::Win => "win",
        SessionKind::Cli => "cli",
        SessionKind::Api => "api",
    }
}

pub fn str_session_kind(s: &str) -> SessionKind {
    match s {
        "web" => SessionKind::Web,
        "win" => SessionKind::Win,
        "cli" => SessionKind::Cli,
        _ => SessionKind::Api,
    }
}

pub fn level_str(l: NotificationLevel) -> &'static str {
    match l {
        NotificationLevel::Passive => "passive",
        NotificationLevel::Active => "active",
        NotificationLevel::TimeSensitive => "time_sensitive",
        NotificationLevel::Critical => "critical",
    }
}

pub fn str_level(s: &str) -> NotificationLevel {
    match s {
        "passive" => NotificationLevel::Passive,
        "active" => NotificationLevel::Active,
        "critical" => NotificationLevel::Critical,
        _ => NotificationLevel::TimeSensitive,
    }
}

pub fn str_deliv_state(s: &str) -> DeliveryState {
    match s {
        "sent" => DeliveryState::Sent,
        "acked" => DeliveryState::Acked,
        "failed" => DeliveryState::Failed,
        "expired" => DeliveryState::Expired,
        _ => DeliveryState::Queued,
    }
}

pub fn row_to_reminder(row: &sqlx::sqlite::SqliteRow) -> Result<Reminder, AppError> {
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
    let fire_at =
        Timestamp::from_millisecond(fire_ms).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(Reminder {
        id,
        trigger,
        fire_at,
        state: str_rem_state(row.get::<String, _>("state").as_str()),
    })
}

pub fn row_to_item(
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
