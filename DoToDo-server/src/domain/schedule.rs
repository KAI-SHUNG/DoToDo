use dotodo_protocol::{CivilDate, Schedule, Timestamp, TzName, schedule_date_span};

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
