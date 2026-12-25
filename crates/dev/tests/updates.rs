//! Updates for the primary care physician, from invented records to the copy
//! that the person pastes into a portal.

mod bench;

use bench::{records, Bench};
use serde_json::{json, Value};
use std::fs;

const TODAY: &str = "2026-12-20";

fn later(name: &str) -> std::path::PathBuf {
    records().join("../later").join(name)
}

struct Desk {
    b: Bench,
}

impl Desk {
    /// Doctors, and the filed records of one visit each to Osei and Lindqvist.
    fn new() -> Self {
        let b = Bench::new();
        b.import_people();
        let d = Desk { b };
        d.b.import(&["AVS_download.pdf", "lipid-panel.pdf", "derm visit.pdf"]);
        d.file_all();
        d
    }

    fn file_all(&self) {
        let ids: Vec<Value> = self
            .b
            .list("documents")
            .iter()
            .map(|d| d["id"].clone())
            .collect();
        self.b.ok("file_documents", json!({ "ids": ids }));
    }

    fn visit(&self, file: &str) -> i64 {
        let id = self.b.document(file)["id"].clone();
        self.b
            .ok("visit_of_document", json!({ "id": id }))
            .as_i64()
            .unwrap()
    }

    fn overview(&self) -> Value {
        self.b.ok("updates", json!({ "today": TODAY }))
    }

    fn row(&self, visit: i64) -> Value {
        let all = self.overview();
        let mut rows = all["visits"].as_array().unwrap().iter();
        rows.find(|r| r["id"] == visit).unwrap().clone()
    }

    fn stage(&self, visit: i64) -> String {
        self.row(visit)["stage"].as_str().unwrap().into()
    }

    fn start(&self, visit: i64) -> Value {
        let id = self.b.ok("update_start", json!({ "visit": visit }));
        self.b.ok("update", json!({ "id": id }))
    }

    fn step(&self, name: &str, id: &Value) -> Value {
        self.b.ok(name, json!({ "id": id }))
    }

    fn confirm(&self, u: &Value) {
        self.b
            .ok("update_recipient", json!({ "print": u["recipient_print"] }));
    }

    fn approve(&self, u: &Value) -> Value {
        self.b.ok(
            "update_approve",
            json!({ "id": u["id"], "subject": u["subject"], "body": u["body"] }),
        )
    }

    fn send(&self, u: &Value, on: &str) -> Value {
        self.confirm(u);
        self.approve(u);
        self.step("update_copy", &u["id"]);
        self.b.ok(
            "update_sent",
            json!({ "id": u["id"], "on": on, "today": TODAY, "reply_wanted": false }),
        )
    }

    fn after(&self, visit: i64, more: Value) {
        let mut all = json!({ "id": visit, "state": "happened", "tell": "", "discussed": "", "changes": "", "plan": "",
            "for_pcp": "", "tests": "" });
        for (k, v) in more.as_object().unwrap() {
            all[k] = v.clone();
        }
        self.b.ok("after_visit", all);
    }
}

fn body(u: &Value) -> &str {
    u["body"].as_str().unwrap()
}

#[test]
fn writes_only_what_the_records_say() {
    let d = Desk::new();
    let loose = d.overview()["loose"].as_array().unwrap().len();
    assert_eq!(loose, 2);
    let visit = d.visit("AVS_download.pdf");
    assert_eq!(
        (d.stage(visit).as_str(), d.visit("AVS_download.pdf")),
        ("ready", visit)
    );
    let test = &d.row(visit)["tests"][0];
    assert_eq!(test["what"], "Repeat lipid panel in 3 weeks");
    // Proposed, and not used before the person says so.
    assert_eq!(
        (&test["maybe"]["title"], &test["result"]),
        (&json!("Laboratory report: lipid panel"), &Value::Null)
    );

    let u = d.start(visit);
    assert_eq!(
        u["subject"],
        "Specialist visit update: Cardiology, 19 November 2026"
    );
    assert_eq!(
        body(&u),
        "Hello Dr. Abara,

As requested, I want to keep you informed about my recent specialist visit.
Parts are copied from the visit documents, where \"you\" means me.

Specialist: Dr. Daniel Osei (cardiology)
Date of visit: 19 November 2026
Findings and assessment: Blood pressure in the office was 124/78. The echocardiogram from May was normal. You mentioned light-headedness on standing in October, which has not returned.
Changes in treatment: Increase atorvastatin from 10 mg to 20 mg daily. Continue lisinopril 10 mg daily.
Tests ordered: Repeat lipid panel in 3 weeks (no result yet)
Follow-up plan: Return in 6 months. Next appointment: 05/20/2027. Call the office if light-headedness returns.

I will write again when the pending results arrive.
Attached: After-visit summary, 19 November 2026."
    );
    assert_eq!(
        u["said"][0]["text"],
        "A copy of this summary was not sent to other offices."
    );
    let changes = u["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["part"] == "changes")
        .unwrap();
    assert_eq!(
        (&changes["title"], &changes["page"]),
        (&json!("After-visit summary"), &json!(1))
    );

    d.b.ok(
        "change_expected",
        json!({ "id": test["id"], "result": test["maybe"]["id"] }),
    );
    let u = d.b.ok("update", json!({ "id": u["id"] }));
    assert_eq!(u["stale"], true);
    let u = d.b.ok(
        "update_change",
        json!({ "id": u["id"], "refresh": true, "style": "detailed" }),
    );
    assert_eq!(u["stale"], false);
    assert!(body(&u).contains("  LDL cholesterol, calculated: 88 mg/dL (reference below 100)"));
    assert!(body(&u).contains(
        "Tests ordered: Repeat lipid panel in 3 weeks [After-visit summary, 19 November 2026]"
    ));
    assert!(!body(&u).contains("pending"));
}

#[test]
fn the_person_chooses_each_line_and_file() {
    let d = Desk::new();
    let visit = d.visit("AVS_download.pdf");
    d.after(
        visit,
        json!({ "discussed": "Asked about running.", "tests": "Home blood pressure log" }),
    );
    let u = d.start(visit);
    assert!(body(&u).contains("- My own note: Asked about running."));
    assert!(body(&u).contains("- Home blood pressure log (no result yet)"));
    let at = |u: &Value, what: &str| {
        u["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["part"] == what)
            .unwrap()["position"]
            .clone()
    };
    let u = d.b.ok(
        "update_change",
        json!({ "id": u["id"], "line": [at(&u, "changes"), false], "file": [0, false] }),
    );
    assert!(!body(&u).contains("atorvastatin") && !body(&u).contains("Attached"));
    // A choice stays when the draft is made anew.
    let u = d.b.ok(
        "update_change",
        json!({ "id": u["id"], "refresh": true, "style": "brief" }),
    );
    assert!(
        !body(&u).contains("atorvastatin")
            && body(&u).contains("A short update after my visit with Dr. Daniel Osei")
    );
    let own = "Hello {doctor},\n{each visit}\n{date}: {plan}\n{end}\n{name}";
    d.b.ok(
        "change_setting",
        json!({ "name": "update_template", "value": own }),
    );
    d.b.ok(
        "change_setting",
        json!({ "name": "your_name", "value": "Robin Vale" }),
    );
    let bad = json!({ "name": "update_template", "value": "Hello {everyone}" });
    assert_eq!(d.b.fault("change_setting", bad), "template");
    let u =
        d.b.ok("update_change", json!({ "id": u["id"], "style": "own" }));
    assert!(
        body(&u).starts_with("Hello Dr. Abara,\n19 November 2026: Return in 6 months.")
            && body(&u).ends_with("\nRobin Vale")
    );
    // Changed words stay when only a file changes.
    d.b.ok(
        "update_text",
        json!({ "id": u["id"], "subject": "Mine", "body": "My words" }),
    );
    let u = d.b.ok(
        "update_change",
        json!({ "id": u["id"], "file": [0, true], "keep_text": true }),
    );
    assert_eq!((body(&u), &u["edited"]), ("My words", &json!(true)));

    let derm = d.visit("derm visit.pdf");
    let both = d.b.ok(
        "update_change",
        json!({ "id": u["id"], "visits": [visit, derm], "style": "standard" }),
    );
    assert!(body(&both).contains("19 November 2026") && body(&both).contains("2 December 2026"));
    // One visit never waits in two updates, and does not vanish from one.
    assert_eq!(d.start(derm)["id"], u["id"]);
    assert_eq!(
        d.b.fault("remove_visit", json!({ "id": derm })),
        "unfinished"
    );
    d.step("update_discard", &u["id"]);
    assert_eq!(d.stage(derm), "ready");
}

#[test]
fn an_approval_is_for_exact_words_files_and_one_recipient() {
    let d = Desk::new();
    let visit = d.visit("AVS_download.pdf");
    let u = d.start(visit);
    let id = &u["id"];
    let words = json!({ "id": id, "subject": u["subject"], "body": u["body"] });
    assert_eq!(
        d.b.fault("update_approve", words.clone()),
        "recipient_first"
    );
    assert_eq!(
        d.b.fault("update_recipient", json!({ "print": "something else" })),
        "stale"
    );
    d.confirm(&u);
    for early in [
        "update_copy",
        "update_files",
        "update_edit",
        "update_not_sent",
    ] {
        assert_eq!(
            d.b.fault(early, json!({ "id": id, "pictures": false })),
            "wrong_step",
            "{early}"
        );
    }
    let empty = json!({ "id": id, "subject": u["subject"], "body": " " });
    assert_eq!(d.b.fault("update_approve", empty), "empty");
    assert_eq!(d.approve(&u)["state"], "approved");
    let change = json!({ "id": id, "subject": "Other", "body": "Other" });
    assert_eq!(d.b.fault("update_text", change), "wrong_step");

    // Another practice asks the person to look at the recipient again.
    let mut pcp =
        d.b.list("people")
            .into_iter()
            .find(|p| p["is_pcp"] == true)
            .unwrap();
    pcp["organization"] = json!("Another Practice");
    d.b.ok("save_person", pcp.clone());
    assert_eq!(d.b.fault("update_copy", json!({ "id": id })), "stale");
    assert!(d.b.on.answers.given().is_empty());
    d.step("update_edit", id);
    assert_eq!(d.b.fault("update_approve", words), "stale");
    let u =
        d.b.ok("update_change", json!({ "id": id, "refresh": true }));
    assert_eq!(u["recipient_confirmed"], false);
    d.confirm(&u);
    d.approve(&u);
    // A document that was removed can not be attached any more.
    d.b.ok(
        "remove_document",
        json!({ "id": d.b.document("AVS_download.pdf")["id"] }),
    );
    assert_eq!(d.b.fault("update_copy", json!({ "id": id })), "stale");
}

#[test]
fn copies_first_and_believes_only_the_person() {
    let d = Desk::new();
    let visit = d.visit("AVS_download.pdf");
    let u = d.start(visit);
    let id = &u["id"];
    d.confirm(&u);
    d.approve(&u);
    d.b.ok("update_copy", json!({ "id": id, "subject": true }));
    assert_eq!(d.stage(visit), "approved");
    assert_eq!(d.step("update_copy", id)["state"], "handed");
    assert_eq!(
        d.b.on.answers.given(),
        [
            ("copy", u["subject"].as_str().unwrap().to_string()),
            ("copy", body(&u).to_string())
        ]
    );
    // Nobody has said that it was sent, so nothing else is prepared.
    assert_eq!(d.stage(visit), "handed");
    assert_eq!(d.start(visit)["id"], *id);
    assert_eq!(
        d.b.fault("update_discard", json!({ "id": id })),
        "wrong_step"
    );
    assert_eq!(d.step("update_not_sent", id)["state"], "approved");
    d.step("update_copy", id);
    let tomorrow = json!({ "id": id, "on": "2026-12-21", "today": TODAY, "reply_wanted": true });
    assert_eq!(d.b.fault("update_sent", tomorrow), "invalid");
    let sent = d.b.ok(
        "update_sent",
        json!({ "id": id, "on": TODAY, "today": TODAY, "reply_wanted": true }),
    );
    assert_eq!(
        (&sent["state"], &sent["sent_on"]),
        (&json!("sent"), &json!(TODAY))
    );
    assert_eq!(d.stage(visit), "reply");
    d.b.ok(
        "update_reply",
        json!({ "id": id, "on": TODAY, "document": null, "note": "Thanks" }),
    );
    assert_eq!(d.stage(visit), "results");
    let steps: Vec<_> = d.step("update", id)["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e[1].clone())
        .collect();
    assert_eq!(
        steps,
        ["drafted", "approved", "copied", "not_sent", "copied", "sent", "replied"]
    );
}

#[test]
fn a_result_later_makes_a_short_message_with_only_the_news() {
    let d = Desk::new();
    let visit = d.visit("derm visit.pdf");
    d.send(&d.start(visit), "2026-12-05");
    assert_eq!(d.stage(visit), "results");
    d.b.on.answers.next([later("biopsy.pdf")]);
    let file = d.b.list("pick_documents")[0].clone();
    d.b.ok("import", json!({ "file": file }));
    d.file_all();
    let row = d.row(visit);
    let test = &row["tests"][0];
    assert_eq!(test["maybe"]["title"], "Surgical pathology report");
    d.b.ok(
        "change_expected",
        json!({ "id": test["id"], "result": test["maybe"]["id"] }),
    );
    assert_eq!(d.stage(visit), "news");

    let u = d.start(visit);
    assert_eq!(
        body(&u),
        "Hello Dr. Abara,

This follows my message of 5 December 2026.

New information after my visit with Tomas Lindqvist, MD (dermatology) on 2 December 2026.
Results: Surgical pathology report, 2 December 2026: Benign melanocytic nevus. Margins are clear.

Attached: Surgical pathology report, 2 December 2026."
    );
    d.send(&u, TODAY);
    assert_eq!(d.stage(visit), "done");
    assert_eq!(
        d.b.fault("update_not_sent", json!({ "id": 1 })),
        "unfinished"
    );
    // What a message left out is no news either.
    d.after(
        visit,
        json!({ "for_pcp": "Please look at my skin next time." }),
    );
    assert_eq!(d.stage(visit), "news");
    let u = d.start(visit);
    let kept = json!({ "id": u["id"], "subject": u["subject"], "body": "Nothing much" });
    d.b.ok("update_approve", kept);
    d.b.ok(
        "update_sent",
        json!({ "id": u["id"], "on": TODAY, "today": TODAY, "reply_wanted": false }),
    );
    assert_eq!(d.stage(visit), "done");
}

#[test]
fn proposes_an_update_only_when_one_is_due() {
    let d = Desk::new();
    let people = d.b.list("people");
    let osei = people
        .iter()
        .find(|p| p["name"] == "Dr. Daniel Osei")
        .unwrap();
    let pcp = people.iter().find(|p| p["is_pcp"] == true).unwrap();
    let add = |date: &str, person: &Value| {
        d.b.ok(
            "save_visit",
            json!({ "date": date, "person_id": person, "reason": "", "note": "" }),
        )
        .as_i64()
        .unwrap()
    };
    let recent = add("2026-12-18", &osei["id"]);
    assert_eq!(d.stage(recent), "confirm");
    d.after(recent, json!({}));
    assert_eq!(d.stage(recent), "documents");
    let u = d.start(recent);
    assert!(body(&u).contains("I do not have the visit summary yet"));
    d.step("update_discard", &u["id"]);
    d.after(recent, json!({ "state": "cancelled" }));
    assert_eq!(d.stage(recent), "cancelled");
    assert_eq!(
        d.b.fault("update_start", json!({ "visit": recent })),
        "invalid"
    );
    let week = add("2026-12-10", &osei["id"]);
    d.after(week, json!({}));
    assert_eq!(d.stage(week), "ready");
    d.after(week, json!({ "tell": "no" }));
    assert_eq!(d.stage(week), "excluded");
    assert_eq!(d.stage(add("2027-01-10", &osei["id"])), "upcoming");
    assert_eq!(d.stage(add("2025-01-10", &osei["id"])), "earlier");
    assert_eq!(d.stage(add("2026-12-11", &Value::Null)), "unclear");
    let own = add("2026-12-12", &pcp["id"]);
    assert!(d.overview()["visits"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["id"] != own));
    let mut routine = osei.clone();
    routine["no_updates"] = json!(true);
    d.b.ok("save_person", routine);
    assert_eq!(d.stage(add("2026-12-13", &osei["id"])), "excluded");
    d.b.ok("remove_person", json!({ "id": pcp["id"] }));
    assert_eq!(
        d.b.fault("update_start", json!({ "visit": week })),
        "no_pcp"
    );
}

#[test]
fn makes_copies_to_attach_and_takes_them_back() {
    let d = Desk::new();
    let u = d.start(d.visit("AVS_download.pdf"));
    let id = &u["id"];
    d.confirm(&u);
    d.approve(&u);
    let files = |pictures: bool| json!({ "id": id, "pictures": pictures });
    assert_eq!(d.b.fault("update_files", files(false)), "not_chosen");
    let folder = d.b.folder("to attach");
    fs::write(folder.join("mine.txt"), "mine").unwrap();
    d.b.place("attach", &folder);
    assert_eq!(d.b.ok("update_files", files(false))["left"], json!([]));
    let copies = d.step("update", id)["copies"].as_array().unwrap().clone();
    assert_eq!(copies.len(), 1);
    let first = folder.join(copies[0].as_str().unwrap());
    assert_eq!(
        fs::read(&first).unwrap(),
        fs::read(records().join("AVS_download.pdf")).unwrap()
    );
    // For a portal that takes pictures only. The earlier set goes.
    d.b.ok("update_files", files(true));
    let copies = d.step("update", id)["copies"].as_array().unwrap().clone();
    assert!(!first.exists() && copies.len() == 2);
    for copy in &copies {
        assert!(fs::read(folder.join(copy.as_str().unwrap()))
            .unwrap()
            .starts_with(b"\x89PNG"));
    }
    d.b.on.answers.given();
    d.step("update_show_files", id);
    assert_eq!(d.b.on.answers.given()[0].0, "folder");
    assert_eq!(
        d.b.fault("update_discard", json!({ "id": id })),
        "unfinished"
    );
    assert_eq!(d.step("update_remove_files", id)["copies"], json!([]));
    let left: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["mine.txt"]);
}

#[test]
fn asks_before_it_opens_a_portal() {
    let d = Desk::new();
    let mut pcp =
        d.b.list("people")
            .into_iter()
            .find(|p| p["is_pcp"] == true)
            .unwrap();
    let id = json!({ "id": pcp["id"] });
    let address = "https://portal.lakeside.example";
    d.b.on.answers.refused.lock().unwrap().push(address.into());
    assert_eq!(d.b.fault("open_portal", id.clone()), "cancelled");
    d.b.on.answers.refused.lock().unwrap().clear();
    d.b.on.answers.given();
    d.b.ok("open_portal", id.clone());
    d.b.ok("open_portal", id.clone());
    // Asked once for each address.
    let given: Vec<_> = d.b.on.answers.given().iter().map(|g| g.0).collect();
    assert_eq!(given, ["asked", "site", "site"]);
    for (portal, fault) in [
        ("FollowMyHealth", "no_address"),
        ("http://portal.example", "no_address"),
    ] {
        pcp["portal"] = json!(portal);
        d.b.ok("save_person", pcp.clone());
        assert_eq!(d.b.fault("open_portal", id.clone()), fault, "{portal}");
    }
}

#[test]
fn takes_visits_from_a_calendar_file() {
    let d = Desk::new();
    let read = || {
        d.b.on.answers.next([later("appointments.ics")]);
        d.b.ok("pick_calendar", json!({ "from": "2026-10-20" }))
    };
    let found = read();
    let entries = found["entries"].as_array().unwrap();
    // The dinner stays out, and is only counted.
    assert_eq!((entries.len(), &found["others"]), (3, &json!(1)));
    let visits: Vec<Value> = entries
        .iter()
        .map(|e| {
            let day = e["utc"].as_str().unwrap_or(e["date"].as_str().unwrap());
            json!({ "visit_id": e["visit_id"], "calendar_id": e["calendar_id"], "date": day[..10], "time": e["time"],
                "person_id": e["person_id"], "title": e["title"], "cancelled": e["cancelled"] })
        })
        .collect();
    d.b.ok("import_visits", json!({ "visits": visits }));
    let all = d.b.list("visits");
    assert_eq!(all.len(), 3);
    assert_eq!(
        (&all[0]["person"], &all[0]["time"]),
        (&json!("Dr. Daniel Osei"), &json!("09:40"))
    );
    // The title is private, so that no message repeats it.
    assert_eq!(
        (&all[0]["reason"], &all[0]["note"]),
        (
            &json!(""),
            &json!("From your calendar: Cardiology, Dr. Osei")
        )
    );
    let again = read();
    assert!(again["entries"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["visit_id"].is_i64()));
}

#[test]
fn no_file_and_no_report_shows_an_update() {
    let d = Desk::new();
    let u = d.start(d.visit("AVS_download.pdf"));
    d.after(
        d.visit("derm visit.pdf"),
        json!({ "discussed": "Unmistakable zebra" }),
    );
    d.send(&u, TODAY);
    let report = d.b.ok("report", Value::Null).as_str().unwrap().to_string();
    assert!(
        report.contains("Updates: 1") || report.contains("Updates 1"),
        "{report}"
    );
    for word in ["Osei", "atorvastatin", "zebra", "Specialist"] {
        assert!(!report.contains(word), "{word}");
    }
    let mut folders = vec![d.b.dir.path().join("salus")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let content = fs::read(&path).unwrap();
            for word in ["atorvastatin", "zebra", "Hello Dr."] {
                assert!(
                    !content.windows(word.len()).any(|w| w == word.as_bytes()),
                    "{word} in {path:?}"
                );
            }
        }
    }
}
