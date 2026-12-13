use dotodo_protocol::{Item, ItemKind, NotificationLevel, Priority, Schedule, Trigger, TzName};
use jiff::tz::TimeZone;

pub fn notification_level_for_item(item: &Item) -> NotificationLevel {
    if item.kind == ItemKind::Event || item.priority == Priority::HIGH {
        NotificationLevel::TimeSensitive
    } else if item.priority == Priority::LOW
        || matches!(item.schedule, Some(Schedule::Date { .. }))
    {
        NotificationLevel::Passive
    } else {
        NotificationLevel::Active
    }
}

fn format_hm(ts: dotodo_protocol::Timestamp, tz: &TzName) -> String {
    let zone = tz.to_time_zone().unwrap_or_else(|_| TimeZone::UTC);
    let z = ts.inner().to_zoned(zone);
    format!("{:02}:{:02}", z.hour(), z.minute())
}

fn format_lead(minutes: u32) -> String {
    if minutes == 0 {
        "现在".to_string()
    } else if minutes % 60 == 0 {
        format!("{} 小时后", minutes / 60)
    } else {
        format!("{minutes} 分钟后")
    }
}

pub fn build_notification_text(
    item: &Item,
    trigger: &Trigger,
    is_snooze: bool,
    delayed: bool,
    tz: &TzName,
) -> (String, String) {
    let title = item.title.clone();
    let base_body = match (&item.kind, &item.schedule, trigger) {
        (ItemKind::Event, Some(Schedule::TimeRange { start, end, tz: stz }), Trigger::Before { minutes }) => {
            let z = stz.as_ref().unwrap_or(tz);
            let range = format!("{}–{}", format_hm(*start, z), format_hm(*end, z));
            if *minutes == 0 {
                format!("{range} · 现在开始")
            } else {
                format!("{range} · {}开始", format_lead(*minutes))
            }
        }
        (ItemKind::Event, Some(Schedule::Datetime { at, tz: stz }), Trigger::Before { minutes }) => {
            let z = stz.as_ref().unwrap_or(tz);
            let hm = format_hm(*at, z);
            if *minutes == 0 {
                format!("{hm} · 现在开始")
            } else {
                format!("{hm} · {}开始", format_lead(*minutes))
            }
        }
        (ItemKind::Todo, Some(Schedule::Datetime { at, tz: stz }), Trigger::Before { minutes }) => {
            let z = stz.as_ref().unwrap_or(tz);
            let hm = format_hm(*at, z);
            if *minutes == 0 {
                format!("{hm} 截止")
            } else {
                format!("{hm} 截止 · 还有 {minutes} 分钟")
            }
        }
        (ItemKind::Todo, Some(Schedule::Date { .. }), _) => "今天截止".to_string(),
        (ItemKind::Event, Some(Schedule::Date { .. } | Schedule::DateRange { .. }), _) => {
            "全天日程".to_string()
        }
        _ => "定时提醒".to_string(),
    };

    let mut body = if is_snooze {
        format!("稍后提醒 · {base_body}")
    } else {
        base_body
    };
    if delayed {
        body.push_str("（延迟送达）");
    }

    let note_snippet: String = item
        .notes
        .replace(['\r', '\n'], " ")
        .trim()
        .chars()
        .take(60)
        .collect();
    if !note_snippet.is_empty() {
        body.push('\n');
        body.push_str(&note_snippet);
    }

    (title, body)
}
