use crate::{
    ChannelConfig, ChannelType, ItemKind, MAX_BEFORE_MINUTES, NewChannel, NewItem, NewReminder,
    PatchItem, Priority, Schedule, Trigger, ValidationError,
};

pub const MAX_TITLE_CHARS: usize = 500;
pub const MAX_NOTES_CHARS: usize = 20_000;
pub const MAX_TAGS: usize = 20;
pub const MAX_TAG_CHARS: usize = 32;

pub fn validate_title(title: &str) -> Result<(), ValidationError> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(ValidationError::new(
            "title",
            "required",
            "标题不能为空",
        ));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(ValidationError::new(
            "title",
            "too_long",
            format!("标题长度不能超过 {MAX_TITLE_CHARS} 个字符"),
        ));
    }
    Ok(())
}

pub fn validate_notes(notes: &str) -> Result<(), ValidationError> {
    if notes.chars().count() > MAX_NOTES_CHARS {
        return Err(ValidationError::new(
            "notes",
            "too_long",
            format!("备注长度不能超过 {MAX_NOTES_CHARS} 个字符"),
        ));
    }
    Ok(())
}

pub fn validate_priority(priority: Priority) -> Result<(), ValidationError> {
    if !priority.is_valid() {
        return Err(ValidationError::new(
            "priority",
            "out_of_range",
            "优先级必须在 0 到 3 之间",
        ));
    }
    Ok(())
}

pub fn validate_tags(tags: &[String]) -> Result<(), ValidationError> {
    if tags.len() > MAX_TAGS {
        return Err(ValidationError::new(
            "tags",
            "too_many",
            format!("标签数量不能超过 {MAX_TAGS} 个"),
        ));
    }
    for tag in tags {
        let len = tag.trim().chars().count();
        if len == 0 || len > MAX_TAG_CHARS {
            return Err(ValidationError::new(
                "tags",
                "invalid_tag",
                format!("标签长度必须在 1 到 {MAX_TAG_CHARS} 个字符之间"),
            ));
        }
    }
    Ok(())
}

pub fn validate_schedule(kind: ItemKind, schedule: Option<&Schedule>) -> Result<(), ValidationError> {
    match (kind, schedule) {
        (ItemKind::Event, None) => {
            return Err(ValidationError::new(
                "schedule",
                "required_for_event",
                "日程必须指定日期",
            ));
        }
        (ItemKind::Todo, Some(Schedule::DateRange { .. } | Schedule::TimeRange { .. })) => {
            return Err(ValidationError::new(
                "schedule",
                "range_not_allowed_for_todo",
                "待办不支持日期区间或时间区间",
            ));
        }
        (_, Some(Schedule::DateRange { start, end })) => {
            if end < start {
                return Err(ValidationError::new(
                    "schedule",
                    "invalid_range",
                    "结束日期不能早于开始日期",
                ));
            }
        }
        (_, Some(Schedule::Datetime { tz, .. })) => {
            if let Some(tz) = tz
                && !tz.is_valid()
            {
                return Err(ValidationError::new(
                    "schedule.tz",
                    "invalid_timezone",
                    "无效的时区名称",
                ));
            }
        }
        (_, Some(Schedule::TimeRange { start, end, tz })) => {
            if end <= start {
                return Err(ValidationError::new(
                    "schedule",
                    "invalid_range",
                    "结束时间必须晚于开始时间",
                ));
            }
            if let Some(tz) = tz
                && !tz.is_valid()
            {
                return Err(ValidationError::new(
                    "schedule.tz",
                    "invalid_timezone",
                    "无效的时区名称",
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

pub fn validate_reminders(
    reminders: &[NewReminder],
    has_schedule: bool,
) -> Result<(), ValidationError> {
    for r in reminders {
        match &r.trigger {
            Trigger::Before { minutes } => {
                if !has_schedule {
                    return Err(ValidationError::new(
                        "reminders",
                        "before_requires_schedule",
                        "无日期条目仅支持绝对时间提醒",
                    ));
                }
                if *minutes > MAX_BEFORE_MINUTES {
                    return Err(ValidationError::new(
                        "reminders",
                        "minutes_out_of_range",
                        format!("提前提醒分钟数不能超过 {MAX_BEFORE_MINUTES}"),
                    ));
                }
            }
            Trigger::At { .. } => {}
        }
    }
    Ok(())
}

/// Pure validation shared by clients (before submit) and server (before persistence).
pub fn validate_new_item(input: &NewItem) -> Result<(), ValidationError> {
    validate_title(&input.title)?;
    validate_notes(&input.notes)?;
    validate_priority(input.priority)?;
    validate_tags(&input.tags)?;
    validate_schedule(input.kind, input.schedule.as_ref())?;
    if let Some(reminders) = &input.reminders {
        validate_reminders(reminders, input.schedule.is_some())?;
    }
    Ok(())
}

/// Validate a partial update against the item's effective `kind` and `schedule`.
pub fn validate_patch_item(
    patch: &PatchItem,
    current_kind: ItemKind,
    current_schedule: Option<&Schedule>,
) -> Result<(), ValidationError> {
    if let Some(title) = &patch.title {
        validate_title(title)?;
    }
    if let Some(notes) = &patch.notes {
        validate_notes(notes)?;
    }
    if let Some(priority) = patch.priority {
        validate_priority(priority)?;
    }
    if let Some(tags) = &patch.tags {
        validate_tags(tags)?;
    }

    let effective_kind = patch.kind.unwrap_or(current_kind);
    let effective_schedule = match &patch.schedule {
        Some(Some(s)) => Some(s),
        Some(None) => None,
        None => current_schedule,
    };

    validate_schedule(effective_kind, effective_schedule)?;

    if let Some(reminders) = &patch.reminders {
        validate_reminders(reminders, effective_schedule.is_some())?;
    }
    Ok(())
}

pub fn validate_channel(input: &NewChannel) -> Result<(), ValidationError> {
    if input.name.trim().is_empty() || input.name.chars().count() > 64 {
        return Err(ValidationError::new(
            "name",
            "invalid_name",
            "通道名称长度必须在 1 到 64 个字符之间",
        ));
    }

    match (input.kind, &input.config) {
        (ChannelType::Bark, ChannelConfig::Bark(cfg)) => {
            if !(cfg.server.starts_with("https://") || cfg.server.starts_with("http://")) {
                return Err(ValidationError::new(
                    "config.server",
                    "invalid_url",
                    "Bark 服务地址必须以 http:// 或 https:// 开头",
                ));
            }
            if cfg.device_key.trim().is_empty() {
                return Err(ValidationError::new(
                    "config.device_key",
                    "required",
                    "Bark device_key 不能为空",
                ));
            }
        }
        (ChannelType::Desktop, ChannelConfig::Desktop(_)) => {}
        (ChannelType::Webhook, ChannelConfig::Webhook(cfg)) => {
            if !(cfg.url.starts_with("https://") || cfg.url.starts_with("http://")) {
                return Err(ValidationError::new(
                    "config.url",
                    "invalid_url",
                    "Webhook URL 必须以 http:// 或 https:// 开头",
                ));
            }
        }
        _ => {
            return Err(ValidationError::new(
                "config",
                "type_mismatch",
                "通道配置与通道类型不匹配",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BarkConfig, CivilDate, NotificationLevel, Timestamp};

    #[test]
    fn todo_without_date_is_valid() {
        let item = NewItem {
            kind: ItemKind::Todo,
            title: "买牛奶".into(),
            ..Default::default()
        };
        assert!(validate_new_item(&item).is_ok());
    }

    #[test]
    fn event_without_schedule_fails() {
        let item = NewItem {
            kind: ItemKind::Event,
            title: "开会".into(),
            schedule: None,
            ..Default::default()
        };
        let err = validate_new_item(&item).unwrap_err();
        assert_eq!(err.field, "schedule");
        assert_eq!(err.reason, "required_for_event");
    }

    #[test]
    fn todo_with_time_range_fails() {
        let t1: Timestamp = "2026-12-20T14:00:00+08:00".parse().unwrap();
        let t2: Timestamp = "2026-12-20T15:00:00+08:00".parse().unwrap();
        let item = NewItem {
            kind: ItemKind::Todo,
            title: "无效待办".into(),
            schedule: Some(Schedule::TimeRange {
                start: t1,
                end: t2,
                tz: None,
            }),
            ..Default::default()
        };
        assert_eq!(
            validate_new_item(&item).unwrap_err().reason,
            "range_not_allowed_for_todo"
        );
    }

    #[test]
    fn date_range_end_before_start_fails() {
        let item = NewItem {
            kind: ItemKind::Event,
            title: "出差".into(),
            schedule: Some(Schedule::DateRange {
                start: CivilDate::new(2026, 12, 26).unwrap(),
                end: CivilDate::new(2026, 12, 24).unwrap(),
            }),
            ..Default::default()
        };
        assert_eq!(
            validate_new_item(&item).unwrap_err().reason,
            "invalid_range"
        );
    }

    #[test]
    fn before_reminder_without_schedule_fails() {
        let item = NewItem {
            kind: ItemKind::Todo,
            title: "买牛奶".into(),
            reminders: Some(vec![NewReminder {
                id: None,
                trigger: Trigger::Before { minutes: 10 },
            }]),
            ..Default::default()
        };
        assert_eq!(
            validate_new_item(&item).unwrap_err().reason,
            "before_requires_schedule"
        );
    }

    #[test]
    fn bark_channel_validation() {
        let valid = NewChannel {
            kind: ChannelType::Bark,
            name: "我的 iPhone".into(),
            enabled: true,
            config: ChannelConfig::Bark(BarkConfig {
                server: "https://api.day.app".into(),
                device_key: "key123".into(),
                level: NotificationLevel::TimeSensitive,
                sound: None,
                group: None,
                icon: None,
                encryption: None,
            }),
        };
        assert!(validate_channel(&valid).is_ok());
    }
}
