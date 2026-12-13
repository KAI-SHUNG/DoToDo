use dotodo_protocol::{NotificationLevel, QuietHours, Timestamp, TzName, parse_hhmm};
use jiff::civil::{DateTime, Time};
use jiff::tz::TimeZone;

/// If `now` falls inside `quiet_hours` (and not bypassed by `Critical`), return the
/// next timestamp when quiet hours end; otherwise return `now`.
pub fn next_allowed_delivery_time(
    now: Timestamp,
    level: NotificationLevel,
    qh: &QuietHours,
    tz: &TzName,
) -> Timestamp {
    if !qh.enabled {
        return now;
    }
    if level == NotificationLevel::Critical && qh.allow_critical {
        return now;
    }

    let zone = tz.to_time_zone().unwrap_or_else(|_| TimeZone::UTC);
    let zoned = now.inner().to_zoned(zone.clone());
    let local_time = zoned.time();
    let local_date = zoned.date();

    let fallback = Time::new(9, 0, 0, 0).expect("valid fallback time");
    let start = parse_hhmm(&qh.start).unwrap_or(fallback);
    let end = parse_hhmm(&qh.end).unwrap_or(fallback);

    if start == end {
        return now;
    }

    let (in_quiet, resume_date) = if start < end {
        // Same-day window, e.g. 13:00 - 15:00
        (local_time >= start && local_time < end, local_date)
    } else {
        // Overnight window, e.g. 23:00 - 07:30
        if local_time >= start {
            (true, local_date.tomorrow().unwrap_or(local_date))
        } else if local_time < end {
            (true, local_date)
        } else {
            (false, local_date)
        }
    };

    if !in_quiet {
        return now;
    }

    let dt = DateTime::from_parts(resume_date, end);
    zone.to_ambiguous_zoned(dt)
        .compatible()
        .map(|z| Timestamp(z.timestamp()))
        .unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overnight_quiet_hours_defers_until_end() {
        let qh = QuietHours {
            enabled: true,
            start: "23:00".into(),
            end: "07:30".into(),
            allow_critical: true,
        };
        let tz = TzName::new("Asia/Shanghai").unwrap();

        let late: Timestamp = "2026-12-12T23:30:00+08:00".parse().unwrap();
        let next = next_allowed_delivery_time(late, NotificationLevel::Active, &qh, &tz);
        assert_eq!(next, "2026-12-13T07:30:00+08:00".parse().unwrap());

        let early: Timestamp = "2026-12-13T03:00:00+08:00".parse().unwrap();
        let next2 = next_allowed_delivery_time(early, NotificationLevel::Active, &qh, &tz);
        assert_eq!(next2, "2026-12-13T07:30:00+08:00".parse().unwrap());

        // Critical bypasses quiet hours
        let crit = next_allowed_delivery_time(late, NotificationLevel::Critical, &qh, &tz);
        assert_eq!(crit, late);

        // Daytime passes through
        let day: Timestamp = "2026-12-13T10:00:00+08:00".parse().unwrap();
        let next3 = next_allowed_delivery_time(day, NotificationLevel::Active, &qh, &tz);
        assert_eq!(next3, day);
    }
}
