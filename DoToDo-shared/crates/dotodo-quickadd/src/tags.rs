use dotodo_protocol::Priority;

pub fn parse_tag(token: &str) -> Option<String> {
    let rest = token.strip_prefix('#')?;
    let trimmed = rest.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 32 {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn parse_priority(token: &str) -> Option<Priority> {
    match token {
        "!高" | "！高" | "!!!" | "!high" | "!3" => Some(Priority::HIGH),
        "!中" | "！中" | "!!" | "!med" | "!medium" | "!2" => Some(Priority::MEDIUM),
        "!低" | "！低" | "!" | "!low" | "!1" => Some(Priority::LOW),
        _ => None,
    }
}
