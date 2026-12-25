//! Reads the few values Salus shows. A missing field gives no value, never zero.

use crate::endpoint::Endpoint;
use serde_json::Value;

#[derive(Debug, PartialEq)]
pub struct Reading {
    pub day: String,
    pub metric: &'static str,
    pub value: f64,
    pub unit: &'static str,
}

#[derive(Debug, Default, PartialEq)]
pub struct Series {
    pub day: String,
    /// Milliseconds since 1970 and beats per minute. Gaps are left out.
    pub points: Vec<(i64, u8)>,
}

/// JSON pointer, metric and unit.
type Field = (&'static str, &'static str, &'static str);

fn fields(e: Endpoint) -> &'static [Field] {
    match e {
        Endpoint::DailySummary => &[
            ("/heartRate/restingValue", "resting_heart_rate", "bpm"),
            ("/heartRate/minValue", "lowest_heart_rate", "bpm"),
            ("/heartRate/maxValue", "highest_heart_rate", "bpm"),
        ],
        Endpoint::Sleep => &[
            ("/sleepTimeSeconds", "sleep", "s"),
            ("/deepSleepSeconds", "deep_sleep", "s"),
            ("/avgHeartRate", "sleep_heart_rate", "bpm"),
        ],
        Endpoint::Hrv => &[
            ("/lastNightAvg", "overnight_hrv", "ms"),
            ("/weeklyAvg", "weekly_hrv", "ms"),
        ],
        Endpoint::HeartRate => &[],
    }
}

pub fn readings(e: Endpoint, body: &Value) -> Vec<Reading> {
    let mut out = Vec::new();
    visit_days(body, &mut |day, record| {
        for &(pointer, metric, unit) in fields(e) {
            if let Some(value) = record.pointer(pointer).and_then(Value::as_f64) {
                out.push(Reading {
                    day: day.into(),
                    metric,
                    value,
                    unit,
                });
            }
        }
    });
    out
}

/// Finds the records that carry a date, whatever list or wrapper holds them.
fn visit_days(v: &Value, f: &mut impl FnMut(&str, &Value)) {
    match v {
        Value::Array(items) => items.iter().for_each(|i| visit_days(i, f)),
        Value::Object(map) => match map.get("calendarDate").and_then(Value::as_str) {
            Some(day) => f(day, v),
            None => map.values().for_each(|i| visit_days(i, f)),
        },
        _ => {}
    }
}

pub fn heart_rate(body: &Value) -> Option<Series> {
    let day = body.get("calendarDate")?.as_str()?.to_owned();
    let column = |key: &str| {
        body.get("heartRateValueDescriptors")?
            .as_array()?
            .iter()
            .find(|d| d.get("key").and_then(Value::as_str) == Some(key))?
            .get("index")?
            .as_u64()
            .map(|i| i as usize)
    };
    let (at, bpm) = (column("timestamp")?, column("heartrate")?);
    let points = body
        .get("heartRateValues")?
        .as_array()?
        .iter()
        .filter_map(|row| {
            let bpm = u8::try_from(row.get(bpm)?.as_u64()?)
                .ok()
                .filter(|&b| b > 0)?;
            Some((row.get(at)?.as_i64()?, bpm))
        })
        .collect();
    Some(Series { day, points })
}

/// Lists the field names in an answer without any of its values.
///
/// Names that do not look like field names could be data, so they are masked.
pub fn field_names(v: &Value) -> std::collections::BTreeSet<String> {
    fn walk(v: &Value, at: &str, out: &mut std::collections::BTreeSet<String>) {
        match v {
            Value::Object(map) => {
                for (k, v) in map {
                    let plain = k.len() <= 60
                        && k.starts_with(|c: char| c.is_ascii_alphabetic())
                        && k.chars().all(|c| c.is_ascii_alphabetic() || c == '_');
                    let k = if plain { k } else { "(masked)" };
                    walk(v, &format!("{at}.{k}"), out);
                }
            }
            Value::Array(items) => items.iter().for_each(|i| walk(i, &format!("{at}[]"), out)),
            Value::Null => drop(out.insert(format!("{at}: empty"))),
            Value::Bool(_) => drop(out.insert(format!("{at}: yes/no"))),
            Value::Number(_) => drop(out.insert(format!("{at}: number"))),
            Value::String(_) => drop(out.insert(format!("{at}: text"))),
        }
    }
    let mut out = Default::default();
    walk(v, "", &mut out);
    out
}
