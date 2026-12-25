//! Reads Garmin's JSON: the answers of the Personal API and the files of the
//! account export, which name most things alike. A value that is missing, or that
//! cannot be true, stays missing. Nothing becomes zero.

use salus_link::Kind;
use serde_json::Value;
use std::collections::BTreeMap;
use time::{format_description::well_known::Iso8601, Date, OffsetDateTime};

/// Raise it when the rules change, so that the export is read again.
pub const RULES: i64 = 1;

struct Rule {
    metric: &'static str,
    kind: Kind,
    /// The first of these places that holds a number counts. The API's name comes
    /// first, then that of the export.
    places: &'static [&'static str],
    /// Garmin's unit times this is the unit of Salus.
    times: f64,
    /// What can be true, in the unit of Salus.
    from: f64,
    to: f64,
}

const fn rule(
    metric: &'static str,
    kind: Kind,
    places: &'static [&'static str],
    times: f64,
    from: f64,
    to: f64,
) -> Rule {
    Rule {
        metric,
        kind,
        places,
        times,
        from,
        to,
    }
}

const HOURS: f64 = 1.0 / 3600.0;

/// Units: beats and breaths per minute, ms, percent, hours, minutes, km, kg.
#[rustfmt::skip]
const RULES_BY_FIELD: &[Rule] = &[
    rule("resting_heart", Kind::Daily, &["/heartRate/restingValue", "/restingHeartRate", "/currentDayRestingHeartRate"], 1.0, 20.0, 200.0),
    rule("lowest_heart", Kind::Daily, &["/heartRate/minValue", "/minHeartRate"], 1.0, 20.0, 250.0),
    rule("highest_heart", Kind::Daily, &["/heartRate/maxValue", "/maxHeartRate"], 1.0, 20.0, 250.0),
    rule("steps", Kind::Daily, &["/movement/steps/value", "/totalSteps"], 1.0, 1.0, 200_000.0),
    rule("distance", Kind::Daily, &["/movement/steps/distanceInMeters", "/totalDistanceMeters"], 0.001, 0.001, 300.0),
    rule("moderate_minutes", Kind::Daily, &["/intensityMinutes/moderate", "/moderateIntensityMinutes"], 1.0, 0.0, 1440.0),
    rule("vigorous_minutes", Kind::Daily, &["/intensityMinutes/vigorous", "/vigorousIntensityMinutes"], 1.0, 0.0, 1440.0),
    rule("stress", Kind::Daily, &["/stress/avgLevel", "/averageStressLevel"], 1.0, 0.0, 100.0),
    rule("battery_high", Kind::Daily, &["/bodyBattery/maxValue"], 1.0, 0.0, 100.0),
    rule("battery_low", Kind::Daily, &["/bodyBattery/minValue"], 1.0, 0.0, 100.0),
    rule("sleep_score", Kind::Sleep, &["/sleepScores/overall/value", "/sleepScores/overallScore"], 1.0, 1.0, 100.0),
    rule("sleep_heart", Kind::Sleep, &["/avgHeartRate"], 1.0, 20.0, 200.0),
    rule("sleep_breathing", Kind::Sleep, &["/averageRespirationValue", "/averageRespiration"], 1.0, 3.0, 60.0),
    rule("sleep_oxygen", Kind::Sleep, &["/averageSpO2Value", "/spo2SleepSummary/averageSPO2"], 1.0, 50.0, 100.0),
    rule("nap", Kind::Sleep, &["/napTimeSeconds"], HOURS, 0.01, 24.0),
    rule("hrv", Kind::Hrv, &["/lastNightAvg"], 1.0, 1.0, 400.0),
    rule("weight", Kind::Weight, &["/latestWeight/weight", "/weight/weight"], 0.001, 20.0, 400.0),
    rule("body_fat", Kind::Weight, &["/latestWeight/bodyFat", "/bodyFat"], 1.0, 2.0, 80.0),
    rule("vo2max", Kind::Vo2max, &["/vo2MaxPreciseValue", "/vo2MaxValue"], 1.0, 10.0, 100.0),
];

/// Measurements that no simple rule above finds.
#[cfg(test)]
const OTHERS: [&str; 7] = [
    "sleep",
    "deep_sleep",
    "light_sleep",
    "rem_sleep",
    "awake",
    "bedtime",
    "wake_time",
];

#[cfg(test)]
pub fn names() -> Vec<&'static str> {
    let simple = RULES_BY_FIELD.iter().map(|r| r.metric);
    simple.chain(OTHERS).collect()
}

#[derive(Debug, PartialEq)]
pub struct Session {
    pub number: i64,
    pub day: String,
    pub time: String,
    pub what: String,
    pub seconds: Option<f64>,
    pub metres: Option<f64>,
    pub heart_avg: Option<f64>,
    pub heart_max: Option<f64>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub values: BTreeMap<(&'static str, String), f64>,
    pub sessions: Vec<Session>,
    /// Numbers that cannot be true, such as a pulse of 700.
    pub odd: usize,
}

impl Found {
    fn put(&mut self, metric: &'static str, day: &str, value: f64, from: f64, to: f64) {
        if (from..=to).contains(&value) {
            // A thousandth is finer than anything that Garmin measures.
            let value = (value * 1000.0).round() / 1000.0;
            self.values.insert((metric, day.into()), value);
        } else if value > 0.0 {
            // Garmin says "not measured" with zero or less.
            self.odd += 1;
        }
    }
}

/// Dates come as `2026-11-19`, with a time behind it, or as milliseconds.
fn day_of(v: &Value) -> Option<String> {
    let date = match v {
        Value::String(s) => Date::parse(s.get(..10)?, &Iso8601::DATE).ok()?,
        Value::Number(_) => moment(v)?.date(),
        _ => return None,
    };
    (1990..2100)
        .contains(&date.year())
        .then(|| date.to_string())
}

/// `2026-11-19T22:30:00.0`, `2026-11-19 22:30:00` or milliseconds since 1970.
fn moment(v: &Value) -> Option<OffsetDateTime> {
    if let Some(ms) = v.as_f64() {
        return OffsetDateTime::from_unix_timestamp((ms / 1000.0) as i64).ok();
    }
    let text = v.as_str()?.get(..19)?.replace(' ', "T");
    time::PrimitiveDateTime::parse(&text, &Iso8601::DATE_TIME)
        .ok()
        .map(|t| t.assume_utc())
}

/// Calls `f` with every record that carries a date, whatever wraps it.
fn each_day(v: &Value, f: &mut impl FnMut(String, &Value)) {
    match v {
        Value::Array(all) => all.iter().for_each(|i| each_day(i, f)),
        Value::Object(map) => {
            let date = ["calendarDate", "summaryDate"]
                .iter()
                .find_map(|k| map.get(*k))
                .or_else(|| v.pointer("/metaData/calendarDate"))
                .and_then(day_of);
            match date {
                Some(day) => f(day, v),
                None => map.values().for_each(|i| each_day(i, f)),
            }
        }
        _ => {}
    }
}

fn number(v: &Value, places: &[&str]) -> Option<f64> {
    places.iter().find_map(|p| v.pointer(p)?.as_f64())
}

pub fn read(kind: Kind, v: &Value) -> Found {
    let mut found = Found::default();
    if kind == Kind::Exercise {
        each_session(v, &mut |s| found.sessions.extend(session(s)));
        return found;
    }
    // Hours of sleep that are known for a night so far.
    let mut nights = BTreeMap::<String, f64>::new();
    each_day(v, &mut |day, record| {
        // Another sport has another VO2 max. Running and walking are the usual one.
        let sport = record.get("sport").and_then(Value::as_str);
        if kind == Kind::Vo2max && sport.is_some_and(|s| s.eq_ignore_ascii_case("cycling")) {
            return;
        }
        if kind == Kind::Sleep {
            // A night can come twice. The longer record is the more complete one.
            let asleep = asleep(record);
            let before = nights.get(&day).copied();
            if asleep.is_none() || before.is_some_and(|b| Some(b) >= asleep) {
                return;
            }
            if before.is_some() {
                found.values.retain(|(_, d), _| *d != day);
            }
            nights.insert(day.clone(), asleep.unwrap_or_default());
            sleep(record, &day, &mut found);
        }
        for r in RULES_BY_FIELD.iter().filter(|r| r.kind == kind) {
            if let Some(n) = number(record, r.places) {
                found.put(r.metric, &day, n * r.times, r.from, r.to);
            }
        }
        match kind {
            Kind::Daily => lists_of_export(record, &day, &mut found),
            Kind::Hrv => {
                // The export keeps it in a list of health measurements.
                for m in list(record, "/metrics") {
                    if m["type"] == "HRV" {
                        if let Some(n) = m["value"].as_f64() {
                            found.put("hrv", &day, n, 1.0, 400.0);
                        }
                    }
                }
            }
            _ => {}
        }
    });
    if kind == Kind::Daily {
        not_worn(&mut found);
    }
    found
}

fn list<'a>(v: &'a Value, place: &str) -> &'a [Value] {
    v.pointer(place)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn lists_of_export(record: &Value, day: &str, found: &mut Found) {
    for s in list(record, "/allDayStress/aggregatorList") {
        if let ("TOTAL", Some(n)) = (
            s["type"].as_str().unwrap_or_default(),
            s["averageStressLevel"].as_f64(),
        ) {
            found.put("stress", day, n, 0.0, 100.0);
        }
    }
    for s in list(record, "/bodyBattery/bodyBatteryStatList") {
        let metric = match s["bodyBatteryStatType"].as_str() {
            Some("HIGHEST") => "battery_high",
            Some("LOWEST") => "battery_low",
            _ => continue,
        };
        if let Some(n) = s["statsValue"].as_f64() {
            found.put(metric, day, n, 0.0, 100.0);
        }
    }
}

/// Garmin fills the minutes of a day without the watch with zeros. Without a
/// pulse, a zero says nothing.
fn not_worn(found: &mut Found) {
    let pulse = |day: &str| {
        ["resting_heart", "lowest_heart", "highest_heart"]
            .iter()
            .any(|m| found.values.contains_key(&(*m, day.into())))
    };
    let empty: Vec<_> = found
        .values
        .iter()
        .filter(|((metric, day), value)| {
            **value == 0.0 && metric.ends_with("_minutes") && !pulse(day)
        })
        .map(|(k, _)| k.clone())
        .collect();
    for key in empty {
        found.values.remove(&key);
    }
}

const STAGES: [(&str, &str); 3] = [
    ("deep_sleep", "/deepSleepSeconds"),
    ("light_sleep", "/lightSleepSeconds"),
    ("rem_sleep", "/remSleepSeconds"),
];

/// Hours asleep. The export gives only the stages, which add up to it.
fn asleep(record: &Value) -> Option<f64> {
    let whole = number(record, &["/sleepTimeSeconds"]);
    let stages = || {
        let parts = STAGES
            .iter()
            .filter_map(|(_, place)| number(record, &[place]));
        parts.reduce(|a, b| a + b)
    };
    whole
        .or_else(stages)
        .filter(|s| *s > 0.0)
        .map(|s| s * HOURS)
}

fn sleep(record: &Value, day: &str, found: &mut Found) {
    if let Some(hours) = asleep(record) {
        found.put("sleep", day, hours, 0.01, 24.0);
    }
    for (metric, place) in STAGES {
        // Watches without REM report it as zero or not at all.
        if let Some(n) = number(record, &[place]) {
            found.put(metric, day, n * HOURS, 0.001, 24.0);
        }
    }
    if let Some(n) = number(record, &["/awakeSleepSeconds"]) {
        found.put("awake", day, n * HOURS, 0.0, 24.0);
    }
    // Hours from the midnight at which the day begins: -1.5 is half past ten in the
    // evening before. The export has world time only, which is not enough.
    let Ok(midnight) = Date::parse(day, &Iso8601::DATE) else {
        return;
    };
    let midnight = midnight.midnight().assume_utc();
    for (metric, key, from, to) in [
        ("bedtime", "sleepStartTimestampLocal", -14.0, 20.0),
        ("wake_time", "sleepEndTimestampLocal", -8.0, 26.0),
    ] {
        if let Some(at) = record.get(key).and_then(moment) {
            let hours = (at - midnight).as_seconds_f64() * HOURS;
            if (from..=to).contains(&hours) {
                let hours = (hours * 1000.0).round() / 1000.0;
                found.values.insert((metric, day.into()), hours);
            } else {
                found.odd += 1;
            }
        }
    }
}

fn each_session(v: &Value, f: &mut impl FnMut(&Value)) {
    match v {
        Value::Array(all) => all.iter().for_each(|i| each_session(i, f)),
        Value::Object(map) if map.contains_key("activityId") => f(v),
        Value::Object(map) => map.values().for_each(|i| each_session(i, f)),
        _ => {}
    }
}

fn session(v: &Value) -> Option<Session> {
    let starts = &v["startTimeLocal"];
    let at = moment(starts)?;
    // The export counts in milliseconds and centimetres, the API in seconds and
    // metres. The export also gives the start as a number.
    let (time, way) = if starts.is_number() {
        (0.001, 0.01)
    } else {
        (1.0, 1.0)
    };
    let what = v["activityType"]
        .as_str()
        .or_else(|| v["activityType"]["typeKey"].as_str())
        .unwrap_or("other");
    let what = what
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(60)
        .collect::<String>()
        .to_lowercase();
    let some = |places: &[&str], times: f64, most: f64| {
        number(v, places)
            .map(|n| n * times)
            .filter(|n| *n > 0.0 && *n <= most)
    };
    Some(Session {
        number: v["activityId"]
            .as_i64()
            .or_else(|| v["activityId"].as_f64().map(|n| n as i64))?,
        day: Some(at.date())
            .filter(|d| (1990..2100).contains(&d.year()))?
            .to_string(),
        time: format!("{:02}:{:02}", at.hour(), at.minute()),
        what,
        seconds: some(&["/duration"], time, 14.0 * 86_400.0),
        metres: some(&["/distance"], way, 5_000_000.0),
        heart_avg: some(&["/averageHR", "/avgHr"], 1.0, 250.0),
        heart_max: some(&["/maxHR", "/maxHr"], 1.0, 250.0),
    })
}

/// Removes what says where the person was, and who they are. Garmin names a
/// session after its town, so names of sessions go too.
pub fn without_places(v: &mut Value) {
    match v {
        Value::Array(all) => all.iter_mut().for_each(without_places),
        Value::Object(map) => {
            map.retain(|key, _| {
                let key = key.to_lowercase();
                !([
                    "latitude",
                    "longitude",
                    "polyline",
                    "location",
                    "displayname",
                    "fullname",
                    "profileimage",
                    "profilepk",
                    "profileid",
                    "ownerid",
                    "userid",
                    "email",
                    "geo",
                    "notes",
                    "description",
                ]
                .iter()
                .any(|w| key.contains(w))
                    || ["name", "activityname", "lat", "lon", "lng"].contains(&key.as_str()))
            });
            map.values_mut().for_each(without_places);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn value(found: &Found, metric: &'static str) -> Option<f64> {
        found
            .values
            .get(&(metric, "2026-11-19".to_string()))
            .copied()
    }

    #[test]
    fn reads_the_same_day_from_both_sources() {
        let api = json!({ "data": [{
            "calendarDate": "2026-11-19",
            "movement": { "steps": { "value": 9120, "distanceInMeters": 7140.0 } },
            "intensityMinutes": { "moderate": 20, "vigorous": 0 },
            "heartRate": { "minValue": 46, "maxValue": 142, "restingValue": 53 },
            "stress": { "avgLevel": 27 },
            "bodyBattery": { "minValue": 25, "maxValue": 86 }
        }] });
        let export = json!([{
            "calendarDate": "2026-11-19",
            "totalSteps": 9120, "totalDistanceMeters": 7140,
            "moderateIntensityMinutes": 20, "vigorousIntensityMinutes": 0,
            "minHeartRate": 46, "maxHeartRate": 142, "restingHeartRate": 53,
            "allDayStress": { "aggregatorList": [
                { "type": "AWAKE", "averageStressLevel": 33 },
                { "type": "TOTAL", "averageStressLevel": 27 }
            ] },
            "bodyBattery": { "bodyBatteryStatList": [
                { "bodyBatteryStatType": "HIGHEST", "statsValue": 86 },
                { "bodyBatteryStatType": "LOWEST", "statsValue": 25 },
                { "bodyBatteryStatType": "ENDOFDAY", "statsValue": 31 }
            ] }
        }]);
        let (api, export) = (read(Kind::Daily, &api), read(Kind::Daily, &export));
        assert_eq!(api, export);
        assert_eq!(api.values.len(), 10);
        assert_eq!(value(&api, "vigorous_minutes"), Some(0.0));
    }

    #[test]
    fn a_day_without_the_watch_stays_empty() {
        let found = read(
            Kind::Daily,
            &json!([{
                "calendarDate": "2026-11-19", "totalSteps": 0, "restingHeartRate": 0,
                "moderateIntensityMinutes": 0, "vigorousIntensityMinutes": 0,
                "maxHeartRate": null, "averageStressLevel": -1
            }]),
        );
        assert_eq!(found, Found::default());
        let found = read(
            Kind::Daily,
            &json!([{ "calendarDate": "2026-11-19", "restingHeartRate": 700 }]),
        );
        assert_eq!((found.values.len(), found.odd), (0, 1));
    }

    #[test]
    fn reads_a_night() {
        let night = json!([
            { "calendarDate": "2026-11-19", "deepSleepSeconds": 600, "lightSleepSeconds": 600 },
            {
                "calendarDate": "2026-11-19", "sleepTimeSeconds": 25200,
                "deepSleepSeconds": 5400, "lightSleepSeconds": 13800, "remSleepSeconds": 6000,
                "awakeSleepSeconds": 900, "napTimeSeconds": 0,
                // 22:30 on the 18th and 05:45 on the 19th, local time.
                "sleepStartTimestampLocal": 1_795_041_000_000_i64,
                "sleepEndTimestampLocal": 1_795_067_100_000_i64,
                "sleepScores": { "overall": { "value": 74 } }, "averageRespirationValue": 14.0
            },
            { "calendarDate": "2026-11-20" }
        ]);
        let found = read(Kind::Sleep, &night);
        assert_eq!(value(&found, "sleep"), Some(7.0));
        assert_eq!(value(&found, "awake"), Some(0.25));
        assert_eq!(value(&found, "nap"), None);
        assert_eq!(value(&found, "bedtime"), Some(-1.5));
        assert_eq!(value(&found, "wake_time"), Some(5.75));
        assert!(found.values.keys().all(|(_, d)| d == "2026-11-19"));

        let export = json!([{
            "calendarDate": "2026-11-19", "sleepStartTimestampGMT": "2026-11-19T03:30:00.0",
            "deepSleepSeconds": 5400, "lightSleepSeconds": 13800, "remSleepSeconds": 6000,
            "sleepScores": { "overallScore": 74 }
        }]);
        let found = read(Kind::Sleep, &export);
        assert_eq!(value(&found, "sleep"), Some(7.0));
        assert_eq!(value(&found, "sleep_score"), Some(74.0));
        assert_eq!(
            value(&found, "bedtime"),
            None,
            "world time is not local time"
        );
    }

    #[test]
    fn reads_the_other_kinds() {
        let hrv = json!({ "hrvSummaries": [{ "calendarDate": "2026-11-19", "lastNightAvg": 45 }] });
        assert_eq!(value(&read(Kind::Hrv, &hrv), "hrv"), Some(45.0));
        let hrv = json!([{ "calendarDate": "2026-11-19", "metrics": [{ "type": "HR", "value": 52 }, { "type": "HRV", "value": 45.0 }] }]);
        assert_eq!(value(&read(Kind::Hrv, &hrv), "hrv"), Some(45.0));
        let weight = json!({ "dailyWeightSummaries": [{ "summaryDate": "2026-11-19", "latestWeight": { "calendarDate": "2026-11-19", "weight": 72500.0, "bodyFat": null } }], "totalAverage": { "weight": 9.0 } });
        let found = read(Kind::Weight, &weight);
        assert_eq!(
            (value(&found, "weight"), found.values.len()),
            (Some(72.5), 1)
        );
        let weight = json!([{ "metaData": { "calendarDate": "2026-11-19T06:46:25.0" }, "weight": { "weight": 72500.0 } }]);
        assert_eq!(value(&read(Kind::Weight, &weight), "weight"), Some(72.5));
        let fit = json!([{ "generic": { "calendarDate": "2026-11-19", "vo2MaxPreciseValue": 44.6, "vo2MaxValue": 45.0 }, "cycling": null }]);
        assert_eq!(value(&read(Kind::Vo2max, &fit), "vo2max"), Some(44.6));
        let fit = json!([
            { "calendarDate": "2026-11-19", "sport": "RUNNING", "vo2MaxValue": 45.0 },
            { "calendarDate": "2026-11-19", "sport": "CYCLING", "vo2MaxValue": 39.0 }
        ]);
        assert_eq!(value(&read(Kind::Vo2max, &fit), "vo2max"), Some(45.0));
    }

    #[test]
    fn reads_sessions_alike_and_forgets_where_they_were() {
        let mut api = json!([[{
            "activityId": 77, "activityName": "Exampletown Running", "ownerFullName": "Robin Vale",
            "startTimeLocal": "2026-11-19 07:15:02", "activityType": { "typeKey": "running" },
            "distance": 8012.0, "duration": 2701.0, "averageHR": 148.0, "maxHR": 171.0,
            "startLatitude": 12.34, "endLongitude": 56.78, "geoPolylineDTO": { "polyline": "abc" }
        }]]);
        let mut export = json!([{ "summarizedActivitiesExport": [{
            "activityId": 77, "name": "Exampletown Running", "activityType": "running",
            "startTimeLocal": 1_795_072_502_000.0, "distance": 801_200.0, "duration": 2_701_000.0,
            "avgHr": 148.0, "maxHr": 171.0, "startLatitude": 12.34, "locationName": "Exampletown"
        }] }]);
        for v in [&mut api, &mut export] {
            without_places(v);
            let text = v.to_string();
            assert!(
                !text.contains("Exampletown") && !text.contains("12.34"),
                "{text}"
            );
            assert!(!text.contains("Vale") && !text.contains("abc"), "{text}");
        }
        let (a, b) = (read(Kind::Exercise, &api), read(Kind::Exercise, &export));
        assert_eq!(a, b);
        assert_eq!(a.sessions[0].time, "07:15");
        assert_eq!(a.sessions[0].metres, Some(8012.0));
    }

    #[test]
    fn odd_shapes_do_no_harm() {
        for v in [
            json!(null),
            json!([[], {}, 7, "x"]),
            json!({ "calendarDate": "soon", "restingHeartRate": 50 }),
            json!({ "calendarDate": "2026-11-1é", "restingHeartRate": 50 }),
            json!({ "calendarDate": 1e300, "restingHeartRate": 50 }),
            json!({ "activityId": 1, "startTimeLocal": "é".repeat(12) }),
        ] {
            for kind in Kind::ALL {
                assert_eq!(read(kind, &v), Found::default(), "{v}");
            }
        }
    }
}
