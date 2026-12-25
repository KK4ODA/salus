//! Runs the connector against a made-up Garmin server on this machine.
//! Every value here is invented.

use salus_garmin::{
    client::{Client, Clock, Error},
    endpoint::Endpoint,
    extract,
    store::Store,
    sync,
};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};
use time::{macros::date, Date};
use tiny_http::{Header, Response, Server};

const KEY: &str = "made-up-key-7f3a";
const TODAY: Date = date!(2026 - 03 - 20);

#[derive(Default)]
struct State {
    log: Vec<String>,
    /// Answers to give before the normal ones: status and Retry-After.
    trouble: Vec<(u16, Option<u64>)>,
    /// Status for one path prefix, always.
    refuse: Option<(&'static str, u16)>,
    /// Stop answering normally after this many data requests.
    fail_after: Option<usize>,
    key_revoked: bool,
    redirect_to: Option<String>,
    tokens: usize,
    revised: bool,
}

struct Garmin {
    port: u16,
    state: Arc<Mutex<State>>,
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k, v).unwrap()
}

impl Garmin {
    fn start() -> Self {
        let server = Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        std::thread::spawn(move || {
            for request in server.incoming_requests() {
                let sent: HashMap<String, String> = request
                    .headers()
                    .iter()
                    .map(|h| (h.field.to_string().to_lowercase(), h.value.to_string()))
                    .collect();
                let (status, body, extra) =
                    answer(&mut shared.lock().unwrap(), request.url(), &sent);
                let mut r = Response::from_string(body).with_status_code(status);
                extra.into_iter().for_each(|h| r.add_header(h));
                let _ = request.respond(r);
            }
        });
        Garmin { port, state }
    }

    fn set(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.state.lock().unwrap())
    }

    fn data_requests(&self) -> Vec<String> {
        let s = self.state.lock().unwrap();
        s.log
            .iter()
            .filter(|u| !u.contains("personal-api-key"))
            .cloned()
            .collect()
    }
}

fn answer(s: &mut State, url: &str, sent: &HashMap<String, String>) -> (u16, String, Vec<Header>) {
    s.log.push(url.into());
    let plain = |status| (status, String::new(), vec![]);
    let auth = sent.get("authorization").cloned().unwrap_or_default();
    let accept = sent.get("accept").cloned().unwrap_or_default();
    if url.ends_with("/personal-api-key/token") {
        if s.key_revoked || auth != format!("ApiKey {KEY}") {
            return plain(401);
        }
        if accept != "*/*" {
            return plain(406);
        }
        s.tokens += 1;
        return (200, format!("made-up-token-{}", s.tokens), vec![]);
    }
    if let Some(to) = &s.redirect_to {
        return (302, String::new(), vec![header("Location", to)]);
    }
    if !s.trouble.is_empty() {
        let (status, wait) = s.trouble.remove(0);
        let extra = wait.map(|w| header("Retry-After", &w.to_string()));
        return (status, "private text".into(), extra.into_iter().collect());
    }
    if auth != format!("Bearer made-up-token-{}", s.tokens) {
        return plain(401);
    }
    if accept != "application/json" {
        return plain(406);
    }
    if let Some((prefix, status)) = s.refuse {
        if url.starts_with(prefix) {
            return plain(status);
        }
    }
    if let Some(n) = &mut s.fail_after {
        if *n == 0 {
            return plain(503);
        }
        *n -= 1;
    }
    (200, data(url, s.revised).to_string(), vec![])
}

fn data(url: &str, revised: bool) -> Value {
    let format = time::macros::format_description!("[year]-[month]-[day]");
    let dates: Vec<Date> = url
        .split(['/', '=', '&', '?'])
        .filter_map(|p| Date::parse(p, format).ok())
        .collect();
    let (from, to) = (dates[0], *dates.last().unwrap());
    if url.contains("dailyHeartRate") {
        let start = from.midnight().assume_utc().unix_timestamp() * 1000;
        let rows: Vec<Value> = (0..720)
            // The watch is off the wrist for an hour.
            .map(|i| {
                json!([
                    start + i * 120_000,
                    if (300..330).contains(&i) {
                        None
                    } else {
                        Some(60 + i % 40)
                    }
                ])
            })
            .collect();
        return json!({"calendarDate": from.to_string(), "restingHeartRate": 58,
            "heartRateValueDescriptors": [{"index":0,"key":"timestamp"},{"index":1,"key":"heartrate"}],
            "heartRateValues": rows});
    }
    let days: Vec<Date> = (0..=(to - from).whole_days())
        .map(|d| from + time::Duration::days(d))
        // The watch was not worn on 10 February.
        .filter(|d| *d != date!(2026 - 02 - 10))
        .collect();
    let list: Vec<Value> = days
        .iter()
        .map(|d| {
            let day = d.to_string();
            if url.contains("dailysummaries") {
                json!({"calendarDate": day, "heartRate": {"restingValue": 58, "minValue": 51, "maxValue": 131}})
            } else if url.contains("sleep") {
                let sleep = if revised && *d == TODAY { 25_200 } else { 27_000 };
                json!({"calendarDate": day, "sleepTimeSeconds": sleep, "deepSleepSeconds": 4_500, "avgHeartRate": null})
            } else {
                json!({"calendarDate": day, "lastNightAvg": 44, "weeklyAvg": 46, "status": "BALANCED"})
            }
        })
        .collect();
    if url.contains("hrv") {
        json!({"hrvSummaries": list})
    } else {
        json!(list)
    }
}

/// Counts waiting instead of waiting.
#[derive(Clone, Default)]
struct FakeClock {
    now: Rc<Cell<Duration>>,
    waited: Rc<Cell<Duration>>,
}

impl Clock for FakeClock {
    fn now(&self) -> Duration {
        self.now.get()
    }
    fn sleep(&self, d: Duration) {
        self.now.set(self.now.get() + d);
        self.waited.set(self.waited.get() + d);
    }
}

struct Setup {
    garmin: Garmin,
    clock: FakeClock,
    client: Client<FakeClock>,
    store: Store,
    dir: tempfile::TempDir,
}

const DB_KEY: [u8; 32] = [7; 32];

fn setup() -> Setup {
    let garmin = Garmin::start();
    let clock = FakeClock::default();
    let client = Client::for_loopback(garmin.port, KEY, clock.clone());
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("wearable.db"), &DB_KEY).unwrap();
    Setup {
        garmin,
        clock,
        client,
        store,
        dir,
    }
}

impl Setup {
    fn sync(&mut self, today: Date) -> Result<sync::Report, sync::Error> {
        sync::run(
            &mut self.client,
            &mut self.store,
            date!(2026 - 01 - 01),
            today,
            0,
        )
    }
    fn count(&self, sql: &str) -> i64 {
        self.store.db().query_row(sql, [], |r| r.get(0)).unwrap()
    }
}

const PATH: &str = "/hrv-service/hrv/daily/2026-03-01/2026-03-02";

#[test]
fn full_sync_reads_every_day_once() {
    let mut s = setup();
    s.sync(TODAY).unwrap();
    // 79 days, one of them not worn.
    assert_eq!(
        s.count("SELECT count(*) FROM reading WHERE metric='overnight_hrv'"),
        78
    );
    assert_eq!(
        s.count("SELECT count(*) FROM reading WHERE metric='sleep'"),
        78
    );
    assert_eq!(
        s.count("SELECT count(*) FROM reading WHERE day='2026-02-10'"),
        0
    );
    assert_eq!(
        s.count("SELECT count(*) FROM reading WHERE metric='sleep_heart_rate'"),
        0
    );
    assert_eq!(s.count("SELECT count(*) FROM heart_rate"), 79);
    assert_eq!(s.count("SELECT min(points) FROM heart_rate"), 690);
    let state = s.garmin.state.lock().unwrap();
    assert_eq!(state.tokens, 1, "one token serves the whole sync");
}

#[test]
fn next_day_asks_only_for_recent_days() {
    let mut s = setup();
    s.sync(TODAY).unwrap();
    let before = s.garmin.data_requests().len();
    s.sync(TODAY + time::Duration::days(1)).unwrap();
    let after = s.garmin.data_requests();
    let oldest = after[before..]
        .iter()
        .filter(|u| u.contains("dailyHeartRate"))
        .min()
        .unwrap()
        .clone();
    assert!(oldest.ends_with("2026-03-14"), "{oldest}");
    assert_eq!(s.count("SELECT count(*) FROM heart_rate"), 80);
}

#[test]
fn a_revised_night_replaces_the_value_and_keeps_the_old_one() {
    let mut s = setup();
    s.sync(TODAY).unwrap();
    s.garmin.set(|g| g.revised = true);
    s.sync(TODAY).unwrap();
    s.sync(TODAY).unwrap();
    let day = "day='2026-03-20' AND metric='sleep'";
    assert_eq!(
        s.count(&format!(
            "SELECT CAST(value AS INTEGER) FROM reading WHERE {day}"
        )),
        25_200
    );
    assert_eq!(
        s.count(&format!(
            "SELECT CAST(value AS INTEGER) FROM reading_before WHERE {day}"
        )),
        27_000
    );
    assert_eq!(s.count("SELECT count(*) FROM reading_before"), 1);
}

#[test]
fn an_interrupted_sync_continues_where_it_stopped() {
    let mut s = setup();
    s.garmin.set(|g| g.fail_after = Some(40));
    assert!(matches!(
        s.sync(TODAY),
        Err(sync::Error::Garmin(Error::Status(503)))
    ));
    let saved = s.count("SELECT count(*) FROM finished");
    assert!(saved > 0);
    s.garmin.set(|g| g.fail_after = None);
    let report = s.sync(TODAY).unwrap();
    assert_eq!(report.skipped as i64, saved);
    assert_eq!(s.count("SELECT count(*) FROM heart_rate"), 79);
}

#[test]
fn waits_as_long_as_garmin_asks() {
    let mut s = setup();
    s.garmin
        .set(|g| g.trouble = vec![(429, Some(41)), (429, Some(0)), (502, None)]);
    s.client.get(PATH).unwrap();
    // 41 as asked, then 4 and 8 of its own.
    assert_eq!(s.clock.waited.get().as_secs(), 53);
}

#[test]
fn gives_up_for_now_when_the_wait_is_long_or_repeated() {
    let mut s = setup();
    s.garmin.set(|g| g.trouble = vec![(429, Some(3600))]);
    assert_eq!(s.client.get(PATH), Err(Error::Paused(3600)));
    assert_eq!(s.clock.waited.get().as_secs(), 0);
    s.garmin.set(|g| g.trouble = vec![(429, None); 9]);
    assert!(matches!(s.client.get(PATH), Err(Error::Paused(_))));
    assert_eq!(
        s.garmin.state.lock().unwrap().trouble.len(),
        4,
        "five attempts"
    );
}

#[test]
fn renews_the_token_before_it_ends_and_after_a_401() {
    let mut s = setup();
    s.client.get(PATH).unwrap();
    s.clock.sleep(Duration::from_secs(22 * 3600));
    s.client.get(PATH).unwrap();
    assert_eq!(s.garmin.state.lock().unwrap().tokens, 1);
    s.clock.sleep(Duration::from_secs(3600 + 60));
    s.client.get(PATH).unwrap();
    assert_eq!(s.garmin.state.lock().unwrap().tokens, 2);
    s.garmin.set(|g| g.trouble = vec![(401, None)]);
    s.client.get(PATH).unwrap();
    assert_eq!(s.garmin.state.lock().unwrap().tokens, 3);
}

#[test]
fn a_revoked_key_is_tried_once() {
    let mut s = setup();
    s.garmin.set(|g| g.key_revoked = true);
    assert!(matches!(
        s.sync(TODAY),
        Err(sync::Error::Garmin(Error::KeyRejected))
    ));
    assert_eq!(s.garmin.state.lock().unwrap().log.len(), 1);
}

#[test]
fn one_refused_data_type_does_not_stop_the_others() {
    let mut s = setup();
    s.garmin.set(|g| g.refuse = Some(("/sleep-service", 400)));
    let report = s.sync(TODAY).unwrap();
    assert_eq!(report.refused, vec![("sleep", Error::Status(400))]);
    assert_eq!(s.count("SELECT count(*) FROM heart_rate"), 79);
}

#[test]
fn never_follows_a_redirect() {
    let elsewhere = Garmin::start();
    let mut s = setup();
    s.garmin
        .set(|g| g.redirect_to = Some(format!("http://127.0.0.1:{}/", elsewhere.port)));
    assert_eq!(s.client.get(PATH), Err(Error::Redirect));
    assert!(elsewhere.state.lock().unwrap().log.is_empty());
}

#[test]
fn errors_and_debug_output_carry_no_secrets_or_answers() {
    let mut s = setup();
    s.client.get(PATH).unwrap();
    s.garmin.set(|g| g.trouble = vec![(404, None)]);
    let err = s.client.get(PATH).unwrap_err();
    let shown = format!("{err} {err:?} {:?}", s.client);
    for secret in [KEY, "made-up-token", "private text"] {
        assert!(!shown.contains(secret), "{shown}");
    }
}

#[test]
fn files_on_disk_are_encrypted() {
    let mut s = setup();
    s.sync(TODAY).unwrap();
    let mut checked = 0;
    for file in std::fs::read_dir(s.dir.path()).unwrap() {
        let path = file.unwrap().path();
        // SQLCipher leaves this index of the log unencrypted. It holds page numbers only.
        if path.to_string_lossy().ends_with("-shm") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        for text in [
            "SQLite format 3",
            "calendarDate",
            "overnight_hrv",
            "2026-03",
        ] {
            assert!(
                !bytes.windows(text.len()).any(|w| w == text.as_bytes()),
                "{path:?}: {text}"
            );
        }
        checked += bytes.len();
    }
    assert!(checked > 100_000);
    assert!(Store::open(&s.dir.path().join("wearable.db"), &[8; 32]).is_err());
}

#[test]
fn windows_cover_each_day_once() {
    for e in Endpoint::ALL {
        let (from, to) = (date!(2023 - 11 - 05), TODAY);
        let windows = e.windows(from, to);
        let mut next = to;
        for w in &windows {
            assert_eq!(w.to, next);
            assert!((w.to - w.from).whole_days() < e.max_days());
            next = w.from - time::Duration::days(1);
        }
        assert_eq!(next, from - time::Duration::days(1));
    }
}

#[test]
fn field_names_show_no_values() {
    let names =
        extract::field_names(&json!({"sleep": {"2026-03-01": 5, "note": "private"}, "ab12": 1}));
    let shown = format!("{names:?}");
    assert!(shown.contains("sleep.note: text"));
    for hidden in ["2026", "private", "ab12"] {
        assert!(!shown.contains(hidden));
    }
}
