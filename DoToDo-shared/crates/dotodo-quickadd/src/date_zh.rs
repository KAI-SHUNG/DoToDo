use dotodo_protocol::CivilDate;
use jiff::civil::Weekday;

/// Parse an exact date token.
pub fn parse_date(token: &str, now_date: CivilDate) -> Option<CivilDate> {
    let (date, consumed) = parse_date_prefix(token, now_date)?;
    if consumed == token.len() {
        Some(date)
    } else {
        None
    }
}

/// Try to parse a date at the beginning of `token`, returning `(date, bytes_consumed)`.
pub fn parse_date_prefix(token: &str, now_date: CivilDate) -> Option<(CivilDate, usize)> {
    // 1. Fixed Chinese relative keywords (longest first)
    for (kw, offset) in [
        ("大后天", 3i64),
        ("今天", 0),
        ("今日", 0),
        ("明天", 1),
        ("明日", 1),
        ("后天", 2),
        ("tomorrow", 1),
        ("today", 0),
    ] {
        if token.starts_with(kw) {
            return Some((now_date.checked_add_days(offset).ok()?, kw.len()));
        }
    }

    // 2. "N天后"
    if let Some((days, consumed)) = parse_n_days_later_prefix(token) {
        return Some((now_date.checked_add_days(days).ok()?, consumed));
    }

    // 3. Weekdays: 本周X / 下周X / 周X / 星期X
    if let Some((date, consumed)) = parse_weekday_prefix(token, now_date) {
        return Some((date, consumed));
    }

    // 4. ISO date YYYY-MM-DD (10 ASCII bytes)
    if token.len() >= 10 && token.is_char_boundary(10) {
        let head = &token[..10];
        let b = head.as_bytes();
        if b[4] == b'-' && b[7] == b'-' {
            if let Ok(d) = head.parse::<CivilDate>() {
                return Some((d, 10));
            }
        }
    }

    // 5. Chinese "M月D日" / "M月D号"
    if let Some((date, consumed)) = parse_zh_month_day_prefix(token, now_date) {
        return Some((date, consumed));
    }

    // 6. Short numeric "M/D" or "M-D" (only when entire token matches, to avoid clashing with time ranges)
    if let Some(date) = parse_short_numeric_date(token, now_date) {
        return Some((date, token.len()));
    }

    None
}

fn parse_n_days_later_prefix(token: &str) -> Option<(i64, usize)> {
    let mut digits_end = 0;
    for (idx, ch) in token.char_indices() {
        if ch.is_ascii_digit() {
            digits_end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if digits_end == 0 {
        return None;
    }
    let rest = &token[digits_end..];
    if rest.starts_with("天后") {
        let n: i64 = token[..digits_end].parse().ok()?;
        if (0..=3650).contains(&n) {
            return Some((n, digits_end + "天后".len()));
        }
    }
    None
}

fn parse_weekday_prefix(token: &str, now_date: CivilDate) -> Option<(CivilDate, usize)> {
    let (week_mode, prefix_len) = if token.starts_with("下周") {
        (1i64, "下周".len())
    } else if token.starts_with("下星期") {
        (1i64, "下星期".len())
    } else if token.starts_with("本周") {
        (0i64, "本周".len())
    } else if token.starts_with("本星期") {
        (0i64, "本星期".len())
    } else if token.starts_with("这周") {
        (0i64, "这周".len())
    } else if token.starts_with("周") {
        (-1i64, "周".len())
    } else if token.starts_with("星期") {
        (-1i64, "星期".len())
    } else {
        return None;
    };

    let rest = &token[prefix_len..];
    let first_ch = rest.chars().next()?;
    let target = match first_ch {
        '一' | '1' => Weekday::Monday,
        '二' | '2' => Weekday::Tuesday,
        '三' | '3' => Weekday::Wednesday,
        '四' | '4' => Weekday::Thursday,
        '五' | '5' => Weekday::Friday,
        '六' | '6' => Weekday::Saturday,
        '日' | '天' | '7' => Weekday::Sunday,
        _ => return None,
    };

    let consumed = prefix_len + first_ch.len_utf8();
    let cur_num = now_date.inner().weekday().to_monday_zero_offset() as i64;
    let tgt_num = target.to_monday_zero_offset() as i64;

    let delta = match week_mode {
        0 => tgt_num - cur_num,
        1 => (7 - cur_num) + tgt_num,
        _ => {
            // Bare "周五": if already passed this week, roll to next week.
            let diff = tgt_num - cur_num;
            if diff < 0 { diff + 7 } else { diff }
        }
    };

    Some((now_date.checked_add_days(delta).ok()?, consumed))
}

fn parse_zh_month_day_prefix(token: &str, now_date: CivilDate) -> Option<(CivilDate, usize)> {
    let month_pos = token.find('月')?;
    let month_str = &token[..month_pos];
    if month_str.is_empty() || !month_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let month: i8 = month_str.parse().ok()?;
    let after_month = &token[month_pos + '月'.len_utf8()..];

    let mut day_end = 0;
    for (idx, ch) in after_month.char_indices() {
        if ch.is_ascii_digit() {
            day_end = idx + ch.len_utf8();
        } else {
            break;
        }
    }
    if day_end == 0 {
        return None;
    }
    let day: i8 = after_month[..day_end].parse().ok()?;
    let after_day = &after_month[day_end..];
    let suffix_len = if after_day.starts_with('日') {
        '日'.len_utf8()
    } else if after_day.starts_with('号') {
        '号'.len_utf8()
    } else {
        0
    };

    let date = resolve_month_day(now_date, month, day)?;
    let consumed = month_pos + '月'.len_utf8() + day_end + suffix_len;
    Some((date, consumed))
}

fn parse_short_numeric_date(token: &str, now_date: CivilDate) -> Option<CivilDate> {
    let sep = if token.contains('/') {
        '/'
    } else if token.contains('-') {
        '-'
    } else {
        return None;
    };
    let mut parts = token.split(sep);
    let m_str = parts.next()?;
    let d_str = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if m_str.is_empty()
        || d_str.is_empty()
        || !m_str.bytes().all(|b| b.is_ascii_digit())
        || !d_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let month: i8 = m_str.parse().ok()?;
    let day: i8 = d_str.parse().ok()?;
    resolve_month_day(now_date, month, day)
}

fn resolve_month_day(now_date: CivilDate, month: i8, day: i8) -> Option<CivilDate> {
    let candidate = CivilDate::new(now_date.year(), month, day).ok()?;
    if candidate >= now_date {
        Some(candidate)
    } else {
        CivilDate::new(now_date.year() + 1, month, day).ok()
    }
}
