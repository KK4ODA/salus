//! Garmin from the picked file and from the connector to the charts, with an
//! invented wearer. The connector is the real one, its server is made up.

mod bench;

use bench::Bench;
use salus_dev::garmin::{day, export, KEY};
use serde_json::{json, Value};
use std::{fs, io::Write, path::PathBuf};
use time::{macros::date, Date, Duration};

const TODAY: &str = "2026-12-19";

fn write_export(b: &Bench, name: &str, from: Date, to: Date) -> PathBuf {
    let file = b.dir.path().join(name);
    fs::write(&file, export(from..=to)).unwrap();
    file
}

/// Reads a whole export, one file after the other as the window does.
fn import(b: &Bench, file: PathBuf) -> (Value, Vec<Value>) {
    b.on.answers.next([file]);
    let picked = b.ok("garmin_pick_export", Value::Null);
    let mut steps = Vec::new();
    loop {
        let args = json!({ "file": picked["file"], "number": steps.len() });
        match b.ok("garmin_import", args) {
            Value::Null => return (picked["inside"].clone(), steps),
            step => steps.push(step),
        }
    }
}

fn connect(b: &Bench) {
    let args = json!({ "key": format!(" {KEY}\n"), "ends": "2027-06-01", "today": TODAY });
    b.ok("garmin_connect", args);
}

/// Every step until the end, and why it ended.
fn sync(b: &Bench, today: &str) -> (Vec<Value>, Option<String>) {
    let (mut steps, mut began) = (Vec::new(), Value::Null);
    loop {
        let step = b.ok("garmin_sync", json!({ "today": today, "began": began }));
        began = step["began"].clone();
        let stopped = step["stopped"].as_str().map(String::from);
        let done = stopped.is_some() || step["left"] == 0;
        steps.push(step);
        assert!(steps.len() < 40, "it comes to an end");
        if done {
            return (steps, stopped);
        }
    }
}

/// A run is known by the second in which it began.
fn next_second() {
    std::thread::sleep(std::time::Duration::from_millis(1100));
}

fn total(steps: &[Value], what: &str) -> i64 {
    steps
        .iter()
        .map(|s| s["kept"][what].as_i64().unwrap())
        .sum()
}

fn metric(trends: &Value, name: &str) -> Value {
    let all = trends["metrics"].as_array().unwrap();
    let found = all.iter().find(|m| m["metric"] == name);
    found.unwrap_or_else(|| panic!("{name}")).clone()
}

fn trends(b: &Bench) -> Value {
    b.ok("trends", json!({ "from": "2026-06-20", "to": TODAY }))
}

#[test]
fn reads_an_export_and_reading_it_again_changes_nothing() {
    let b = Bench::new();
    let file = write_export(
        &b,
        "export.zip",
        date!(2026 - 03 - 01),
        date!(2026 - 12 - 18),
    );
    let (inside, steps) = import(&b, file.clone());
    assert_eq!(inside, json!({ "files": 16, "others": 3 }));
    assert_eq!(steps.len(), 16);
    assert!(steps.iter().all(|s| s["Read"]["odd"] == 0), "{steps:?}");

    let status = b.ok("garmin", Value::Null);
    let covered = status["coverage"].as_array().unwrap();
    let pulse = covered
        .iter()
        .find(|c| c["metric"] == "resting_heart")
        .unwrap();
    assert_eq!(pulse["from_api"], 0);
    assert_eq!(pulse["gap"]["from"], "2026-08-03");
    assert!(pulse["gap"]["days"].as_i64().unwrap() >= 9);
    assert!(pulse["days"].as_i64().unwrap() < pulse["span"].as_i64().unwrap() - 9);
    // The export has no local time of going to bed.
    assert!(covered.iter().all(|c| c["metric"] != "bedtime"));
    assert!(status["sessions"].as_i64().unwrap() > 60);

    let before = trends(&b);
    let (_, steps) = import(&b, file);
    assert!(steps.iter().all(|s| s == "Known"), "{steps:?}");
    assert_eq!(trends(&b), before);
}

#[test]
fn says_when_a_file_is_no_export_or_is_damaged() {
    let b = Bench::new();
    let write = |name: &str, files: &[(&str, &str)]| {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, text) in files {
            let how = zip::write::SimpleFileOptions::default();
            zip.start_file(*name, how).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let path = b.dir.path().join(name);
        fs::write(&path, zip.finish().unwrap().into_inner()).unwrap();
        path
    };
    b.on.answers.next([write("photos.zip", &[("a.jpg", "x")])]);
    assert_eq!(b.fault("garmin_pick_export", Value::Null), "not_an_export");
    let text = b.dir.path().join("text.zip");
    fs::write(&text, "no zip at all").unwrap();
    b.on.answers.next([text]);
    assert_eq!(b.fault("garmin_pick_export", Value::Null), "not_an_export");

    let good = "[{\"calendarDate\":\"2026-11-19\",\"restingHeartRate\":53,\"maxHeartRate\":900}]";
    let file = write(
        "half.zip",
        &[
            ("UDSFile_a.json", "[{\"calendarDate\":"),
            ("UDSFile_b.json", good),
        ],
    );
    let (_, steps) = import(&b, file);
    assert_eq!(steps[0], "Unreadable");
    assert_eq!(
        steps[1]["Read"],
        json!({ "added": 1, "changed": 0, "odd": 1 })
    );
}

#[test]
fn fetches_a_year_and_then_only_recent_days() {
    let b = Bench::new();
    assert_eq!(b.ok("due", Value::Null)["garmin"], false);
    connect(&b);
    assert_eq!(b.ok("due", Value::Null)["garmin"], true);
    let (steps, stopped) = sync(&b, TODAY);
    assert_eq!(stopped, None);
    assert!(
        steps.len() > 8 && total(&steps, "added") > 5000,
        "{steps:?}"
    );
    assert_eq!(b.ok("due", Value::Null)["garmin"], false);

    let log = b.on.garmin.log();
    assert_eq!(log.iter().filter(|u| u.contains("token")).count(), 1);
    assert!(!log
        .iter()
        .any(|u| u.contains("dailysummaries") && u.contains("endDate=2026-12-19")));
    assert!(log
        .iter()
        .any(|u| u.contains("sleep") && u.contains("endDate=2026-12-19")));

    next_second();
    b.on.garmin.set(|g| g.revised = day("2026-12-18"));
    let (steps, _) = sync(&b, TODAY);
    let log = b.on.garmin.log();
    assert!(log.len() <= 12, "only what can still change: {log:?}");
    assert_eq!(
        (total(&steps, "added"), total(&steps, "changed")),
        (0, 3),
        "sleep, light sleep and waking"
    );
    let night = metric(&trends(&b), "sleep");
    let night = night["values"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v[0] == "2026-12-18")
        .unwrap()
        .clone();
    assert_eq!(night[2], true, "from the connection");
    assert!((night[3].as_f64().unwrap() - night[1].as_f64().unwrap() - 0.5).abs() < 0.01);
    let bed = metric(&trends(&b), "bedtime");
    assert!(
        bed["week"]["value"].as_f64().unwrap() < 0.0,
        "before midnight"
    );
}

#[test]
fn both_sources_make_one_history() {
    let b = Bench::new();
    let file = write_export(
        &b,
        "export.zip",
        date!(2024 - 06 - 01),
        date!(2026 - 12 - 10),
    );
    import(&b, file);
    let of = |name: &str| {
        let status = b.ok("garmin", Value::Null);
        let all = status["coverage"].as_array().unwrap().clone();
        all.into_iter().find(|c| c["metric"] == name).unwrap()
    };
    let (before, sessions) = (of("steps"), b.ok("garmin", Value::Null)["sessions"].clone());
    connect(&b);
    let (steps, _) = sync(&b, "2026-12-10");
    // The same person on the same days: nothing to correct.
    assert_eq!(total(&steps, "changed"), 0);
    let after = of("steps");
    assert_eq!(
        (&after["days"], &after["first"]),
        (&before["days"], &before["first"])
    );
    assert_eq!(b.ok("garmin", Value::Null)["sessions"], sessions);
    assert_eq!(of("bedtime")["from_api"], of("bedtime")["days"]);
}

#[test]
fn a_broken_sync_goes_on_where_it_stopped() {
    let b = Bench::new();
    connect(&b);
    b.on.garmin.set(|g| g.fail_after = Some((21, 503)));
    let (_, stopped) = sync(&b, TODAY);
    assert_eq!(stopped.as_deref(), Some("odd_answer"));
    let status = b.ok("garmin", Value::Null);
    assert_eq!(status["connection"]["trouble"], "odd_answer");
    assert_eq!(
        b.ok("due", Value::Null)["garmin"],
        false,
        "not before an hour"
    );
    b.on.garmin.log();
    b.on.garmin.set(|g| g.fail_after = None);
    next_second();
    let (steps, stopped) = sync(&b, TODAY);
    assert_eq!(stopped, None);
    let first = steps[0]["left"].as_i64().unwrap();
    assert!(
        first < 80 - 8,
        "older days that were done stay done: {first}"
    );
    assert_eq!(
        b.ok("garmin", Value::Null)["connection"]["trouble"],
        Value::Null
    );
}

#[test]
fn a_key_that_ended_stops_everything_until_there_is_a_new_one() {
    let b = Bench::new();
    connect(&b);
    b.on.garmin.set(|g| g.key_ended = true);
    let (_, stopped) = sync(&b, TODAY);
    assert_eq!(stopped.as_deref(), Some("key_rejected"));
    assert_eq!(b.on.garmin.log().len(), 1);
    assert_eq!(
        b.ok("dashboard", Value::Null)["garmin"]["trouble"],
        "key_rejected"
    );
    b.on.garmin.set(|g| g.key_ended = false);
    connect(&b);
    assert_eq!(sync(&b, TODAY).1, None);

    b.ok("garmin_disconnect", Value::Null);
    b.on.garmin.log();
    let step = b.ok("garmin_sync", json!({ "today": TODAY, "began": null }));
    assert_eq!(step["stopped"], "no_key");
    assert!(
        b.on.garmin.log().is_empty(),
        "nothing goes out without a key"
    );
    assert!(
        !trends(&b)["metrics"].as_array().unwrap().is_empty(),
        "the values stay"
    );
}

#[test]
fn what_garmin_refuses_does_not_stop_the_rest() {
    let b = Bench::new();
    connect(&b);
    b.on.garmin.set(|g| g.refuse = Some("hrv-service"));
    assert_eq!(sync(&b, TODAY).1, None);
    let log = b.on.garmin.log();
    assert_eq!(log.iter().filter(|u| u.contains("hrv-service")).count(), 1);
    let status = b.ok("garmin", Value::Null);
    assert_eq!(status["connection"]["refused"], json!(["hrv"]));
    assert!(status["coverage"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["metric"] == "sleep"));
}

#[test]
fn compares_before_and_after() {
    let b = Bench::new();
    let file = write_export(
        &b,
        "export.zip",
        date!(2026 - 06 - 01),
        date!(2026 - 12 - 18),
    );
    import(&b, file);
    let mark = b.ok(
        "save_mark",
        json!({ "day": "2026-11-01", "text": " New watch " }),
    );
    let visit = json!({ "date": "2026-11-19", "time": "", "person_id": null, "reason": "Check-up", "note": "" });
    b.ok("save_visit", visit);
    let events = b.ok("events", json!({ "from": "2026-01-01", "to": TODAY }));
    let texts: Vec<_> = events
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Check-up", "New watch"]);

    let args = json!({ "day": "2026-11-19", "span": 30, "today": TODAY });
    let all = b.ok("compare", args);
    assert_eq!(
        (&all["first"], &all["last"]),
        (&json!("2026-10-20"), &json!("2026-12-18"))
    );
    assert_eq!(all["after_days"], 29);
    assert_eq!(all["events"].as_array().unwrap().len(), 2);
    let pulse = metric(&all, "resting_heart");
    assert_eq!(pulse["enough"], true);
    // Checked against the days themselves.
    let shown = b.ok(
        "trends",
        json!({ "from": "2026-11-20", "to": "2026-12-18" }),
    );
    let values = metric(&shown, "resting_heart")["values"]
        .as_array()
        .unwrap()
        .clone();
    let mean = values.iter().map(|v| v[1].as_f64().unwrap()).sum::<f64>() / values.len() as f64;
    assert!((pulse["after"]["value"].as_f64().unwrap() - mean).abs() < 0.001);
    assert_eq!(pulse["after"]["days"], values.len());

    // A day after an event says nothing yet.
    let early = json!({ "day": "2026-12-17", "span": 14, "today": TODAY });
    let early = b.ok("compare", early);
    assert_eq!(metric(&early, "resting_heart")["enough"], false);

    b.ok("remove_mark", json!({ "id": mark }));
    assert_eq!(b.fault("remove_mark", json!({ "id": mark })), "not_found");
    assert_eq!(
        b.fault("save_mark", json!({ "day": "2026-11-01", "text": " " })),
        "invalid"
    );
}

#[test]
fn removes_everything_from_garmin_and_nothing_else() {
    let b = Bench::new();
    connect(&b);
    sync(&b, TODAY);
    b.ok(
        "save_mark",
        json!({ "day": "2026-11-01", "text": "New watch" }),
    );
    let status = b.ok("garmin_remove", Value::Null);
    assert_eq!(
        (&status["coverage"], &status["sessions"]),
        (&json!([]), &json!(0))
    );
    let events = b.ok("events", json!({ "from": "2026-01-01", "to": TODAY }));
    assert_eq!(events.as_array().unwrap().len(), 1);
    // It can be fetched again.
    next_second();
    assert!(total(&sync(&b, TODAY).0, "added") > 5000);
}

/// The key, places and names must not be anywhere in what Salus keeps or says.
#[test]
fn keeps_no_key_place_or_name() {
    let b = Bench::new();
    connect(&b);
    sync(&b, TODAY);
    let last = date!(2026 - 12 - 18);
    let file = write_export(&b, "export.zip", last - Duration::days(500), last);
    import(&b, file);
    let folder = b.folder("out");
    b.on.answers.next([folder.clone()]);
    let out = b.ok("export", Value::Null);
    let out = folder.join(out["folder"].as_str().unwrap());
    let list = |name: &str| fs::read_to_string(out.join(name)).unwrap();
    let measurements = list("measurements.csv");
    assert!(measurements.contains(",resting_heart,"));
    assert!(measurements.contains(",beats per minute,garmin,connection,"));
    assert!(measurements.contains(",account export,"));
    assert!(list("exercise.csv").contains(",running,"));

    let mut said = [measurements, list("exercise.csv"), list("events.csv")].concat();
    for name in ["garmin", "privacy", "dashboard", "report", "settings"] {
        said += &b.ok(name, Value::Null).to_string();
    }
    said += &trends(&b).to_string();
    for secret in [
        KEY,
        "made-up-token",
        "Exampletown",
        "12.3456",
        "Vale",
        "1234567",
        "example.org",
    ] {
        assert!(!said.contains(secret), "{secret}");
    }
    let places = fs::read(b.dir.path().join("salus/helper/places.json")).unwrap_or_default();
    assert!(!String::from_utf8_lossy(&places).contains(KEY));
}

#[test]
fn a_locked_archive_stays_locked() {
    let b = Bench::new();
    connect(&b);
    b.ok("lock", Value::Null);
    for (name, args) in [
        ("garmin", Value::Null),
        ("garmin_pick_export", Value::Null),
        (
            "garmin_connect",
            json!({ "key": KEY, "ends": "", "today": TODAY }),
        ),
        ("garmin_disconnect", Value::Null),
        ("garmin_sync", json!({ "today": TODAY, "began": null })),
        ("garmin_remove", Value::Null),
        ("trends", json!({ "from": "2026-06-20", "to": TODAY })),
    ] {
        assert_eq!(b.fault(name, args), "locked", "{name}");
    }
    assert!(b.on.garmin.log().is_empty());
}
