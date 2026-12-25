//! A made-up Garmin. It invents the days of one person who does not exist, and
//! gives them out as Garmin does: through a server for the connector, and as the
//! export of an account.

use salus_garmin::Clock;
use serde_json::{json, Value};
use std::{
    io::{Cursor, Write},
    ops::RangeInclusive,
    sync::{Arc, Mutex},
    time::Duration as Wait,
};
use time::{format_description::well_known::Iso8601, macros::date, Date, Duration};
use tiny_http::{Header, Response};
use zip::{write::SimpleFileOptions, DateTime, ZipWriter};

pub const KEY: &str = "made-up-garmin-key-7f3a";

pub fn day(text: &str) -> Option<Date> {
    Date::parse(text, &Iso8601::DATE).ok()
}

/// Always the same number between -1 and 1 for the same day.
fn chance(day: Date, salt: u64) -> f64 {
    let mut n = (day.to_julian_day() as u64) << 8 ^ salt;
    for _ in 0..3 {
        n = (n ^ n >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    (n >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

/// The watch lay in a drawer for some days, and was forgotten on others.
fn worn(day: Date) -> bool {
    !(date!(2026 - 08 - 03)..=date!(2026 - 08 - 11)).contains(&day) && chance(day, 1) > -0.94
}

/// Slow changes over the year, the same for all measurements.
fn season(day: Date) -> f64 {
    (f64::from(day.ordinal()) / 365.0 * std::f64::consts::TAU).sin()
}

struct Day {
    date: Date,
    pulse: f64,
    steps: f64,
    stress: f64,
    battery: f64,
    vigorous: f64,
    moderate: f64,
    /// Seconds.
    deep: f64,
    light: f64,
    rem: f64,
    awake: f64,
    /// Seconds from midnight, usually before it.
    asleep_at: f64,
    hrv: f64,
    score: f64,
}

impl Day {
    fn new(date: Date) -> Self {
        let c = |salt| chance(date, salt);
        let (tired, season) = (c(2), season(date));
        let minutes = |n: f64| (n.round() * 60.0).max(0.0);
        Day {
            date,
            pulse: (56.0 + 2.5 * season + 2.0 * tired + c(3)).round(),
            steps: (7600.0 - 900.0 * season + 3400.0 * c(4)).round(),
            stress: (31.0 + 4.0 * season + 8.0 * tired).round(),
            battery: (82.0 - 9.0 * tired + 6.0 * c(5)).round().min(100.0),
            vigorous: if exercise(date) {
                (28.0 + 12.0 * c(6)).round()
            } else {
                0.0
            },
            moderate: (18.0 + 14.0 * c(7)).round(),
            deep: minutes(68.0 + 22.0 * c(8)),
            light: minutes(245.0 + 45.0 * c(9)),
            rem: minutes(92.0 + 28.0 * c(10)),
            awake: minutes(24.0 + 20.0 * c(11)),
            asleep_at: ((-68.0 + 45.0 * c(12)).round()) * 60.0,
            hrv: (44.0 - 4.0 * season - 6.0 * tired + 3.0 * c(13)).round(),
            score: (76.0 + 10.0 * c(14)).round(),
        }
    }

    fn sleep(&self) -> f64 {
        self.deep + self.light + self.rem
    }
}

fn exercise(day: Date) -> bool {
    chance(day, 20) > 0.25
}

fn weighed(day: Date) -> bool {
    chance(day, 21) > 0.35
}

fn weight(day: Date) -> f64 {
    ((74.0 + 1.1 * season(day) + 0.5 * chance(day, 22)) * 10.0).round() * 100.0
}

/// Every sixth day or so, a new estimate.
fn fitness(day: Date) -> Option<f64> {
    (chance(day, 23) > 0.7).then(|| ((43.5 - 1.2 * season(day)) * 10.0).round() / 10.0)
}

fn days(range: &RangeInclusive<Date>) -> impl Iterator<Item = Date> {
    let (from, count) = (*range.start(), (*range.end() - *range.start()).whole_days());
    (0..=count).map(move |n| from + Duration::days(n))
}

fn ms(date: Date, seconds: f64) -> i64 {
    date.midnight().assume_utc().unix_timestamp() * 1000 + (seconds * 1000.0) as i64
}

fn what(day: Date) -> (&'static str, f64, f64) {
    let long = 1800.0 + 900.0 * (1.0 + chance(day, 30));
    match (chance(day, 31) * 3.0).abs() as u8 {
        0 => ("running", long, 2.8),
        1 => ("walking", long * 1.4, 1.4),
        _ => ("cycling", long * 1.6, 6.1),
    }
}

// ---------- the export of an account ----------

fn put(zip: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, last: Date, content: &[u8]) {
    let at = DateTime::from_date_and_time(
        last.year() as u16,
        last.month().into(),
        last.day(),
        23,
        10,
        0,
    );
    let how = SimpleFileOptions::default().last_modified_time(at.unwrap());
    zip.start_file(name, how).unwrap();
    zip.write_all(content).unwrap();
}

pub fn export(range: RangeInclusive<Date>) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let last = *range.end();
    let mut from = *range.start();
    while from <= last {
        // Garmin writes about a hundred days into one file.
        let part = from..=(from + Duration::days(99)).min(last);
        let (a, b) = (from, *part.end());
        let of = |one: &dyn Fn(Date) -> Option<Value>| -> Vec<u8> {
            let all: Vec<Value> = days(&part).filter_map(one).collect();
            serde_json::to_vec(&all).unwrap()
        };
        let wellness = "DI_CONNECT/DI-Connect-Wellness";
        let files: [(String, Vec<u8>); 5] = [
            (
                format!("DI_CONNECT/DI-Connect-Aggregator/UDSFile_{a}_{b}.json"),
                of(&|d| Some(daily_export(d))),
            ),
            (
                format!("{wellness}/{a}_{b}_1234567_sleepData.json"),
                of(&|d| worn(d).then(|| sleep_export(d))),
            ),
            (
                format!("{wellness}/{a}_{b}_1234567_healthStatusData.json"),
                of(&|d| {
                    worn(d).then(|| {
                        json!({ "calendarDate": d.to_string(), "metrics": [
                        { "type": "HR", "value": 52.0, "status": "IN_RANGE" },
                        { "type": "HRV", "value": Day::new(d).hrv, "status": "IN_RANGE" }
                    ] })
                    })
                }),
            ),
            (
                format!("{wellness}/{a}_{b}_1234567_userBioMetrics.json"),
                of(&|d| {
                    weighed(d).then(|| json!({
                        "metaData": { "calendarDate": format!("{d}T06:46:25.0"), "sequence": 1 },
                        "weight": { "weight": weight(d), "sourceType": "INDEX_SCALE" }
                    }))
                }),
            ),
            (
                format!("DI_CONNECT/DI-Connect-Metrics/MetricsMaxMetData_{a}_{b}_1234567.json"),
                of(&|d| {
                    fitness(d).map(|v| {
                        json!({
                            "calendarDate": d.to_string(), "sport": "RUNNING", "vo2MaxValue": v
                        })
                    })
                }),
            ),
        ];
        for (name, content) in files {
            put(&mut zip, &name, last, &content);
        }
        from = b + Duration::days(1);
    }
    let sessions: Vec<Value> = days(&range)
        .filter(|d| exercise(*d) && worn(*d))
        .map(|d| {
            let (kind, seconds, speed) = what(d);
            json!({
                "activityId": number(d), "name": format!("Exampletown {kind}"), "activityType": kind,
                "startTimeLocal": ms(d, 7.25 * 3600.0), "duration": seconds * 1000.0,
                "distance": seconds * speed * 100.0, "avgHr": 131.0, "maxHr": 158.0,
                "startLatitude": 12.3456, "startLongitude": 65.4321, "locationName": "Exampletown"
            })
        })
        .collect();
    let sessions = json!([{ "summarizedActivitiesExport": sessions }]);
    let fitness = "DI_CONNECT/DI-Connect-Fitness";
    put(
        &mut zip,
        &format!("{fitness}/robin.vale@example.org_0_summarizedActivities.json"),
        last,
        &serde_json::to_vec(&sessions).unwrap(),
    );
    for (name, content) in [
        (
            "DI_CONNECT/DI-Connect-Uploaded-Files/UploadedFiles_0-_Part1.zip",
            "PK",
        ),
        (
            "DI_CONNECT/DI-Connect-User/user_profile.json",
            "{\"firstName\":\"Robin\"}",
        ),
        ("customer_data/customer.json", "{}"),
    ] {
        put(&mut zip, name, last, content.as_bytes());
    }
    zip.finish().unwrap().into_inner()
}

fn number(day: Date) -> i64 {
    20_000_000_000 + i64::from(day.to_julian_day())
}

fn daily_export(date: Date) -> Value {
    if !worn(date) {
        return json!({
            "calendarDate": date.to_string(), "totalSteps": 0, "moderateIntensityMinutes": 0,
            "vigorousIntensityMinutes": 0, "totalDistanceMeters": 0
        });
    }
    let d = Day::new(date);
    json!({
        "calendarDate": date.to_string(),
        "totalSteps": d.steps, "totalDistanceMeters": (d.steps * 0.76).round(),
        "moderateIntensityMinutes": d.moderate, "vigorousIntensityMinutes": d.vigorous,
        "restingHeartRate": d.pulse, "currentDayRestingHeartRate": d.pulse,
        "minHeartRate": d.pulse - 6.0, "maxHeartRate": 118.0 + d.vigorous,
        "allDayStress": { "aggregatorList": [
            { "type": "AWAKE", "averageStressLevel": d.stress + 6.0 },
            { "type": "TOTAL", "averageStressLevel": d.stress }
        ] },
        "bodyBattery": { "bodyBatteryStatList": [
            { "bodyBatteryStatType": "HIGHEST", "statsValue": d.battery },
            { "bodyBatteryStatType": "LOWEST", "statsValue": d.battery - 58.0 }
        ] }
    })
}

fn sleep_export(date: Date) -> Value {
    let d = Day::new(date);
    json!({
        "calendarDate": date.to_string(),
        "sleepStartTimestampGMT": format!("{date}T03:11:00.0"), "sleepWindowConfirmationType": "ENHANCED_CONFIRMED_FINAL",
        "deepSleepSeconds": d.deep, "lightSleepSeconds": d.light, "remSleepSeconds": d.rem,
        "awakeSleepSeconds": d.awake, "averageRespiration": 14.0,
        "sleepScores": { "overallScore": d.score },
        "spo2SleepSummary": { "averageSPO2": 95.0 }
    })
}

// ---------- the server ----------

/// Tests do not wait between requests.
pub struct NoWaiting;

impl Clock for NoWaiting {
    fn now(&self) -> u64 {
        salus_garmin::SystemClock.now()
    }
    fn sleep(&self, _: Wait) {}
}

#[derive(Default)]
pub struct State {
    /// Every address that was asked for.
    pub log: Vec<String>,
    pub key_ended: bool,
    /// Answers with this status from the moment on when so many requests are done.
    pub fail_after: Option<(usize, u16)>,
    /// Garmin does not give this, by a part of the address.
    pub refuse: Option<&'static str>,
    /// The night of this day is counted again, half an hour shorter.
    pub revised: Option<Date>,
}

pub struct Server {
    pub port: u16,
    pub state: Arc<Mutex<State>>,
}

impl Server {
    pub fn start() -> Self {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let header = |name: &str| {
                    let mut all = request.headers().iter();
                    all.find(|h| h.field.to_string().eq_ignore_ascii_case(name))
                        .map(|h| h.value.to_string())
                        .unwrap_or_default()
                };
                let (status, body) = answer(
                    &mut shared.lock().unwrap(),
                    request.url(),
                    &header("Authorization"),
                );
                let kind = Header::from_bytes("Content-Type", "application/json").unwrap();
                let response = Response::from_string(body)
                    .with_status_code(status)
                    .with_header(kind);
                let _ = request.respond(response);
            }
        });
        Server { port, state }
    }

    pub fn set(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap())
    }

    /// The addresses since the last time.
    pub fn log(&self) -> Vec<String> {
        std::mem::take(&mut self.state.lock().unwrap().log)
    }
}

fn answer(state: &mut State, url: &str, auth: &str) -> (u16, String) {
    state.log.push(url.into());
    if url.ends_with("/personal-api-key/token") {
        return if !state.key_ended && auth == format!("ApiKey {KEY}") {
            (200, "made-up-token".into())
        } else {
            (401, String::new())
        };
    }
    if auth != "Bearer made-up-token" {
        return (401, String::new());
    }
    if let Some((left, status)) = &mut state.fail_after {
        if *left == 0 {
            return (*status, "private words that must not travel".into());
        }
        *left -= 1;
    }
    if state.refuse.is_some_and(|part| url.contains(part)) {
        return (403, String::new());
    }
    let asked: Vec<Date> = url.split(['/', '=', '&', '?']).filter_map(day).collect();
    let [from, to] = asked[..] else {
        return (400, String::new());
    };
    (200, data(url, from..=to, state.revised).to_string())
}

fn data(url: &str, range: RangeInclusive<Date>, revised: Option<Date>) -> Value {
    let list = |one: &dyn Fn(Date) -> Option<Value>| -> Vec<Value> {
        days(&range).filter_map(one).collect()
    };
    if url.contains("dailysummaries") {
        json!({ "data": list(&|d| Some(daily(d))) })
    } else if url.contains("sleep-service") {
        json!(list(&|d| worn(d).then(|| sleep(d, revised == Some(d)))))
    } else if url.contains("hrv-service") {
        json!({ "hrvSummaries": list(&|d| worn(d).then(|| json!({
            "calendarDate": d.to_string(), "lastNightAvg": Day::new(d).hrv, "status": "BALANCED"
        }))) })
    } else if url.contains("weight-service") {
        json!({ "dailyWeightSummaries": list(&|d| weighed(d).then(|| json!({
            "summaryDate": d.to_string(), "latestWeight": {
                "calendarDate": d.to_string(), "weight": weight(d), "bmi": null, "bodyFat": null
            }
        }))) })
    } else if url.contains("maxmet") {
        json!(list(&|d| {
            fitness(d).map(|v| json!({
            "generic": { "calendarDate": d.to_string(), "vo2MaxPreciseValue": v, "vo2MaxValue": v.round() },
            "cycling": null
        }))
        }))
    } else if url.contains("start=0&") {
        json!(list(&|d| (exercise(d) && worn(d)).then(|| session(d))))
    } else {
        json!([])
    }
}

fn daily(date: Date) -> Value {
    if !worn(date) {
        return json!({ "calendarDate": date.to_string(), "includesWellnessData": false,
            "movement": { "steps": { "value": 0 } }, "intensityMinutes": { "moderate": 0, "vigorous": 0 } });
    }
    let d = Day::new(date);
    json!({
        "calendarDate": date.to_string(), "includesWellnessData": true,
        "movement": { "steps": { "value": d.steps, "distanceInMeters": (d.steps * 0.76).round() } },
        "intensityMinutes": { "moderate": d.moderate, "vigorous": d.vigorous },
        "heartRate": { "minValue": d.pulse - 6.0, "maxValue": 118.0 + d.vigorous, "restingValue": d.pulse },
        "stress": { "avgLevel": d.stress },
        "bodyBattery": { "minValue": d.battery - 58.0, "maxValue": d.battery }
    })
}

fn sleep(date: Date, shorter: bool) -> Value {
    let mut d = Day::new(date);
    if shorter {
        d.light -= 1800.0;
    }
    json!({
        "calendarDate": d.date.to_string(), "sleepTimeSeconds": d.sleep(), "napTimeSeconds": 0,
        "deepSleepSeconds": d.deep, "lightSleepSeconds": d.light, "remSleepSeconds": d.rem,
        "awakeSleepSeconds": d.awake,
        "sleepStartTimestampLocal": ms(date, d.asleep_at),
        "sleepEndTimestampLocal": ms(date, d.asleep_at + d.sleep() + d.awake),
        "avgHeartRate": d.pulse - 2.0, "averageRespirationValue": 14.0, "averageSpO2Value": 95.0,
        "sleepScores": { "overall": { "value": d.score, "qualifierKey": "FAIR" } }
    })
}

fn session(date: Date) -> Value {
    let (kind, seconds, speed) = what(date);
    json!({
        "activityId": number(date), "activityName": format!("Exampletown {kind}"),
        "activityType": { "typeId": 1, "typeKey": kind }, "ownerFullName": "Robin Vale",
        "startTimeLocal": format!("{date} 07:15:00"), "duration": seconds, "distance": seconds * speed,
        "averageHR": 131.0, "maxHR": 158.0, "startLatitude": 12.3456, "startLongitude": 65.4321
    })
}
