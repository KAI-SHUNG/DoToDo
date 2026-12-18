use crate::item::deserialize_double_option;
use crate::{Timestamp, Trigger, TzName};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct DefaultReminders {
    pub todo_datetime: Vec<Trigger>,
    pub todo_date: Vec<Trigger>,
    pub event_timed: Vec<Trigger>,
    pub event_all_day: Vec<Trigger>,
}

impl Default for DefaultReminders {
    fn default() -> Self {
        Self {
            todo_datetime: vec![Trigger::Before { minutes: 0 }],
            todo_date: vec![Trigger::Before { minutes: 0 }],
            event_timed: vec![Trigger::Before { minutes: 60 }],
            event_all_day: vec![Trigger::Before { minutes: 60 }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct QuietHours {
    pub enabled: bool,
    /// `HH:MM` (24-hour local time in `settings.timezone`).
    pub start: String,
    /// `HH:MM` (24-hour local time in `settings.timezone`).
    pub end: String,
    #[serde(default = "default_true")]
    pub allow_critical: bool,
}

fn default_true() -> bool {
    true
}

impl Default for QuietHours {
    fn default() -> Self {
        Self {
            enabled: false,
            start: "23:00".to_string(),
            end: "07:30".to_string(),
            allow_critical: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Settings {
    pub timezone: TzName,
    /// 1 = Monday, 7 = Sunday.
    pub week_start: u8,
    /// `HH:MM`, e.g. `"09:00"`.
    pub all_day_reminder_time: String,
    pub default_reminders: DefaultReminders,
    pub quiet_hours: QuietHours,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web_base_url: Option<String>,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PatchSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<TzName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_start: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_day_reminder_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_reminders: Option<DefaultReminders>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_hours: Option<QuietHours>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_double_option"
    )]
    pub web_base_url: Option<Option<String>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_settings_web_base_url_distinguishes_absent_null_and_value() {
        let absent: PatchSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(absent.web_base_url, None);

        let cleared: PatchSettings = serde_json::from_str(r#"{"web_base_url":null}"#).unwrap();
        assert_eq!(cleared.web_base_url, Some(None));

        let set: PatchSettings =
            serde_json::from_str(r#"{"web_base_url":"https://todo.example.com"}"#).unwrap();
        assert_eq!(
            set.web_base_url,
            Some(Some("https://todo.example.com".to_string()))
        );
    }
}
