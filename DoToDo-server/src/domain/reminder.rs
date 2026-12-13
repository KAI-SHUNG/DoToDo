use dotodo_protocol::{
    DefaultReminders, ItemKind, Schedule, Settings, Timestamp, Trigger,
};
use jiff::civil::{DateTime, Time};
use jiff::tz::TimeZone;

/// Parse `"HH:MM"` into a `jiff::civil::Time`, falling back to `09:00`.
pub fn parse_hhmm(s: &str) -> Time {
    if let Some((h_str, m_str)) = s.split_once(':')
        && let (Ok(h), Ok(m)) = (h_str.parse::<i8>(), m_str.parse::<i8>())
        && let Ok(t) = Time::new(h, m, 0, 0)
    {
        return t;
    }
    Time::new(9, 0, 0, 0).expect("valid fallback time")
}

/// Compute absolute `fire_at` for a reminder trigger given the item's schedule and global settings.
pub fn compute_fire_at(
    schedule: Option<&Schedule>,
    trigger: &Trigger,
    settings: &Settings,
) -> Option<Timestamp> {
    match trigger {
        Trigger::At { at } => Some(*at),
        Trigger::Before { minutes } => {
            let base = base_timestamp(schedule?, settings)?;
            let fire_ms = base.as_millisecond() - (*minutes as i64) * 60_000;
            Timestamp::from_millisecond(fire_ms).ok()
        }
    }
}

fn base_timestamp(schedule: &Schedule, settings: &Settings) -> Option<Timestamp> {
    match schedule {
        Schedule::Datetime { at, .. } => Some(*at),
        Schedule::TimeRange { start, .. } => Some(*start),
        Schedule::Date { date } | Schedule::DateRange { start: date, .. } => {
            let zone = settings
                .timezone
                .to_time_zone()
                .unwrap_or_else(|_| TimeZone::UTC);
            let time = parse_hhmm(&settings.all_day_reminder_time);
            let dt = DateTime::from_parts(date.inner(), time);
            let zoned = zone.to_ambiguous_zoned(dt).compatible().ok()?;
            Some(Timestamp(zoned.timestamp()))
        }
    }
}

pub fn default_triggers_for_item(
    kind: ItemKind,
    schedule: Option<&Schedule>,
    defaults: &DefaultReminders,
) -> Vec<Trigger> {
    match (kind, schedule) {
        (ItemKind::Todo, Some(Schedule::Datetime { .. })) => defaults.todo_datetime.clone(),
        (ItemKind::Todo, Some(Schedule::Date { .. })) => defaults.todo_date.clone(),
        (ItemKind::Event, Some(Schedule::Datetime { .. } | Schedule::TimeRange { .. })) => {
            defaults.event_timed.clone()
        }
        (ItemKind::Event, Some(Schedule::Date { .. } | Schedule::DateRange { .. })) => {
            defaults.event_all_day.clone()
        }
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotodo_protocol::{CivilDate, QuietHours, TzName};

    fn test_settings() -> Settings {
        Settings {
            timezone: TzName::new("Asia/Shanghai").unwrap(),
            week_start: 1,
            all_day_reminder_time: "09:00".into(),
            default_reminders: DefaultReminders::default(),
            quiet_hours: QuietHours::default(),
            web_base_url: None,
            updated_at: Timestamp::now(),
        }
    }

    #[test]
    fn computes_fire_at_for_date_and_time_range() {
        let s = test_settings();
        let date_sched = Schedule::Date {
            date: CivilDate::new(2026, 12, 18).unwrap(),
        };
        let fire = compute_fire_at(Some(&date_sched), &Trigger::Before { minutes: 0 }, &s).unwrap();
        assert_eq!(fire, "2026-12-18T09:00:00+08:00".parse().unwrap());

        let tr = Schedule::TimeRange {
            start: "2026-12-20T14:00:00+08:00".parse().unwrap(),
            end: "2026-12-20T15:00:00+08:00".parse().unwrap(),
            tz: None,
        };
        let fire2 = compute_fire_at(Some(&tr), &Trigger::Before { minutes: 60 }, &s).unwrap();
        assert_eq!(fire2, "2026-12-20T13:00:00+08:00".parse().unwrap());
    }
}
