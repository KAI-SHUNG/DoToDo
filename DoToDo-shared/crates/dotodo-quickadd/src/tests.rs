use crate::{SpanKind, parse};
use dotodo_protocol::{CivilDate, ItemKind, Priority, Schedule, Trigger, TzName};

fn base_date() -> CivilDate {
    // 2026-12-12 is Saturday.
    CivilDate::new(2026, 12, 12).unwrap()
}

fn tz() -> TzName {
    TzName::new("Asia/Shanghai").unwrap()
}

#[test]
fn plain_inbox_todo() {
    let res = parse("买牛奶", base_date(), &tz());
    assert_eq!(res.kind, ItemKind::Todo);
    assert_eq!(res.title, "买牛奶");
    assert!(res.schedule.is_none());
    assert!(res.spans.is_empty());
}

#[test]
fn relative_dates() {
    let r = parse("今天 交周报", base_date(), &tz());
    assert_eq!(r.title, "交周报");
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 12).unwrap()
        })
    );

    let r = parse("明天 取快递", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 13).unwrap()
        })
    );

    let r = parse("后天 体检", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 14).unwrap()
        })
    );

    let r = parse("大后天 出发", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 15).unwrap()
        })
    );

    let r = parse("3天后 复查", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 15).unwrap()
        })
    );
}

#[test]
fn weekdays() {
    // 2026-12-12 is Saturday -> 周五 already passed, rolls to 2026-12-18
    let r = parse("周五 聚餐", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 18).unwrap()
        })
    );

    // 下周一 -> 2026-12-14
    let r = parse("下周一 晨会", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 14).unwrap()
        })
    );

    // 周日 -> tomorrow 2026-12-13
    let r = parse("周日 休息", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 13).unwrap()
        })
    );
}

#[test]
fn absolute_dates() {
    let r = parse("12月20日 牙医", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 20).unwrap()
        })
    );

    let r = parse("12/25 圣诞节", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2026, 12, 25).unwrap()
        })
    );

    let r = parse("2027-01-05 新年计划", base_date(), &tz());
    assert_eq!(
        r.schedule,
        Some(Schedule::Date {
            date: CivilDate::new(2027, 1, 5).unwrap()
        })
    );
}

#[test]
fn combined_date_time_tags_reminders_priority() {
    let r = parse("明天下午3点 和小王开会 #工作 @提前10分钟 !高", base_date(), &tz());
    assert_eq!(r.kind, ItemKind::Todo);
    assert_eq!(r.title, "和小王开会");
    assert_eq!(r.tags, vec!["工作"]);
    assert_eq!(r.priority, Priority::HIGH);
    assert_eq!(r.reminders, vec![Trigger::Before { minutes: 10 }]);
    match r.schedule {
        Some(Schedule::Datetime { at, .. }) => {
            assert_eq!(at, "2026-12-13T15:00:00+08:00".parse().unwrap());
        }
        other => panic!("unexpected schedule: {other:?}"),
    }
    assert!(r.spans.iter().any(|s| s.kind == SpanKind::Date));
    assert!(r.spans.iter().any(|s| s.kind == SpanKind::Time));
    assert!(r.spans.iter().any(|s| s.kind == SpanKind::Tag));
    assert!(r.spans.iter().any(|s| s.kind == SpanKind::Reminder));
    assert!(r.spans.iter().any(|s| s.kind == SpanKind::Priority));
}

#[test]
fn time_range_infers_event() {
    let r = parse("明天 下午2点到3点半 牙医 #生活 @提前1小时", base_date(), &tz());
    assert_eq!(r.kind, ItemKind::Event);
    assert_eq!(r.title, "牙医");
    assert_eq!(r.reminders, vec![Trigger::Before { minutes: 60 }]);
    match r.schedule {
        Some(Schedule::TimeRange { start, end, .. }) => {
            assert_eq!(start, "2026-12-13T14:00:00+08:00".parse().unwrap());
            assert_eq!(end, "2026-12-13T15:30:00+08:00".parse().unwrap());
        }
        other => panic!("unexpected schedule: {other:?}"),
    }
}

#[test]
fn iso_time_range_and_evening_today() {
    let r = parse("14:00-15:00 设计评审", base_date(), &tz());
    assert_eq!(r.kind, ItemKind::Event);
    assert_eq!(r.title, "设计评审");
    match r.schedule {
        Some(Schedule::TimeRange { start, end, .. }) => {
            assert_eq!(start, "2026-12-12T14:00:00+08:00".parse().unwrap());
            assert_eq!(end, "2026-12-12T15:00:00+08:00".parse().unwrap());
        }
        other => panic!("unexpected schedule: {other:?}"),
    }

    let r2 = parse("今晚8点 跑步 @准时", base_date(), &tz());
    assert_eq!(r2.title, "跑步");
    assert_eq!(r2.reminders, vec![Trigger::Before { minutes: 0 }]);
    match r2.schedule {
        Some(Schedule::Datetime { at, .. }) => {
            assert_eq!(at, "2026-12-12T20:00:00+08:00".parse().unwrap());
        }
        other => panic!("unexpected schedule: {other:?}"),
    }
}

#[test]
fn english_quickadd_cases() {
    let r = parse("tomorrow 9:30am Standup #team !2 @15m", base_date(), &tz());
    assert_eq!(r.title, "Standup");
    assert_eq!(r.tags, vec!["team"]);
    assert_eq!(r.priority, Priority::MEDIUM);
    assert_eq!(r.reminders, vec![Trigger::Before { minutes: 15 }]);
    match r.schedule {
        Some(Schedule::Datetime { at, .. }) => {
            assert_eq!(at, "2026-12-13T09:30:00+08:00".parse().unwrap());
        }
        other => panic!("unexpected schedule: {other:?}"),
    }
}
