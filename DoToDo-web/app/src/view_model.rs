use dotodo_protocol::{
    CivilDate, Item, ItemKind, ItemStatus, Timestamp, TzName, View, filter_view, is_overdue,
    schedule_date_span,
};

pub fn view_title(view: View) -> &'static str {
    match view {
        View::Today => "今天",
        View::Upcoming => "即将到来",
        View::Inbox => "收件箱",
        View::All => "全部",
        View::Done => "已完成",
        View::Trash => "回收站",
    }
}

pub fn view_short_title(view: View) -> &'static str {
    match view {
        View::Today => "今天",
        View::Upcoming => "即将",
        View::Inbox => "收件箱",
        View::All => "全部",
        View::Done => "已完成",
        View::Trash => "回收站",
    }
}

/// Aggregated badge counts for every navigation view computed in a single pass.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ViewCounts {
    pub today: usize,
    pub upcoming: usize,
    pub inbox: usize,
    pub all: usize,
    pub done: usize,
    pub trash: usize,
}

impl ViewCounts {
    pub fn compute(items: &[Item], today: CivilDate, tz: &TzName, upcoming_days: u32) -> Self {
        let mut counts = Self::default();
        let upcoming_end = today
            .checked_add_days(upcoming_days as i64)
            .unwrap_or(today);

        for item in items {
            if item.deleted_at.is_some() {
                counts.trash += 1;
                continue;
            }
            if item.status == ItemStatus::Done {
                counts.done += 1;
                continue;
            }
            // Open, non-deleted item
            counts.all += 1;
            match &item.schedule {
                None => counts.inbox += 1,
                Some(sched) => {
                    let (start, end) = schedule_date_span(sched, tz);
                    if start <= today {
                        counts.today += 1;
                    }
                    if start <= upcoming_end && end >= today {
                        counts.upcoming += 1;
                    }
                }
            }
        }
        counts
    }

    pub fn for_view(&self, view: View) -> usize {
        match view {
            View::Today => self.today,
            View::Upcoming => self.upcoming,
            View::Inbox => self.inbox,
            View::All => self.all,
            View::Done => self.done,
            View::Trash => self.trash,
        }
    }
}

/// Four-section breakdown for the Today view.
#[derive(Debug, Clone, Default)]
pub struct TodayGroups {
    pub overdue: Vec<Item>,
    pub events: Vec<Item>,
    pub todos: Vec<Item>,
    pub done: Vec<Item>,
}

impl TodayGroups {
    pub fn partition(items: &[Item], today: CivilDate, now: Timestamp) -> Self {
        let mut groups = Self::default();
        for item in items {
            if item.status == ItemStatus::Done {
                groups.done.push(item.clone());
                continue;
            }
            let overdue = is_overdue(item, today, now);
            if overdue {
                groups.overdue.push(item.clone());
            }
            if item.kind == ItemKind::Event {
                groups.events.push(item.clone());
            } else if !overdue {
                groups.todos.push(item.clone());
            }
        }
        groups
    }
}

/// Filter and sort items for a specific view.
pub fn visible_items_for_view(
    all: &[Item],
    view: View,
    today: CivilDate,
    now: Timestamp,
    tz: &TzName,
) -> Vec<Item> {
    let mut filtered: Vec<Item> = filter_view(all, view, today, tz, 7)
        .into_iter()
        .cloned()
        .collect();
    dotodo_protocol::sort_items(&mut filtered, view, today, now, tz);
    filtered
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotodo_protocol::{ItemId, Priority, Schedule, SortKey};

    fn make_item(
        kind: ItemKind,
        status: ItemStatus,
        schedule: Option<Schedule>,
        deleted_at: Option<Timestamp>,
    ) -> Item {
        let now: Timestamp = "2026-12-18T10:00:00+08:00".parse().unwrap();
        Item {
            id: ItemId::new(),
            kind,
            title: "item".into(),
            notes: String::new(),
            status,
            schedule,
            reminders: vec![],
            priority: Priority::NONE,
            tags: vec![],
            sort_key: SortKey::default(),
            completed_at: None,
            deleted_at,
            created_at: now,
            updated_at: now,
            version: 1,
            rev: 1,
        }
    }

    #[test]
    fn computes_all_view_counts_in_single_pass() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let tz = TzName::new("Asia/Shanghai").unwrap();
        let now: Timestamp = "2026-12-18T10:00:00+08:00".parse().unwrap();

        let items = vec![
            make_item(ItemKind::Todo, ItemStatus::Open, None, None),
            make_item(
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: today }),
                None,
            ),
            make_item(
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::Date {
                    date: CivilDate::new(2026, 12, 20).unwrap(),
                }),
                None,
            ),
            make_item(ItemKind::Todo, ItemStatus::Done, None, None),
            make_item(ItemKind::Todo, ItemStatus::Open, None, Some(now)),
        ];

        let c = ViewCounts::compute(&items, today, &tz, 7);
        assert_eq!(c.inbox, 1);
        assert_eq!(c.today, 1);
        assert_eq!(c.upcoming, 2);
        assert_eq!(c.all, 3);
        assert_eq!(c.done, 1);
        assert_eq!(c.trash, 1);
    }

    #[test]
    fn partitions_today_groups_correctly() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let yesterday = CivilDate::new(2026, 12, 17).unwrap();
        let now: Timestamp = "2026-12-18T10:00:00+08:00".parse().unwrap();

        let items = vec![
            make_item(
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: yesterday }),
                None,
            ),
            make_item(
                ItemKind::Event,
                ItemStatus::Open,
                Some(Schedule::Date { date: today }),
                None,
            ),
            make_item(
                ItemKind::Todo,
                ItemStatus::Open,
                Some(Schedule::Date { date: today }),
                None,
            ),
            make_item(
                ItemKind::Todo,
                ItemStatus::Done,
                Some(Schedule::Date { date: today }),
                None,
            ),
        ];

        let g = TodayGroups::partition(&items, today, now);
        assert_eq!(g.overdue.len(), 1);
        assert_eq!(g.events.len(), 1);
        assert_eq!(g.todos.len(), 1);
        assert_eq!(g.done.len(), 1);
    }
}
