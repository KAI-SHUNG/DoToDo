use crate::{CivilDate, Item, ItemKind, ItemStatus, Schedule, Timestamp, TzName, View};
use std::cmp::Ordering;

/// Compute the inclusive local date span `(start_date, end_date)` of an item's schedule.
pub fn schedule_date_span(schedule: &Schedule, default_tz: &TzName) -> (CivilDate, CivilDate) {
    match schedule {
        Schedule::Date { date } => (*date, *date),
        Schedule::DateRange { start, end } => (*start, *end),
        Schedule::Datetime { at, tz } => {
            let d = at.to_civil_date(tz.as_ref().unwrap_or(default_tz));
            (d, d)
        }
        Schedule::TimeRange { start, end, tz } => {
            let zone = tz.as_ref().unwrap_or(default_tz);
            (start.to_civil_date(zone), end.to_civil_date(zone))
        }
    }
}

/// Whether a todo item is overdue at `(today, now)`. Events are never overdue.
pub fn is_overdue(item: &Item, today: CivilDate, now: Timestamp) -> bool {
    if item.kind != ItemKind::Todo || item.status != ItemStatus::Open || item.deleted_at.is_some() {
        return false;
    }
    match &item.schedule {
        Some(Schedule::Date { date }) => *date < today,
        Some(Schedule::Datetime { at, .. }) => *at < now,
        _ => false,
    }
}

/// Filter items according to a preset view (`today`, `upcoming`, `inbox`, `all`, `done`, `trash`).
pub fn filter_view<'a>(
    items: &'a [Item],
    view: View,
    today: CivilDate,
    tz: &TzName,
    upcoming_days: u32,
) -> Vec<&'a Item> {
    let upcoming_days = upcoming_days.clamp(1, 60) as i64;
    let tomorrow = today.tomorrow().unwrap_or(today);
    let upcoming_end = today
        .checked_add_days(upcoming_days)
        .unwrap_or(tomorrow);

    items
        .iter()
        .filter(|item| match view {
            View::Trash => item.deleted_at.is_some(),
            View::Done => item.deleted_at.is_none() && item.status == ItemStatus::Done,
            View::All => item.deleted_at.is_none(),
            View::Inbox => {
                item.deleted_at.is_none()
                    && item.status == ItemStatus::Open
                    && item.kind == ItemKind::Todo
                    && item.schedule.is_none()
            }
            View::Today => {
                if item.deleted_at.is_some() {
                    return false;
                }
                if item.status == ItemStatus::Done {
                    return item
                        .completed_at
                        .map(|t| t.to_civil_date(tz) == today)
                        .unwrap_or(false);
                }
                let Some(schedule) = &item.schedule else {
                    return false;
                };
                let (start, end) = schedule_date_span(schedule, tz);
                match item.kind {
                    ItemKind::Todo => start <= today,
                    ItemKind::Event => start <= today && end >= today,
                }
            }
            View::Upcoming => {
                if item.deleted_at.is_some() || item.status != ItemStatus::Open {
                    return false;
                }
                let Some(schedule) = &item.schedule else {
                    return false;
                };
                let (start, end) = schedule_date_span(schedule, tz);
                start <= upcoming_end && end >= tomorrow
            }
        })
        .collect()
}

fn schedule_start_time(schedule: &Schedule) -> Option<Timestamp> {
    match schedule {
        Schedule::Datetime { at, .. } => Some(*at),
        Schedule::TimeRange { start, .. } => Some(*start),
        Schedule::Date { .. } | Schedule::DateRange { .. } => None,
    }
}

/// Sort items in-place according to the view's canonical ordering.
pub fn sort_items(items: &mut [Item], view: View, today: CivilDate, now: Timestamp, tz: &TzName) {
    items.sort_by(|a, b| compare_items(a, b, view, today, now, tz));
}

pub fn compare_items(
    a: &Item,
    b: &Item,
    view: View,
    today: CivilDate,
    now: Timestamp,
    tz: &TzName,
) -> Ordering {
    match view {
        View::Done => b
            .completed_at
            .cmp(&a.completed_at)
            .then_with(|| a.sort_key.cmp(&b.sort_key)),
        View::Trash => b
            .deleted_at
            .cmp(&a.deleted_at)
            .then_with(|| a.sort_key.cmp(&b.sort_key)),
        View::Inbox => a.sort_key.cmp(&b.sort_key),
        View::Today => {
            // Done items at bottom; among open items: overdue -> timed -> all-day -> sort_key.
            let rank = |item: &Item| -> u8 {
                if item.status == ItemStatus::Done {
                    return 4;
                }
                if is_overdue(item, today, now) {
                    return 0;
                }
                match item.schedule.as_ref().and_then(schedule_start_time) {
                    Some(_) => 1,
                    None => 2,
                }
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| {
                    let ta = a.schedule.as_ref().and_then(schedule_start_time);
                    let tb = b.schedule.as_ref().and_then(schedule_start_time);
                    ta.cmp(&tb)
                })
                .then_with(|| a.sort_key.cmp(&b.sort_key))
        }
        View::Upcoming | View::All => {
            let key = |item: &Item| -> (u8, Option<CivilDate>, Option<Timestamp>) {
                match &item.schedule {
                    Some(s) => {
                        let (start_date, _) = schedule_date_span(s, tz);
                        (0, Some(start_date), schedule_start_time(s))
                    }
                    None => (1, None, None),
                }
            };
            key(a)
                .cmp(&key(b))
                .then_with(|| a.sort_key.cmp(&b.sort_key))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ItemId, Priority, SortKey};

    fn make_item(title: &str, kind: ItemKind, schedule: Option<Schedule>, sort_key: &str) -> Item {
        let now: Timestamp = "2026-12-12T10:00:00+08:00".parse().unwrap();
        Item {
            id: ItemId::new(),
            kind,
            title: title.into(),
            notes: String::new(),
            status: ItemStatus::Open,
            schedule,
            reminders: vec![],
            priority: Priority::NONE,
            tags: vec![],
            sort_key: SortKey::from(sort_key),
            completed_at: None,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            version: 1,
            rev: 1,
        }
    }

    #[test]
    fn filter_and_sort_today_view() {
        let today = CivilDate::new(2026, 12, 12).unwrap();
        let now: Timestamp = "2026-12-12T10:00:00+08:00".parse().unwrap();
        let tz = TzName::default();

        let overdue = make_item(
            "逾期",
            ItemKind::Todo,
            Some(Schedule::Date {
                date: CivilDate::new(2026, 12, 11).unwrap(),
            }),
            "b",
        );
        let timed = make_item(
            "会议",
            ItemKind::Event,
            Some(Schedule::Datetime {
                at: "2026-12-12T14:00:00+08:00".parse().unwrap(),
                tz: None,
            }),
            "c",
        );
        let allday = make_item(
            "今天待办",
            ItemKind::Todo,
            Some(Schedule::Date { date: today }),
            "a",
        );
        let inbox = make_item("收件箱", ItemKind::Todo, None, "d");

        let all = vec![allday, inbox, timed, overdue];
        let mut today_items: Vec<Item> = filter_view(&all, View::Today, today, &tz, 7)
            .into_iter()
            .cloned()
            .collect();
        sort_items(&mut today_items, View::Today, today, now, &tz);

        let titles: Vec<&str> = today_items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["逾期", "会议", "今天待办"]);
    }
}
