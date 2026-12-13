use dotodo_protocol::{CivilDate, Schedule, Timestamp, Trigger, TzName};
use jiff::tz::TimeZone;

/// Format a `CivilDate` relative to `today` (e.g. `今天`, `明天`, `昨天`, `12月18日`).
pub fn format_relative_date(date: CivilDate, today: CivilDate) -> String {
    if date == today {
        return "今天".to_string();
    }
    if today.tomorrow().ok() == Some(date) {
        return "明天".to_string();
    }
    if today.yesterday().ok() == Some(date) {
        return "昨天".to_string();
    }
    if date.year() == today.year() {
        format!("{}月{}日", date.month(), date.day())
    } else {
        format!("{}年{}月{}日", date.year(), date.month(), date.day())
    }
}

/// Format a `Timestamp`'s local `HH:MM` in `tz`.
pub fn format_hm(ts: Timestamp, tz: &TzName) -> String {
    let zone = tz.to_time_zone().unwrap_or_else(|_| TimeZone::UTC);
    let zoned = ts.inner().to_zoned(zone);
    format!("{:02}:{:02}", zoned.hour(), zoned.minute())
}

/// Format an item's `Schedule` for list display.
pub fn format_schedule(schedule: &Schedule, today: CivilDate, default_tz: &TzName) -> String {
    match schedule {
        Schedule::Date { date } => format_relative_date(*date, today),
        Schedule::DateRange { start, end } => {
            if start.year() == end.year() && start.month() == end.month() {
                format!("{}月{}日–{}日", start.month(), start.day(), end.day())
            } else {
                format!(
                    "{}–{}",
                    format_relative_date(*start, today),
                    format_relative_date(*end, today)
                )
            }
        }
        Schedule::Datetime { at, tz } => {
            let zone = tz.as_ref().unwrap_or(default_tz);
            let date = at.to_civil_date(zone);
            let hm = format_hm(*at, zone);
            if date == today {
                hm
            } else {
                format!("{} {}", format_relative_date(date, today), hm)
            }
        }
        Schedule::TimeRange { start, end, tz } => {
            let zone = tz.as_ref().unwrap_or(default_tz);
            let start_date = start.to_civil_date(zone);
            let s_hm = format_hm(*start, zone);
            let e_hm = format_hm(*end, zone);
            if start_date == today {
                format!("{s_hm}–{e_hm}")
            } else {
                format!(
                    "{} {s_hm}–{e_hm}",
                    format_relative_date(start_date, today)
                )
            }
        }
    }
}

/// Format a reminder `Trigger` into concise Chinese copy.
pub fn format_trigger(trigger: &Trigger, today: CivilDate, tz: &TzName) -> String {
    match trigger {
        Trigger::Before { minutes: 0 } => "准时提醒".to_string(),
        Trigger::Before { minutes } if *minutes % 1440 == 0 => {
            format!("提前 {} 天", minutes / 1440)
        }
        Trigger::Before { minutes } if *minutes % 60 == 0 => {
            format!("提前 {} 小时", minutes / 60)
        }
        Trigger::Before { minutes } => format!("提前 {minutes} 分钟"),
        Trigger::At { at } => {
            let date = at.to_civil_date(tz);
            let hm = format_hm(*at, tz);
            format!("{} {}", format_relative_date(date, today), hm)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates_and_ranges() {
        let today = CivilDate::new(2026, 12, 12).unwrap();
        let tz = TzName::new("Asia/Shanghai").unwrap();

        assert_eq!(format_relative_date(today, today), "今天");
        assert_eq!(
            format_relative_date(CivilDate::new(2026, 12, 13).unwrap(), today),
            "明天"
        );
        assert_eq!(
            format_relative_date(CivilDate::new(2026, 12, 11).unwrap(), today),
            "昨天"
        );
        assert_eq!(
            format_relative_date(CivilDate::new(2026, 12, 18).unwrap(), today),
            "12月18日"
        );

        let range = Schedule::TimeRange {
            start: "2026-12-12T14:00:00+08:00".parse().unwrap(),
            end: "2026-12-12T15:00:00+08:00".parse().unwrap(),
            tz: None,
        };
        assert_eq!(format_schedule(&range, today, &tz), "14:00–15:00");
        assert_eq!(
            format_trigger(&Trigger::Before { minutes: 15 }, today, &tz),
            "提前 15 分钟"
        );
        assert_eq!(
            format_trigger(&Trigger::Before { minutes: 0 }, today, &tz),
            "准时提醒"
        );
    }
}
