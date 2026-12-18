use dotodo_protocol::{
    CivilDate, Item, ItemKind, ItemStatus, Schedule, Timestamp, TzName, build_timestamp,
    schedule_date_span,
};
use std::cmp::Ordering;

/// Whether a scheduled event has already ended by `(today, now)`.
pub fn is_event_ended(item: &Item, today: CivilDate, now: Timestamp) -> bool {
    if item.kind != ItemKind::Event {
        return false;
    }
    match &item.schedule {
        Some(Schedule::TimeRange { end, .. }) => *end <= now,
        Some(Schedule::Datetime { at, .. }) => *at <= now,
        Some(Schedule::Date { date }) => *date < today,
        Some(Schedule::DateRange { end, .. }) => *end < today,
        None => false,
    }
}

fn schedule_start_time(schedule: &Schedule) -> Option<Timestamp> {
    match schedule {
        Schedule::Datetime { at, .. } => Some(*at),
        Schedule::TimeRange { start, .. } => Some(*start),
        Schedule::Date { .. } | Schedule::DateRange { .. } => None,
    }
}

fn ended_event_time(item: &Item, tz: &TzName) -> Option<Timestamp> {
    match &item.schedule {
        Some(Schedule::TimeRange { end, .. }) => Some(*end),
        Some(Schedule::Datetime { at, .. }) => Some(*at),
        Some(Schedule::Date { date }) => build_timestamp(*date, "23:59", tz),
        Some(Schedule::DateRange { end, .. }) => build_timestamp(*end, "23:59", tz),
        None => None,
    }
}

fn compare_chronological(a: &Item, b: &Item, tz: &TzName) -> Ordering {
    let key = |item: &Item| -> (u8, Option<CivilDate>, bool, Option<Timestamp>) {
        match &item.schedule {
            Some(s) => {
                let (start_date, _) = schedule_date_span(s, tz);
                let start_time = schedule_start_time(s);
                (0, Some(start_date), start_time.is_none(), start_time)
            }
            None => (1, None, true, None),
        }
    };
    key(a)
        .cmp(&key(b))
        .then_with(|| a.sort_key.cmp(&b.sort_key))
        .then_with(|| a.created_at.cmp(&b.created_at))
}

/// Active (unfinished) items for Today's card:
/// - Excludes deleted and completed items.
/// - Excludes events that have already ended.
/// - Returns all remaining todos and events sorted chronologically.
pub fn today_active_items(
    all: &[Item],
    today: CivilDate,
    now: Timestamp,
    tz: &TzName,
) -> Vec<Item> {
    let mut result: Vec<Item> = all
        .iter()
        .filter(|item| {
            if item.deleted_at.is_some() || item.status != ItemStatus::Open {
                return false;
            }
            let Some(schedule) = &item.schedule else {
                return false;
            };
            let (start, end) = schedule_date_span(schedule, tz);
            match item.kind {
                ItemKind::Todo => start <= today,
                ItemKind::Event => start <= today && end >= today && !is_event_ended(item, today, now),
            }
        })
        .cloned()
        .collect();
    result.sort_by(|a, b| compare_chronological(a, b, tz));
    result
}

/// Active (unfinished) items whose local date span covers tomorrow.
/// - Excludes deleted and completed items, plus events that have already ended.
/// - Multi-day items that overlap tomorrow are included.
pub fn tomorrow_active_items(
    all: &[Item],
    today: CivilDate,
    now: Timestamp,
    tz: &TzName,
) -> Vec<Item> {
    let Ok(tomorrow) = today.tomorrow() else {
        return Vec::new();
    };
    let mut result: Vec<Item> = all
        .iter()
        .filter(|item| {
            if item.deleted_at.is_some() || item.status != ItemStatus::Open {
                return false;
            }
            if item.kind == ItemKind::Event && is_event_ended(item, today, now) {
                return false;
            }
            let Some(schedule) = &item.schedule else {
                return false;
            };
            let (start, end) = schedule_date_span(schedule, tz);
            start <= tomorrow && end >= tomorrow
        })
        .cloned()
        .collect();
    result.sort_by(|a, b| compare_chronological(a, b, tz));
    result
}

/// Every unfinished item across all dates, sorted chronologically.
/// Completed tasks, deleted items, and events that have already ended are excluded,
/// matching the app-wide meaning of "unfinished" (ended events live on the Done page).
pub fn all_open_items(all: &[Item], today: CivilDate, now: Timestamp, tz: &TzName) -> Vec<Item> {
    let mut result: Vec<Item> = all
        .iter()
        .filter(|item| {
            item.deleted_at.is_none()
                && item.status == ItemStatus::Open
                && !is_event_ended(item, today, now)
        })
        .cloned()
        .collect();
    result.sort_by(|a, b| compare_chronological(a, b, tz));
    result
}

/// All completed items AND ended events (non-deleted), sorted in reverse chronological order.
pub fn done_items_desc(
    all: &[Item],
    today: CivilDate,
    now: Timestamp,
    tz: &TzName,
) -> Vec<Item> {
    let mut result: Vec<Item> = all
        .iter()
        .filter(|item| {
            item.deleted_at.is_none()
                && (item.status == ItemStatus::Done || is_event_ended(item, today, now))
        })
        .cloned()
        .collect();
    result.sort_by(|a, b| {
        let ta = a
            .completed_at
            .or_else(|| ended_event_time(a, tz))
            .unwrap_or(a.updated_at);
        let tb = b
            .completed_at
            .or_else(|| ended_event_time(b, tz))
            .unwrap_or(b.updated_at);
        tb.cmp(&ta)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.sort_key.cmp(&b.sort_key))
    });
    result
}

/// Soft-deleted items for the Trash view, sorted by deletion time descending.
pub fn trash_items_desc(all: &[Item]) -> Vec<Item> {
    let mut result: Vec<Item> = all
        .iter()
        .filter(|item| item.deleted_at.is_some())
        .cloned()
        .collect();
    result.sort_by(|a, b| {
        b.deleted_at
            .cmp(&a.deleted_at)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotodo_protocol::{ItemId, Priority, SortKey};

    fn make_item(
        title: &str,
        kind: ItemKind,
        status: ItemStatus,
        schedule: Option<Schedule>,
        completed_at: Option<Timestamp>,
        deleted_at: Option<Timestamp>,
    ) -> Item {
        let now: Timestamp = "2026-12-18T10:00:00+08:00".parse().unwrap();
        Item {
            id: ItemId::new(),
            kind,
            title: title.into(),
            notes: String::new(),
            status,
            schedule,
            reminders: vec![],
            priority: Priority::NONE,
            tags: vec![],
            sort_key: SortKey::default(),
            completed_at,
            deleted_at,
            created_at: now,
            updated_at: now,
            version: 1,
            rev: 1,
        }
    }

    #[test]
    fn hides_ended_events_and_sorts_today_chronologically() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let yesterday = CivilDate::new(2026, 12, 17).unwrap();
        let tz = TzName::new("Asia/Shanghai").unwrap();
        let now: Timestamp = "2026-12-18T12:00:00+08:00".parse().unwrap();

        let ended_event = make_item(
            "晨会（已结束）",
            ItemKind::Event,
            ItemStatus::Open,
            Some(Schedule::TimeRange {
                start: "2026-12-18T09:00:00+08:00".parse().unwrap(),
                end: "2026-12-18T10:00:00+08:00".parse().unwrap(),
                tz: Some(tz.clone()),
            }),
            None,
            None,
        );
        let ongoing_event = make_item(
            "午间评审（进行中）",
            ItemKind::Event,
            ItemStatus::Open,
            Some(Schedule::TimeRange {
                start: "2026-12-18T11:30:00+08:00".parse().unwrap(),
                end: "2026-12-18T12:30:00+08:00".parse().unwrap(),
                tz: Some(tz.clone()),
            }),
            None,
            None,
        );
        let afternoon_todo = make_item(
            "提交周报",
            ItemKind::Todo,
            ItemStatus::Open,
            Some(Schedule::Datetime {
                at: "2026-12-18T14:00:00+08:00".parse().unwrap(),
                tz: Some(tz.clone()),
            }),
            None,
            None,
        );
        let evening_event = make_item(
            "晚餐约会",
            ItemKind::Event,
            ItemStatus::Open,
            Some(Schedule::TimeRange {
                start: "2026-12-18T18:30:00+08:00".parse().unwrap(),
                end: "2026-12-18T20:00:00+08:00".parse().unwrap(),
                tz: Some(tz.clone()),
            }),
            None,
            None,
        );
        let allday_todo = make_item(
            "取快递",
            ItemKind::Todo,
            ItemStatus::Open,
            Some(Schedule::Date { date: today }),
            None,
            None,
        );
        let overdue_todo = make_item(
            "昨天遗留",
            ItemKind::Todo,
            ItemStatus::Open,
            Some(Schedule::Date { date: yesterday }),
            None,
            None,
        );
        let done_today = make_item(
            "已完成事项",
            ItemKind::Todo,
            ItemStatus::Done,
            Some(Schedule::Date { date: today }),
            Some(now),
            None,
        );

        let all = vec![
            evening_event,
            allday_todo,
            ended_event,
            done_today,
            afternoon_todo,
            overdue_todo,
            ongoing_event,
        ];

        let active = today_active_items(&all, today, now, &tz);
        let titles: Vec<&str> = active.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(
            titles,
            vec!["昨天遗留", "午间评审（进行中）", "提交周报", "晚餐约会", "取快递"]
        );
    }

    #[test]
    fn includes_ended_events_and_sorts_done_in_reverse_chronological_order() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let tz = TzName::new("Asia/Shanghai").unwrap();
        let now: Timestamp = "2026-12-18T16:00:00+08:00".parse().unwrap();

        let t1: Timestamp = "2026-12-18T08:00:00+08:00".parse().unwrap();
        let t2_start: Timestamp = "2026-12-18T10:00:00+08:00".parse().unwrap();
        let t2_end: Timestamp = "2026-12-18T11:30:00+08:00".parse().unwrap();
        let t3: Timestamp = "2026-12-18T15:00:00+08:00".parse().unwrap();

        let all = vec![
            make_item("最早完成待办", ItemKind::Todo, ItemStatus::Done, None, Some(t1), None),
            make_item("已删除完成", ItemKind::Todo, ItemStatus::Done, None, Some(t3), Some(t3)),
            make_item(
                "已结束日程",
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::TimeRange {
                    start: t2_start,
                    end: t2_end,
                    tz: Some(tz.clone()),
                }),
                None,
                None,
            ),
            make_item(
                "未结束日程",
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::TimeRange {
                    start: "2026-12-18T17:00:00+08:00".parse().unwrap(),
                    end: "2026-12-18T18:00:00+08:00".parse().unwrap(),
                    tz: Some(tz.clone()),
                }),
                None,
                None,
            ),
            make_item("最新完成待办", ItemKind::Todo, ItemStatus::Done, None, Some(t3), None),
            make_item("未完成待办", ItemKind::Todo, ItemStatus::Open, None, None, None),
        ];

        let done = done_items_desc(&all, today, now, &tz);
        let titles: Vec<&str> = done.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["最新完成待办", "已结束日程", "最早完成待办"]);
    }

    #[test]
    fn tomorrow_section_contains_only_items_overlapping_tomorrow() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let tomorrow = CivilDate::new(2026, 12, 19).unwrap();
        let yesterday = CivilDate::new(2026, 12, 17).unwrap();
        let day_after = CivilDate::new(2026, 12, 20).unwrap();
        let tz = TzName::new("Asia/Shanghai").unwrap();
        let now: Timestamp = "2026-12-18T12:00:00+08:00".parse().unwrap();

        let all = vec![
            make_item(
                "跨天日程",
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::DateRange {
                    start: today,
                    end: tomorrow,
                }),
                None,
                None,
            ),
            make_item(
                "明天上午日程",
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::TimeRange {
                    start: "2026-12-19T09:00:00+08:00".parse().unwrap(),
                    end: "2026-12-19T10:00:00+08:00".parse().unwrap(),
                    tz: Some(tz.clone()),
                }),
                None,
                None,
            ),
            make_item(
                "明天全天",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: tomorrow }),
                None,
                None,
            ),
            make_item(
                "今天到期",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: today }),
                None,
                None,
            ),
            make_item(
                "昨天逾期",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: yesterday }),
                None,
                None,
            ),
            make_item(
                "后天",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: day_after }),
                None,
                None,
            ),
            make_item(
                "明天已完成",
                ItemKind::Todo,
                ItemStatus::Done,
                Some(Schedule::Date { date: tomorrow }),
                Some(now),
                None,
            ),
            make_item(
                "明天已删除",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: tomorrow }),
                None,
                Some(now),
            ),
            make_item("无日期", ItemKind::Todo, ItemStatus::Open, None, None, None),
        ];

        let active = tomorrow_active_items(&all, today, now, &tz);
        let titles: Vec<&str> = active.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["跨天日程", "明天上午日程", "明天全天"]);
    }

    #[test]
    fn all_open_items_excludes_completed_deleted_and_ended_events() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let yesterday = CivilDate::new(2026, 12, 17).unwrap();
        let day_after = CivilDate::new(2026, 12, 20).unwrap();
        let tz = TzName::new("Asia/Shanghai").unwrap();
        let now: Timestamp = "2026-12-18T12:00:00+08:00".parse().unwrap();

        let all = vec![
            make_item(
                "逾期",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: yesterday }),
                None,
                None,
            ),
            make_item(
                "未结束日程",
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::TimeRange {
                    start: "2026-12-18T14:00:00+08:00".parse().unwrap(),
                    end: "2026-12-18T15:00:00+08:00".parse().unwrap(),
                    tz: Some(tz.clone()),
                }),
                None,
                None,
            ),
            make_item(
                "未来",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: day_after }),
                None,
                None,
            ),
            make_item("无日期", ItemKind::Todo, ItemStatus::Open, None, None, None),
            make_item(
                "已完成",
                ItemKind::Todo,
                ItemStatus::Done,
                Some(Schedule::Date { date: today }),
                Some(now),
                None,
            ),
            make_item(
                "已删除",
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: today }),
                None,
                Some(now),
            ),
            make_item(
                "已结束日程",
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::TimeRange {
                    start: "2026-12-18T09:00:00+08:00".parse().unwrap(),
                    end: "2026-12-18T10:00:00+08:00".parse().unwrap(),
                    tz: Some(tz.clone()),
                }),
                None,
                None,
            ),
        ];

        let active = all_open_items(&all, today, now, &tz);
        let titles: Vec<&str> = active.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["逾期", "未结束日程", "未来", "无日期"]);

        let trashed = trash_items_desc(&all);
        assert_eq!(trashed.len(), 1);
        assert_eq!(trashed[0].title, "已删除");
    }
}
