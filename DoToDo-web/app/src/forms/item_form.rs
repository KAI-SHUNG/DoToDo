use dotodo_protocol::{
    CivilDate, Item, ItemKind, NewItem, NewReminder, PatchItem, Priority, Schedule, Trigger,
    TzName, View, build_timestamp, validate_new_item, validate_patch_item,
};
use dotodo_ui::format::format_hm;

/// Pure, UI-framework-independent form draft for creating or editing an `Item`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemFormDraft {
    pub title: String,
    pub notes: String,
    pub kind: ItemKind,
    pub date_enabled: bool,
    pub selected_date: CivilDate,
    /// Preserves the inclusive end date when editing an existing `Schedule::DateRange`.
    pub date_range_end: Option<CivilDate>,
    pub time_enabled: bool,
    pub start_time: String,
    pub end_time: String,
    pub reminder_opt: String,
    pub priority: Priority,
    pub tags_text: String,
}

impl ItemFormDraft {
    pub fn for_new(active_view: View, today: CivilDate) -> Self {
        Self {
            title: String::new(),
            notes: String::new(),
            kind: ItemKind::Todo,
            date_enabled: active_view != View::Inbox,
            selected_date: today,
            date_range_end: None,
            time_enabled: false,
            start_time: "09:00".to_string(),
            end_time: "10:00".to_string(),
            reminder_opt: "default".to_string(),
            priority: Priority::NONE,
            tags_text: String::new(),
        }
    }

    pub fn from_item(item: &Item, today: CivilDate, default_tz: &TzName) -> Self {
        let (date_enabled, selected_date, date_range_end, time_enabled, start_time, end_time) =
            match &item.schedule {
                None => (
                    false,
                    today,
                    None,
                    false,
                    "09:00".to_string(),
                    "10:00".to_string(),
                ),
                Some(Schedule::Date { date }) => (
                    true,
                    *date,
                    None,
                    false,
                    "09:00".to_string(),
                    "10:00".to_string(),
                ),
                Some(Schedule::DateRange { start, end }) => (
                    true,
                    *start,
                    Some(*end),
                    false,
                    "09:00".to_string(),
                    "10:00".to_string(),
                ),
                Some(Schedule::Datetime { at, tz }) => {
                    let z = tz.as_ref().unwrap_or(default_tz);
                    let hm = format_hm(*at, z);
                    let end_hm = if item.kind == ItemKind::Event {
                        hm.clone()
                    } else {
                        "10:00".to_string()
                    };
                    (
                        true,
                        at.to_civil_date(z),
                        None,
                        true,
                        hm,
                        end_hm,
                    )
                }
                Some(Schedule::TimeRange { start, end, tz }) => {
                    let z = tz.as_ref().unwrap_or(default_tz);
                    (
                        true,
                        start.to_civil_date(z),
                        None,
                        true,
                        format_hm(*start, z),
                        format_hm(*end, z),
                    )
                }
            };

        Self {
            title: item.title.clone(),
            notes: item.notes.clone(),
            kind: item.kind,
            date_enabled,
            selected_date,
            date_range_end,
            time_enabled,
            start_time,
            end_time,
            reminder_opt: reminder_option_from_item(item),
            priority: item.priority,
            tags_text: item.tags.join(", "),
        }
    }

    /// Update start time; for Events, if the new start time exceeds `end_time`,
    /// automatically jump `end_time` to the new start time.
    pub fn set_start_time(&mut self, next: String) {
        self.start_time = next;
        if self.kind == ItemKind::Event
            && let (Some(s), Some(e)) = (
                parse_hhmm_minutes(&self.start_time),
                parse_hhmm_minutes(&self.end_time),
            )
            && s > e
        {
            self.end_time = self.start_time.clone();
        }
    }

    pub fn build_schedule(&self, tz: &TzName) -> Result<Option<Schedule>, String> {
        let has_date = self.date_enabled || self.kind == ItemKind::Event;
        if !has_date {
            return Ok(None);
        }
        if !self.time_enabled {
            if self.kind == ItemKind::Event
                && let Some(end) = self.date_range_end
                && end >= self.selected_date
            {
                return Ok(Some(Schedule::DateRange {
                    start: self.selected_date,
                    end,
                }));
            }
            return Ok(Some(Schedule::Date {
                date: self.selected_date,
            }));
        }

        let start_ts = build_timestamp(self.selected_date, &self.start_time, tz)
            .ok_or_else(|| "请选择有效时间".to_string())?;
        if self.kind == ItemKind::Event {
            let end_ts = build_timestamp(self.selected_date, &self.end_time, tz)
                .ok_or_else(|| "请选择有效结束时间".to_string())?;
            if end_ts < start_ts {
                return Err("结束时间不能早于开始时间".to_string());
            }
            if end_ts == start_ts {
                Ok(Some(Schedule::Datetime {
                    at: start_ts,
                    tz: Some(tz.clone()),
                }))
            } else {
                Ok(Some(Schedule::TimeRange {
                    start: start_ts,
                    end: end_ts,
                    tz: Some(tz.clone()),
                }))
            }
        } else {
            Ok(Some(Schedule::Datetime {
                at: start_ts,
                tz: Some(tz.clone()),
            }))
        }
    }

    pub fn to_reminders(&self) -> Option<Vec<NewReminder>> {
        match self.reminder_opt.as_str() {
            "none" => Some(vec![]),
            "default" => None,
            "0" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 0 },
            }]),
            "10" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 10 },
            }]),
            "15" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 15 },
            }]),
            "30" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 30 },
            }]),
            "60" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 60 },
            }]),
            "1440" => Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 1440 },
            }]),
            _ => None,
        }
    }

    pub fn parsed_tags(&self) -> Vec<String> {
        parse_tags(&self.tags_text)
    }

    pub fn to_new_item(&self, tz: &TzName) -> Result<NewItem, String> {
        let schedule = self.build_schedule(tz)?;
        let input = NewItem {
            kind: self.kind,
            title: self.title.trim().to_string(),
            notes: self.notes.clone(),
            schedule,
            reminders: self.to_reminders(),
            priority: self.priority,
            tags: self.parsed_tags(),
        };
        validate_new_item(&input).map_err(|e| e.message)?;
        Ok(input)
    }

    pub fn to_patch_item(
        &self,
        orig_kind: ItemKind,
        orig_schedule: Option<&Schedule>,
        tz: &TzName,
    ) -> Result<PatchItem, String> {
        let schedule = self.build_schedule(tz)?;
        let patch = PatchItem {
            kind: Some(self.kind),
            title: Some(self.title.trim().to_string()),
            notes: Some(self.notes.clone()),
            schedule: Some(schedule),
            reminders: self.to_reminders(),
            priority: Some(self.priority),
            tags: Some(self.parsed_tags()),
            status: None,
        };
        validate_patch_item(&patch, orig_kind, orig_schedule).map_err(|e| e.message)?;
        Ok(patch)
    }
}

pub fn parse_tags(raw: &str) -> Vec<String> {
    raw.split([',', '，'])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_hhmm_minutes(hhmm: &str) -> Option<u16> {
    let (h, m) = hhmm.trim().split_once(':')?;
    let hh: u16 = h.parse().ok()?;
    let mm: u16 = m.parse().ok()?;
    if hh < 24 && mm < 60 {
        Some(hh * 60 + mm)
    } else {
        None
    }
}

pub fn reminder_option_from_item(item: &Item) -> String {
    if item.reminders.is_empty() {
        return "none".to_string();
    }
    match item.reminders[0].trigger {
        Trigger::Before { minutes: 0 } => "0".to_string(),
        Trigger::Before { minutes: 10 } => "10".to_string(),
        Trigger::Before { minutes: 15 } => "15".to_string(),
        Trigger::Before { minutes: 30 } => "30".to_string(),
        Trigger::Before { minutes: 60 } => "60".to_string(),
        Trigger::Before { minutes: 1440 } => "1440".to_string(),
        _ => "default".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotodo_protocol::{ItemId, ItemStatus, Reminder, ReminderId, ReminderState, SortKey, Timestamp};

    fn tz() -> TzName {
        TzName::new("Asia/Shanghai").unwrap()
    }

    #[test]
    fn creates_valid_event_and_rejects_inverted_time_range() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let mut draft = ItemFormDraft::for_new(View::Today, today);
        draft.title = "团队同步".into();
        draft.kind = ItemKind::Event;
        draft.time_enabled = true;
        draft.start_time = "14:00".into();
        draft.end_time = "13:00".into();
        draft.tags_text = "工作，重要, ".into();

        assert!(draft.to_new_item(&tz()).is_err());

        draft.end_time = "15:30".into();
        draft.reminder_opt = "15".into();
        let new_item = draft.to_new_item(&tz()).unwrap();
        assert_eq!(new_item.kind, ItemKind::Event);
        assert_eq!(new_item.tags, vec!["工作", "重要"]);
        assert!(matches!(new_item.schedule, Some(Schedule::TimeRange { .. })));
        assert_eq!(new_item.reminders.unwrap().len(), 1);
    }

    #[test]
    fn inbox_defaults_disable_date_and_roundtrip_from_item() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let inbox = ItemFormDraft::for_new(View::Inbox, today);
        assert!(!inbox.date_enabled);

        let now: Timestamp = "2026-12-18T08:00:00+08:00".parse().unwrap();
        let at: Timestamp = "2026-12-19T09:30:00+08:00".parse().unwrap();
        let existing = Item {
            id: ItemId::new(),
            kind: ItemKind::Todo,
            title: "买咖啡".into(),
            notes: "燕麦拿铁".into(),
            status: ItemStatus::Open,
            schedule: Some(Schedule::Datetime {
                at,
                tz: Some(tz()),
            }),
            reminders: vec![Reminder {
                id: ReminderId::new(),
                trigger: Trigger::Before { minutes: 30 },
                fire_at: now,
                state: ReminderState::Pending,
            }],
            priority: Priority(2),
            tags: vec!["生活".into()],
            sort_key: SortKey::default(),
            completed_at: None,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            version: 1,
            rev: 1,
        };

        let draft = ItemFormDraft::from_item(&existing, today, &tz());
        assert_eq!(draft.title, "买咖啡");
        assert!(draft.date_enabled);
        assert!(draft.time_enabled);
        assert_eq!(draft.start_time, "09:30");
        assert_eq!(draft.reminder_opt, "30");
        assert_eq!(draft.tags_text, "生活");

        let patch = draft
            .to_patch_item(existing.kind, existing.schedule.as_ref(), &tz())
            .unwrap();
        assert_eq!(patch.title.as_deref(), Some("买咖啡"));
        assert_eq!(patch.priority, Some(Priority(2)));
    }

    #[test]
    fn preserves_date_range_end_on_edit() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let now: Timestamp = "2026-12-18T08:00:00+08:00".parse().unwrap();
        let start = CivilDate::new(2026, 12, 20).unwrap();
        let end = CivilDate::new(2026, 12, 23).unwrap();
        let existing = Item {
            id: ItemId::new(),
            kind: ItemKind::Event,
            title: "年假旅行".into(),
            notes: String::new(),
            status: ItemStatus::Open,
            schedule: Some(Schedule::DateRange { start, end }),
            reminders: vec![],
            priority: Priority::NONE,
            tags: vec![],
            sort_key: SortKey::default(),
            completed_at: None,
            deleted_at: None,
            created_at: now,
            updated_at: now,
            version: 1,
            rev: 1,
        };

        let mut draft = ItemFormDraft::from_item(&existing, today, &tz());
        draft.title = "年假旅行（已订机票）".into();
        let patch = draft
            .to_patch_item(existing.kind, existing.schedule.as_ref(), &tz())
            .unwrap();
        assert_eq!(
            patch.schedule,
            Some(Some(Schedule::DateRange { start, end }))
        );
    }

    #[test]
    fn event_start_time_past_end_time_jumps_end_time_and_builds_point_event() {
        let today = CivilDate::new(2026, 12, 18).unwrap();
        let mut draft = ItemFormDraft::for_new(View::Today, today);
        draft.title = "临时会议".into();
        draft.kind = ItemKind::Event;
        draft.time_enabled = true;
        draft.start_time = "09:00".into();
        draft.end_time = "10:00".into();

        // Moving start time past end time jumps end time to match start time
        draft.set_start_time("14:30".into());
        assert_eq!(draft.start_time, "14:30");
        assert_eq!(draft.end_time, "14:30");

        // Equal start/end builds a valid point-in-time Event (Schedule::Datetime)
        let created = draft.to_new_item(&tz()).unwrap();
        assert!(matches!(created.schedule, Some(Schedule::Datetime { .. })));

        // Moving start time earlier than end time leaves end time intact
        draft.end_time = "16:00".into();
        draft.set_start_time("15:00".into());
        assert_eq!(draft.end_time, "16:00");
    }
}
