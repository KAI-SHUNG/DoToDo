use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;

/// Local calendar date (`YYYY-MM-DD`, floating without timezone).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String, format = "date", example = "2026-12-18"))]
pub struct CivilDate(pub Date);

impl CivilDate {
    pub fn new(year: i16, month: i8, day: i8) -> Result<Self, jiff::Error> {
        Date::new(year, month, day).map(Self)
    }

    pub fn inner(&self) -> Date {
        self.0
    }

    pub fn year(&self) -> i16 {
        self.0.year()
    }

    pub fn month(&self) -> i8 {
        self.0.month()
    }

    pub fn day(&self) -> i8 {
        self.0.day()
    }

    pub fn tomorrow(&self) -> Result<Self, jiff::Error> {
        self.0.tomorrow().map(Self)
    }

    pub fn yesterday(&self) -> Result<Self, jiff::Error> {
        self.0.yesterday().map(Self)
    }

    pub fn checked_add_days(&self, days: i64) -> Result<Self, jiff::Error> {
        self.0.checked_add(jiff::Span::new().days(days)).map(Self)
    }
}

impl fmt::Display for CivilDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.0.year(), self.0.month(), self.0.day())
    }
}

impl FromStr for CivilDate {
    type Err = jiff::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse::<Date>().map(Self)
    }
}

impl From<Date> for CivilDate {
    fn from(value: Date) -> Self {
        Self(value)
    }
}

impl Serialize for CivilDate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for CivilDate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        CivilDate::from_str(&s).map_err(serde::de::Error::custom)
    }
}

/// Absolute instant in time (RFC 3339).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String, format = "date-time", example = "2026-12-18T09:00:00+08:00"))]
pub struct Timestamp(pub jiff::Timestamp);

impl Timestamp {
    pub fn now() -> Self {
        Self(jiff::Timestamp::now())
    }

    pub fn from_millisecond(ms: i64) -> Result<Self, jiff::Error> {
        jiff::Timestamp::from_millisecond(ms).map(Self)
    }

    pub fn as_millisecond(&self) -> i64 {
        self.0.as_millisecond()
    }

    pub fn inner(&self) -> jiff::Timestamp {
        self.0
    }

    pub fn to_civil_date(&self, tz: &TzName) -> CivilDate {
        let zone = tz.to_time_zone().unwrap_or_else(|_| TimeZone::UTC);
        CivilDate(self.0.to_zoned(zone).date())
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for Timestamp {
    type Err = jiff::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse::<jiff::Timestamp>().map(Self)
    }
}

impl From<jiff::Timestamp> for Timestamp {
    fn from(value: jiff::Timestamp) -> Self {
        Self(value)
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Timestamp::from_str(&s).map_err(serde::de::Error::custom)
    }
}

/// IANA timezone name, e.g. `Asia/Shanghai`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[cfg_attr(feature = "openapi", schema(value_type = String, example = "Asia/Shanghai"))]
pub struct TzName(pub String);

impl TzName {
    pub fn new(name: impl Into<String>) -> Result<Self, jiff::Error> {
        let s = name.into();
        let _ = TimeZone::get(&s)?;
        Ok(Self(s))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn to_time_zone(&self) -> Result<TimeZone, jiff::Error> {
        TimeZone::get(&self.0)
    }

    pub fn is_valid(&self) -> bool {
        TimeZone::get(&self.0).is_ok()
    }
}

impl Default for TzName {
    fn default() -> Self {
        Self("Asia/Shanghai".to_string())
    }
}

impl fmt::Display for TzName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for TzName {
    type Err = jiff::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

/// Parse `"HH:MM"` into a `jiff::civil::Time`.
pub fn parse_hhmm(hhmm: &str) -> Option<Time> {
    let (h_str, m_str) = hhmm.split_once(':')?;
    let h: i8 = h_str.parse().ok()?;
    let m: i8 = m_str.parse().ok()?;
    Time::new(h, m, 0, 0).ok()
}

/// Combine a floating `CivilDate` and local `"HH:MM"` in `tz` into an absolute `Timestamp`.
pub fn build_timestamp(date: CivilDate, hhmm: &str, tz: &TzName) -> Option<Timestamp> {
    let t = parse_hhmm(hhmm)?;
    let dt = DateTime::from_parts(date.inner(), t);
    let zone = tz.to_time_zone().unwrap_or_else(|_| TimeZone::UTC);
    let zoned = zone.to_ambiguous_zoned(dt).compatible().ok()?;
    Some(Timestamp(zoned.timestamp()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_timestamp_in_timezone() {
        let date = CivilDate::new(2026, 12, 18).unwrap();
        let tz = TzName::new("Asia/Shanghai").unwrap();
        let ts = build_timestamp(date, "09:30", &tz).unwrap();
        assert_eq!(ts, "2026-12-18T09:30:00+08:00".parse().unwrap());
        assert!(build_timestamp(date, "25:00", &tz).is_none());
        assert!(build_timestamp(date, "invalid", &tz).is_none());
    }
}
