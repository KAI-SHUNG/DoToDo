use dotodo_protocol::{MAX_BEFORE_MINUTES, Trigger};

pub fn parse_reminder(token: &str) -> Option<Trigger> {
    let rest = token.strip_prefix('@')?;
    if rest.is_empty() {
        return None;
    }

    match rest {
        "准时" | "ontime" | "0m" => return Some(Trigger::Before { minutes: 0 }),
        _ => {}
    }

    let body = rest.strip_prefix("提前").unwrap_or(rest);

    if let Some(num_str) = body
        .strip_suffix("分钟")
        .or_else(|| body.strip_suffix("分"))
        .or_else(|| body.strip_suffix('m'))
    {
        let mins: u32 = parse_uint_zh_or_ascii(num_str)?;
        if mins <= MAX_BEFORE_MINUTES {
            return Some(Trigger::Before { minutes: mins });
        }
        return None;
    }

    if let Some(num_str) = body
        .strip_suffix("小时")
        .or_else(|| body.strip_suffix("时"))
        .or_else(|| body.strip_suffix('h'))
    {
        let hours: u32 = parse_uint_zh_or_ascii(num_str)?;
        let mins = hours.checked_mul(60)?;
        if mins <= MAX_BEFORE_MINUTES {
            return Some(Trigger::Before { minutes: mins });
        }
        return None;
    }

    if let Some(num_str) = body
        .strip_suffix('天')
        .or_else(|| body.strip_suffix('d'))
    {
        let days: u32 = parse_uint_zh_or_ascii(num_str)?;
        let mins = days.checked_mul(1440)?;
        if mins <= MAX_BEFORE_MINUTES {
            return Some(Trigger::Before { minutes: mins });
        }
        return None;
    }

    None
}

fn parse_uint_zh_or_ascii(s: &str) -> Option<u32> {
    if let Ok(v) = s.parse::<u32>() {
        return Some(v);
    }
    match s {
        "半" => None,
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
        "十五" => Some(15),
        "三十" => Some(30),
        _ => None,
    }
}
