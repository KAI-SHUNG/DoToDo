pub mod date_zh;
pub mod lexer;
pub mod reminder;
pub mod tags;
pub mod time_zh;

#[cfg(test)]
mod tests;

use dotodo_protocol::{
    CivilDate, ItemKind, NewItem, NewReminder, Priority, Schedule, Timestamp, Trigger, TzName,
};
use jiff::civil::{DateTime, Time};
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanKind {
    Date,
    Time,
    TimeRange,
    Reminder,
    Tag,
    Priority,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedSpan {
    pub start: usize,
    pub end: usize,
    pub kind: SpanKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuickParseResult {
    pub kind: ItemKind,
    pub title: String,
    pub schedule: Option<Schedule>,
    pub reminders: Vec<Trigger>,
    pub tags: Vec<String>,
    pub priority: Priority,
    pub spans: Vec<MatchedSpan>,
}

impl QuickParseResult {
    pub fn into_new_item(self) -> NewItem {
        let reminders = if self.reminders.is_empty() {
            None
        } else {
            Some(
                self.reminders
                    .into_iter()
                    .map(|trigger| NewReminder { id: None, trigger })
                    .collect(),
            )
        };
        NewItem {
            kind: self.kind,
            title: self.title,
            notes: String::new(),
            schedule: self.schedule,
            reminders,
            priority: self.priority,
            tags: self.tags,
        }
    }
}

/// Parse natural language quick-add input (Chinese & English) without regex.
pub fn parse(input: &str, now_date: CivilDate, tz: &TzName) -> QuickParseResult {
    let tokens = lexer::tokenize(input);

    let mut matched_date: Option<CivilDate> = None;
    let mut matched_time: Option<time_zh::ParsedTime> = None;
    let mut reminders: Vec<Trigger> = Vec::new();
    let mut tags_out: Vec<String> = Vec::new();
    let mut priority = Priority::NONE;
    let mut spans: Vec<MatchedSpan> = Vec::new();
    let mut title_parts: Vec<&str> = Vec::new();

    for tok in tokens {
        let text = tok.text;

        // 1. Tag (#work)
        if let Some(tag) = tags::parse_tag(text) {
            if !tags_out.contains(&tag) {
                tags_out.push(tag);
            }
            spans.push(MatchedSpan {
                start: tok.start,
                end: tok.end,
                kind: SpanKind::Tag,
                text: text.to_string(),
            });
            continue;
        }

        // 2. Priority (!高 / !!! / !中 / !! / !低 / !)
        if priority == Priority::NONE
            && let Some(p) = tags::parse_priority(text)
        {
            priority = p;
            spans.push(MatchedSpan {
                start: tok.start,
                end: tok.end,
                kind: SpanKind::Priority,
                text: text.to_string(),
            });
            continue;
        }

        // 3. Reminder (@准时 / @提前10分钟 / @提前1小时)
        if let Some(trigger) = reminder::parse_reminder(text) {
            reminders.push(trigger);
            spans.push(MatchedSpan {
                start: tok.start,
                end: tok.end,
                kind: SpanKind::Reminder,
                text: text.to_string(),
            });
            continue;
        }

        // 4. Combined date + time token (e.g. "明天下午3点", "后天上午10点", "今晚8点", "周五14:00-15:00")
        if matched_date.is_none()
            && let Some((date, consumed_bytes)) = date_zh::parse_date_prefix(text, now_date)
        {
            let rest = &text[consumed_bytes..];
            if rest.is_empty() {
                matched_date = Some(date);
                spans.push(MatchedSpan {
                    start: tok.start,
                    end: tok.end,
                    kind: SpanKind::Date,
                    text: text.to_string(),
                });
                continue;
            } else if matched_time.is_none()
                && let Some(parsed_t) = time_zh::parse_time(rest)
            {
                let span_kind = match parsed_t {
                    time_zh::ParsedTime::Range(_, _) => SpanKind::TimeRange,
                    time_zh::ParsedTime::Point(_) => SpanKind::Time,
                };
                matched_date = Some(date);
                matched_time = Some(parsed_t);
                spans.push(MatchedSpan {
                    start: tok.start,
                    end: tok.start + consumed_bytes,
                    kind: SpanKind::Date,
                    text: text[..consumed_bytes].to_string(),
                });
                spans.push(MatchedSpan {
                    start: tok.start + consumed_bytes,
                    end: tok.end,
                    kind: span_kind,
                    text: rest.to_string(),
                });
                continue;
            }
        }

        // 5. Standalone time or time range
        if matched_time.is_none()
            && let Some((maybe_date, parsed_t)) = time_zh::parse_time_with_optional_today(text, now_date)
        {
            if let Some(d) = maybe_date
                && matched_date.is_none()
            {
                matched_date = Some(d);
            }
            let span_kind = match parsed_t {
                time_zh::ParsedTime::Range(_, _) => SpanKind::TimeRange,
                time_zh::ParsedTime::Point(_) => SpanKind::Time,
            };
            matched_time = Some(parsed_t);
            spans.push(MatchedSpan {
                start: tok.start,
                end: tok.end,
                kind: span_kind,
                text: text.to_string(),
            });
            continue;
        }

        // 6. Standalone date
        if matched_date.is_none()
            && let Some(date) = date_zh::parse_date(text, now_date)
        {
            matched_date = Some(date);
            spans.push(MatchedSpan {
                start: tok.start,
                end: tok.end,
                kind: SpanKind::Date,
                text: text.to_string(),
            });
            continue;
        }

        title_parts.push(text);
    }

    let zone = tz.to_time_zone().unwrap_or_else(|_| TimeZone::UTC);
    let (kind, schedule) = match (matched_date, matched_time) {
        (None, None) => (ItemKind::Todo, None),
        (Some(date), None) => (ItemKind::Todo, Some(Schedule::Date { date })),
        (date_opt, Some(time_zh::ParsedTime::Point(t))) => {
            let date = date_opt.unwrap_or(now_date);
            let ts = to_timestamp(date, t, &zone);
            (
                ItemKind::Todo,
                Some(Schedule::Datetime {
                    at: ts,
                    tz: Some(tz.clone()),
                }),
            )
        }
        (date_opt, Some(time_zh::ParsedTime::Range(t_start, t_end))) => {
            let date = date_opt.unwrap_or(now_date);
            let start = to_timestamp(date, t_start, &zone);
            let end_date = if t_end <= t_start {
                date.tomorrow().unwrap_or(date)
            } else {
                date
            };
            let end = to_timestamp(end_date, t_end, &zone);
            (
                ItemKind::Event,
                Some(Schedule::TimeRange {
                    start,
                    end,
                    tz: Some(tz.clone()),
                }),
            )
        }
    };

    let title = title_parts.join(" ").trim().to_string();
    let final_title = if title.is_empty() {
        input.trim().to_string()
    } else {
        title
    };

    QuickParseResult {
        kind,
        title: final_title,
        schedule,
        reminders,
        tags: tags_out,
        priority,
        spans,
    }
}

fn to_timestamp(date: CivilDate, time: Time, zone: &TimeZone) -> Timestamp {
    let dt = DateTime::from_parts(date.inner(), time);
    let zoned = zone
        .to_ambiguous_zoned(dt)
        .compatible()
        .unwrap_or_else(|_| jiff::Timestamp::now().to_zoned(zone.clone()));
    Timestamp(zoned.timestamp())
}
