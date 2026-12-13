use dotodo_protocol::CivilDate;
use jiff::civil::Time;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParsedTime {
    Point(Time),
    Range(Time, Time),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meridiem {
    Morning,   // 上午 / 早上 / 凌晨
    Afternoon, // 下午 / 傍晚
    Evening,   // 晚上 / 今晚 / 晚
}

/// Parse time tokens that may imply "today", such as `今晚8点` or `今晚8点-10点`.
pub fn parse_time_with_optional_today(
    token: &str,
    now_date: CivilDate,
) -> Option<(Option<CivilDate>, ParsedTime)> {
    if let Some(rest) = token.strip_prefix("今晚") {
        let parsed = parse_time_with_default_meridiem(rest, Some(Meridiem::Evening))?;
        return Some((Some(now_date), parsed));
    }
    if let Some(rest) = token.strip_prefix("明晚") {
        let tomorrow = now_date.tomorrow().ok()?;
        let parsed = parse_time_with_default_meridiem(rest, Some(Meridiem::Evening))?;
        return Some((Some(tomorrow), parsed));
    }
    parse_time(token).map(|t| (None, t))
}

/// Parse a standalone time point or time range (e.g. `9点`, `下午3点半`, `14:00-15:00`, `下午2点到3点半`).
pub fn parse_time(token: &str) -> Option<ParsedTime> {
    parse_time_with_default_meridiem(token, None)
}

fn parse_time_with_default_meridiem(
    token: &str,
    default_meridiem: Option<Meridiem>,
) -> Option<ParsedTime> {
    // Try range separators first: "-", "–", "—", "到", "至", "~"
    for sep in ["到", "至", "–", "—", "-", "~"] {
        if let Some((left, right)) = token.split_once(sep)
            && !left.is_empty()
            && !right.is_empty()
        {
            if let Some((start, left_meridiem)) =
                parse_single_time(left, default_meridiem)
            {
                let inherited = left_meridiem.or(default_meridiem);
                if let Some((end, _)) = parse_single_time(right, inherited) {
                    return Some(ParsedTime::Range(start, end));
                }
            }
        }
    }

    parse_single_time(token, default_meridiem).map(|(t, _)| ParsedTime::Point(t))
}

fn extract_meridiem(s: &str) -> (Option<Meridiem>, &str) {
    for (prefix, m) in [
        ("上午", Meridiem::Morning),
        ("早上", Meridiem::Morning),
        ("清晨", Meridiem::Morning),
        ("凌晨", Meridiem::Morning),
        ("中午", Meridiem::Afternoon),
        ("下午", Meridiem::Afternoon),
        ("傍晚", Meridiem::Afternoon),
        ("晚上", Meridiem::Evening),
        ("晚", Meridiem::Evening),
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return (Some(m), rest);
        }
    }
    (None, s)
}

fn apply_meridiem(hour: u8, meridiem: Option<Meridiem>) -> Option<i8> {
    if hour > 23 {
        return None;
    }
    let adjusted = match meridiem {
        Some(Meridiem::Morning) => {
            if hour == 12 {
                0
            } else {
                hour
            }
        }
        Some(Meridiem::Afternoon) => {
            if (1..=11).contains(&hour) {
                hour + 12
            } else {
                hour
            }
        }
        Some(Meridiem::Evening) => {
            if (1..=11).contains(&hour) {
                hour + 12
            } else {
                hour
            }
        }
        None => hour,
    };
    if adjusted <= 23 {
        Some(adjusted as i8)
    } else {
        None
    }
}

fn parse_single_time(
    token: &str,
    default_meridiem: Option<Meridiem>,
) -> Option<(Time, Option<Meridiem>)> {
    let (explicit_m, rest) = extract_meridiem(token);
    let eff_m = explicit_m.or(default_meridiem);

    // 1. HH:MM (24-hour or with meridiem, e.g. 14:30 or 下午3:30)
    if let Some((h_str, m_str)) = rest.split_once(':').or_else(|| rest.split_once('：')) {
        if !h_str.is_empty()
            && !m_str.is_empty()
            && h_str.bytes().all(|b| b.is_ascii_digit())
            && m_str.bytes().all(|b| b.is_ascii_digit())
        {
            let h: u8 = h_str.parse().ok()?;
            let m: u8 = m_str.parse().ok()?;
            if m > 59 {
                return None;
            }
            let hour = apply_meridiem(h, eff_m)?;
            let t = Time::new(hour, m as i8, 0, 0).ok()?;
            return Some((t, explicit_m));
        }
    }

    // 2. Chinese "X点" / "X点半" / "X点Y分" / "X点Y"
    if let Some((h_str, after_dian)) = rest.split_once('点') {
        let h = parse_hour_zh_or_ascii(h_str)?;
        let m: u8 = if after_dian.is_empty() || after_dian == "整" {
            0
        } else if after_dian == "半" {
            30
        } else {
            let min_str = after_dian.strip_suffix('分').unwrap_or(after_dian);
            let parsed_m: u8 = min_str.parse().ok()?;
            if parsed_m > 59 {
                return None;
            }
            parsed_m
        };
        let hour = apply_meridiem(h, eff_m)?;
        let t = Time::new(hour, m as i8, 0, 0).ok()?;
        return Some((t, explicit_m));
    }

    // 3. English "9am" / "3pm" / "3:30pm"
    if let Some(body) = rest.strip_suffix("am").or_else(|| rest.strip_suffix("AM")) {
        let (h, m) = parse_ascii_hm(body)?;
        let hour = apply_meridiem(h, Some(Meridiem::Morning))?;
        let t = Time::new(hour, m as i8, 0, 0).ok()?;
        return Some((t, Some(Meridiem::Morning)));
    }
    if let Some(body) = rest.strip_suffix("pm").or_else(|| rest.strip_suffix("PM")) {
        let (h, m) = parse_ascii_hm(body)?;
        let hour = apply_meridiem(h, Some(Meridiem::Afternoon))?;
        let t = Time::new(hour, m as i8, 0, 0).ok()?;
        return Some((t, Some(Meridiem::Afternoon)));
    }

    None
}

fn parse_ascii_hm(s: &str) -> Option<(u8, u8)> {
    if let Some((h_str, m_str)) = s.split_once(':') {
        let h: u8 = h_str.parse().ok()?;
        let m: u8 = m_str.parse().ok()?;
        if m <= 59 { Some((h, m)) } else { None }
    } else {
        let h: u8 = s.parse().ok()?;
        Some((h, 0))
    }
}

fn parse_hour_zh_or_ascii(s: &str) -> Option<u8> {
    if let Ok(v) = s.parse::<u8>() {
        return if v <= 23 { Some(v) } else { None };
    }
    match s {
        "零" => Some(0),
        "一" => Some(1),
        "二" | "两" => Some(2),
        "三" => Some(3),
        "四" => Some(4),
        "五" => Some(5),
        "六" => Some(6),
        "七" => Some(7),
        "八" => Some(8),
        "九" => Some(9),
        "十" => Some(10),
        "十一" => Some(11),
        "十二" => Some(12),
        _ => None,
    }
}
