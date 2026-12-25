//! The whole archive with the real reader and invented records.

use salus_core::Fault;
use salus_dev::{make_vault, set_up, Setup, VAULT_PASSWORD};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

const PASSWORD: &str = "made-up password";

fn records() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/synthetic")
}

struct Bench {
    dir: TempDir,
    on: Setup,
    recovery: String,
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let on = set_up(&dir.path().join("salus"));
        let password = json!({ "password": PASSWORD });
        assert_eq!(
            on.salus.call("create", password.clone()),
            Err(Fault::DisclaimerFirst)
        );
        on.salus.call("accept_disclaimer", Value::Null).unwrap();
        let recovery = on.salus.call("create", password).unwrap();
        Bench {
            dir,
            on,
            recovery: recovery["recovery_key"].as_str().unwrap().into(),
        }
    }

    fn ok(&self, name: &str, args: Value) -> Value {
        self.on
            .salus
            .call(name, args)
            .unwrap_or_else(|f| panic!("{name}: {f:?}"))
    }

    fn list(&self, name: &str) -> Vec<Value> {
        self.ok(name, Value::Null).as_array().unwrap().clone()
    }

    fn fault(&self, name: &str, args: Value) -> String {
        let fault = self.on.salus.call(name, args).expect_err(name);
        serde_json::to_value(fault)
            .unwrap()
            .as_str()
            .unwrap()
            .into()
    }

    fn place(&self, place: &str, path: &Path) {
        self.on.answers.next([path.to_path_buf()]);
        self.ok("pick_place", json!({ "place": place }));
    }

    fn folder(&self, name: &str) -> PathBuf {
        let folder = self.dir.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn import(&self, names: &[&str]) -> Vec<Value> {
        self.on
            .answers
            .next(names.iter().map(|n| records().join(n)));
        let files = self.list("pick_documents");
        files
            .iter()
            .map(|f| self.ok("import", json!({ "file": f })))
            .collect()
    }

    fn import_people(&self) {
        self.on.answers.next([records().join("My doctors.md")]);
        let mut found = self.list("pick_note");
        found.retain(|p| p["unsure"] == false);
        self.ok("import_people", json!({ "people": found }));
    }

    fn document(&self, file: &str) -> Value {
        let mut all = self
            .list("documents")
            .into_iter()
            .map(|d| self.ok("document", json!({ "id": d["id"] })));
        all.find(|d| d["original_name"] == file)
            .unwrap_or_else(|| panic!("{file}"))
    }

    fn search(&self, text: &str) -> Value {
        self.ok("search", json!({ "text": text, "limit": 50 }))
    }
}

fn files_under(folder: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            all.extend(files_under(&path));
        } else {
            all.push(path);
        }
    }
    all.sort();
    all
}

#[test]
fn reads_what_documents_are() {
    let b = Bench::new();
    b.import_people();
    let all: Vec<String> = fs::read_dir(records())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| !n.ends_with(".md"))
        .collect();
    let names: Vec<&str> = all.iter().map(String::as_str).collect();
    assert!(b.import(&names).iter().all(|r| r["result"] == "new"));

    let expect = |file: &str, kind: &str, title: &str, date: &str, person: &str| {
        let d = b.document(file);
        let read = ["kind", "title", "date", "person"]
            .map(|f| d[f].as_str().unwrap_or_default().to_string());
        assert_eq!(read, [kind, title, date, person], "{file}");
    };
    let (abara, osei) = ("Dr. Helen Abara", "Dr. Daniel Osei");
    expect(
        "AVS_download.pdf",
        "visit_summary",
        "After-visit summary",
        "2026-11-19",
        osei,
    );
    expect(
        "lipid-panel.pdf",
        "lab",
        "Laboratory report: lipid panel",
        "2026-12-09",
        osei,
    );
    expect(
        "annual-blood-work.pdf",
        "lab",
        "Laboratory results",
        "2025-11-20",
        abara,
    );
    expect(
        "echo_report.pdf",
        "imaging",
        "Echocardiogram report",
        "2026-05-28",
        osei,
    );
    expect(
        "derm visit.pdf",
        "note",
        "Office visit",
        "2026-12-02",
        "Tomas Lindqvist, MD",
    );
    expect(
        "medication-list-lakeside.pdf",
        "medication",
        "Current medications",
        "2026-10-12",
        abara,
    );
    expect(
        "referral.pdf",
        "referral",
        "Referral",
        "2026-06-15",
        "Dr. Priya Raman",
    );
    // A table of vaccines has many dates, and none of them is the record's.
    expect(
        "immunizations.pdf",
        "immunization",
        "Immunization record",
        "",
        "",
    );
    expect(
        "colonoscopy.pdf",
        "procedure",
        "Procedure report: colonoscopy",
        "2022-03-08",
        "",
    );
    expect(
        "eob_january.pdf",
        "billing",
        "Explanation of benefits",
        "2026-01-14",
        "",
    );
    expect(
        "portal message.txt",
        "message",
        "Portal message",
        "2026-12-11",
        abara,
    );
    // Two dates compete, so Salus proposes neither.
    expect("scan0001.pdf", "", "scan0001", "", "");

    let photo = b.document("IMG_2025.jpg");
    assert_eq!(
        (&photo["reading"], &photo["media"]),
        (&json!("no_text"), &json!("image/jpeg"))
    );
    let summary = b.document("AVS_download.pdf");
    assert_eq!(summary["pages"], 2);
    let statements = summary["statements"].as_array().unwrap();
    let date = statements.iter().find(|s| s["field"] == "date").unwrap();
    assert_eq!(
        (&date["origin"], &date["page"]),
        (&json!("read"), &json!(1))
    );
    assert_eq!(date["quote"], "Date of visit: 11/19/2026");

    // The same words in another file are pointed out. The same file is not added.
    let twins = [
        b.document("echo_report.pdf"),
        b.document("echo_from_portal.pdf"),
    ];
    assert_eq!(
        twins.iter().filter(|d| d["same_text_as"].is_i64()).count(),
        1
    );
    assert_eq!(b.import(&["lipid-panel.pdf"])[0]["result"], "same");
}

#[test]
fn finds_words_on_their_page() {
    let b = Bench::new();
    b.import_people();
    b.import(&[
        "AVS_download.pdf",
        "echo_report.pdf",
        "ccd.xml",
        "IMG_2025.jpg",
    ]);
    let titles = |text: &str| {
        let found = b.search(text)["documents"].as_array().unwrap().clone();
        found
            .iter()
            .map(|h| h["title"].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles("ejection fraction"), ["Echocardiogram report"]);
    assert_eq!(titles("light-headedness returns"), ["After-visit summary"]);
    assert_eq!(titles("penicil").len(), 1);
    assert!(titles("nothing-like-this").is_empty());
    assert_eq!(b.search("Call the office")["documents"][0]["page"], 2);
    assert_eq!(
        b.search("osei cardio")["people"][0]["title"],
        "Dr. Daniel Osei"
    );
    for file in ["AVS_download.pdf", "IMG_2025.jpg"] {
        let page = b.ok(
            "page",
            json!({ "id": b.document(file)["id"], "number": 1, "width": 700 }),
        );
        assert!(page["picture"].as_str().unwrap().len() > 10_000);
    }
}

#[test]
fn reads_the_note_and_merges_it_the_second_time() {
    let b = Bench::new();
    b.on.answers.next([records().join("My doctors.md")]);
    let found = b.list("pick_note");
    let names: Vec<&str> = found.iter().map(|p| p["name"].as_str().unwrap()).collect();
    let expected = [
        "Dr. Helen Abara",
        "Dr. Daniel Osei",
        "Dr. Priya Raman",
        "Tomas Lindqvist, MD",
        "Eye clinic",
    ];
    assert_eq!(names, expected);
    assert_eq!(found[4]["unsure"], true);
    b.import_people();
    let people = b.list("people");
    assert_eq!(people.len(), 4);
    assert_eq!(
        (&people[0]["name"], &people[0]["is_pcp"]),
        (&json!("Dr. Helen Abara"), &json!(true))
    );
    assert_eq!(
        people[0]["portal"],
        "FollowMyHealth, https://portal.lakeside.example"
    );

    // What the person typed into a field that the note leaves empty stays.
    let mut changed = people[0].clone();
    changed["email"] = json!("mine@example.org");
    b.ok("save_person", changed);
    b.import_people();
    let people = b.list("people");
    assert_eq!(
        (people.len(), &people[0]["email"]),
        (4, &json!("mine@example.org"))
    );
}

#[test]
fn corrections_keep_what_was_read() {
    let b = Bench::new();
    b.import_people();
    b.import(&["AVS_download.pdf"]);
    let d = b.document("AVS_download.pdf");
    let (id, person) = (&d["id"], &d["person_id"]);
    let visit = b.ok(
        "save_visit",
        json!({ "date": "2026-11-18", "person_id": person, "reason": "Check-up" }),
    );
    assert_eq!(d["visit_id"], Value::Null);
    let change = |field: &str, value: &str| json!({ "id": id, "field": field, "value": value });
    let changed = b.ok("change_document", change("date", "2026-11-18"));
    assert_eq!(
        (&changed["date"], &changed["visit_id"]),
        (&json!("2026-11-18"), &visit)
    );
    let statements = changed["statements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["field"] == "date");
    let dates: Vec<_> = statements
        .map(|s| [s["value"].as_str().unwrap(), s["origin"].as_str().unwrap()])
        .collect();
    assert_eq!(dates, [["2026-11-19", "read"], ["2026-11-18", "you"]]);

    b.ok("change_document", change("note", "Ask about dizziness"));
    let hit = &b.search("dizzi")["documents"][0];
    assert_eq!((&hit["document"], &hit["page"]), (id, &Value::Null));
    for (field, value) in [
        ("date", "18 Nov"),
        ("kind", "nonsense"),
        ("person", "999"),
        ("visit", "x"),
    ] {
        assert_eq!(b.fault("change_document", change(field, value)), "invalid");
    }
    assert_eq!(b.fault("change_document", change("title", " ")), "empty");

    b.ok("remove_visit", json!({ "id": visit }));
    b.ok("remove_person", json!({ "id": person }));
    let left = b.document("AVS_download.pdf");
    assert_eq!(
        (&left["person"], &left["visit_id"]),
        (&Value::Null, &Value::Null)
    );
    b.ok("remove_document", json!({ "id": id }));
    assert_eq!(b.search("atorvastatin")["documents"], json!([]));
}

#[test]
fn keeps_what_it_cannot_read_and_refuses_what_it_cannot_keep() {
    let b = Bench::new();
    let odd = b.folder("odd");
    let import = |name: &str, bytes: &[u8]| {
        fs::write(odd.join(name), bytes).unwrap();
        b.on.answers.next([odd.join(name)]);
        let file = &b.list("pick_documents")[0];
        b.on.salus
            .call("import", json!({ "file": file }))
            .map(|_| ())
    };
    import("broken.pdf", b"%PDF-1.7\nnot really").unwrap();
    import("broken.png", b"\x89PNG\r\n\x1a\nnope").unwrap();
    import("scan.dcm", &[0, 1, 2, 3]).unwrap();
    assert_eq!(import("empty.txt", b""), Err(Fault::Empty));
    assert_eq!(import("export.zip", b"PK\x03\x04...."), Err(Fault::Zipped));
    assert_eq!(b.document("broken.pdf")["reading"], "damaged");
    assert_eq!(b.document("broken.png")["reading"], "damaged");
    assert_eq!(b.document("scan.dcm")["reading"], "not_supported");

    // Any original comes back unchanged.
    let to = odd.join("saved.dcm");
    b.on.answers.next([to.clone()]);
    b.ok(
        "save_original",
        json!({ "id": b.document("scan.dcm")["id"] }),
    );
    assert_eq!(fs::read(to).unwrap(), [0, 1, 2, 3]);
    assert_eq!(b.fault("save_original", json!({ "id": 1 })), "cancelled");
}

#[test]
fn offers_each_file_of_the_import_folder_once() {
    let b = Bench::new();
    let folder = b.folder("inbox");
    b.place("import", &folder);
    fs::copy(
        records().join("lipid-panel.pdf"),
        folder.join("lipid-panel.pdf"),
    )
    .unwrap();
    fs::write(folder.join("half.pdf.crdownload"), "x").unwrap();
    fs::write(folder.join("export.zip"), b"PK\x03\x04....").unwrap();
    let new = b.list("scan_import_folder");
    let names: Vec<_> = new.iter().map(|f| f["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["export.zip", "lipid-panel.pdf"]);
    for file in &new {
        let _ =
            b.on.salus
                .call("import", json!({ "file": file, "from_folder": true }));
    }
    assert!(b.list("scan_import_folder").is_empty());
    assert_eq!(b.document("lipid-panel.pdf")["source"], "folder");
    // Salus never changes the folder itself.
    assert_eq!(files_under(&folder).len(), 3);
}

#[test]
fn locks_and_opens_again() {
    let b = Bench::new();
    b.import(&["referral.pdf"]);
    b.ok("lock", Value::Null);
    for command in [
        "documents",
        "dashboard",
        "search",
        "privacy",
        "export",
        "backup",
    ] {
        let args = json!({ "text": "x", "limit": 1, "place": "backup" });
        assert_eq!(b.fault(command, args), "locked", "{command}");
    }
    assert_eq!(b.ok("state", Value::Null)["stage"], "locked");
    assert_eq!(
        b.fault("unlock", json!({ "password": "another password" })),
        "wrong_password"
    );
    b.ok("unlock", json!({ "password": PASSWORD }));
    b.ok("check_recovery_key", json!({ "recovery_key": b.recovery }));
    b.ok(
        "change_password",
        json!({ "current": PASSWORD, "password": "the next password" }),
    );
    b.ok("lock", Value::Null);
    assert_eq!(
        b.fault("unlock", json!({ "password": PASSWORD })),
        "wrong_password"
    );
    let recover = |password: &str| json!({ "recovery_key": b.recovery, "password": password });
    assert_eq!(b.fault("recover", recover("short")), "short_password");
    b.ok("recover", recover("after recovery"));
    b.ok("lock", Value::Null);
    b.ok("unlock", json!({ "password": "after recovery" }));
    assert_eq!(b.list("documents").len(), 1);
    assert_eq!(
        b.fault("create", json!({ "password": PASSWORD })),
        "already_set_up"
    );
}

#[test]
fn backs_up_and_restores_on_another_pc() {
    let b = Bench::new();
    let folder = b.folder("backups");
    assert_eq!(b.ok("due", Value::Null)["backup"], false);
    b.place("backup", &folder);
    b.import_people();
    b.import(&["AVS_download.pdf", "IMG_2025.jpg"]);
    assert_eq!(b.ok("due", Value::Null)["backup"], true);
    assert_eq!(b.ok("backup", json!({ "place": "backup" }))["documents"], 2);
    assert_eq!(b.ok("due", Value::Null)["backup"], false);
    let file = files_under(&folder);
    assert_eq!(file.len(), 1);

    let other = tempfile::tempdir().unwrap();
    let on = set_up(&other.path().join("salus"));
    on.salus.call("accept_disclaimer", Value::Null).unwrap();
    on.answers.next(file);
    assert_eq!(
        on.salus.call("pick_backup", Value::Null).unwrap()["replaces"],
        false
    );
    assert_eq!(
        on.salus
            .call("restore", json!({ "password": "not this one" })),
        Err(Fault::WrongPassword)
    );
    assert_eq!(
        on.salus
            .call("restore", json!({ "password": PASSWORD }))
            .unwrap()["documents"],
        2
    );
    assert_eq!(
        on.salus
            .call("people", Value::Null)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn restoring_sets_the_present_archive_aside() {
    let b = Bench::new();
    let folder = b.folder("backups");
    b.place("backup", &folder);
    b.import(&["ccd.xml"]);
    b.ok("backup", json!({ "place": "backup" }));
    b.import(&["referral.pdf"]);
    let file = files_under(&folder).remove(0);
    b.on.answers.next([file.clone()]);
    assert_eq!(b.ok("pick_backup", Value::Null)["replaces"], true);
    let args = json!({ "recovery_key": b.recovery, "new_password": "after the restore" });
    assert_eq!(b.ok("restore", args)["documents"], 1);
    assert_eq!(b.list("documents").len(), 1);
    let data = b.dir.path().join("salus/data");
    let mut folders = fs::read_dir(&data).unwrap().map(|e| e.unwrap().path());
    let aside = folders
        .find(|p| p.is_dir() && !p.ends_with("work"))
        .unwrap();
    assert_eq!(files_under(&aside).len(), 2);

    // One changed byte anywhere is noticed, and the archive stays as it is.
    let mut bytes = fs::read(&file).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    let bad = folder.join("bad.salusbackup");
    fs::write(&bad, &bytes).unwrap();
    b.on.answers.next([bad]);
    b.ok("pick_backup", Value::Null);
    assert_eq!(
        b.fault("restore", json!({ "password": PASSWORD })),
        "backup_damaged"
    );
    assert_eq!(b.list("documents").len(), 1);
    b.on.answers.next([records().join("ccd.xml")]);
    assert_eq!(b.fault("pick_backup", Value::Null), "backup_damaged");
    assert!(files_under(&data.join("work")).is_empty());
}

#[test]
fn a_missing_drive_is_not_made_up() {
    let b = Bench::new();
    let args = json!({ "place": "drive" });
    assert_eq!(b.fault("backup", args.clone()), "not_chosen");
    let drive = b.folder("drive");
    b.place("drive", &drive);
    fs::remove_dir(&drive).unwrap();
    assert_eq!(b.fault("backup", args), "missing");
    assert!(!drive.exists());
    assert_eq!(b.ok("archive", Value::Null)["drive"], Value::Null);
}

#[test]
fn fills_the_vault_and_follows_corrections() {
    let b = Bench::new();
    let (vault, program) = make_vault(&b.folder("dropbox"));
    b.on.answers.next([records()]);
    assert_eq!(
        b.fault("pick_place", json!({ "place": "vault" })),
        "not_a_vault"
    );
    b.place("vault", &vault);
    b.place("vault_program", &program);
    b.import_people();
    b.import(&["AVS_download.pdf", "lipid-panel.pdf", "scan0001.pdf"]);
    assert_eq!(b.fault("fill_vault", Value::Null), "vault_password");
    b.ok("set_vault_password", json!({ "password": VAULT_PASSWORD }));
    let (summary, lipids) = (
        b.document("AVS_download.pdf"),
        b.document("lipid-panel.pdf"),
    );
    b.ok(
        "file_documents",
        json!({ "ids": [summary["id"], lipids["id"]] }),
    );
    assert_eq!(b.ok("due", Value::Null)["vault"], true);
    assert_eq!(b.ok("fill_vault", Value::Null)["copied"], 2);
    assert_eq!(b.ok("due", Value::Null)["vault"], false);

    let root = vault.join("content/Salus");
    let pdfs = || {
        let all = files_under(&root)
            .into_iter()
            .map(|p| p.strip_prefix(&root).unwrap().to_str().unwrap().to_string());
        all.filter(|n| n.ends_with(".pdf")).collect::<Vec<_>>()
    };
    let sha = &summary["sha256"].as_str().unwrap()[..6];
    let first =
        format!("2026/Northgate Heart Institute/2026-11-19 After-visit summary ({sha}).pdf");
    assert_eq!(pdfs()[0], first);
    assert_eq!(
        fs::read(root.join(&first)).unwrap(),
        fs::read(records().join("AVS_download.pdf")).unwrap()
    );
    let list = fs::read_to_string(root.join("documents.csv")).unwrap();
    assert!(list.contains(&first) && !list.contains("scan0001"));
    assert!(
        !b.dir.path().join("salus/vault-drive").exists(),
        "it is closed again"
    );

    b.ok(
        "change_document",
        json!({ "id": summary["id"], "field": "date", "value": "2025-11-19" }),
    );
    b.ok("remove_document", json!({ "id": lipids["id"] }));
    assert_eq!(b.ok("fill_vault", Value::Null)["copied"], 0);
    assert_eq!(pdfs(), [first.replace("2026", "2025")]);

    // Someone removed the copy. It comes back.
    fs::remove_dir_all(root.join("2025")).unwrap();
    b.ok(
        "change_document",
        json!({ "id": summary["id"], "field": "title", "value": "Heart visit" }),
    );
    assert_eq!(b.ok("fill_vault", Value::Null)["copied"], 1);

    b.ok("set_vault_password", json!({ "password": "wrong" }));
    assert_eq!(b.fault("fill_vault", Value::Null), "vault_password");
}

#[test]
fn exports_everything_readable() {
    let b = Bench::new();
    b.import_people();
    b.import(&["AVS_download.pdf", "scan0001.pdf"]);
    b.ok(
        "file_documents",
        json!({ "ids": [b.document("AVS_download.pdf")["id"]] }),
    );
    let to = b.folder("export");
    b.on.answers.next([to.clone()]);
    assert_eq!(b.ok("export", Value::Null)["documents"], 2);
    let names: Vec<String> = files_under(&to)
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    let unfiled = "Not filed yet/No date/No provider/scan0001 (";
    for part in [
        "READ ME.txt",
        "documents.csv",
        "care-team.csv",
        "visits.csv",
        "details-history.csv",
        unfiled,
    ] {
        assert!(names.iter().any(|n| n.contains(part)), "{part}: {names:#?}");
    }
    assert!(!names.iter().any(|n| n.ends_with(".part")));
}

/// Words that occur in the records and nowhere in the program.
const MARKERS: &[&str] = &[
    "Osei",
    "atorvastatin",
    "Robin Vale",
    "AVS_download",
    "Northgate",
    PASSWORD,
    VAULT_PASSWORD,
];

#[test]
fn no_file_and_no_report_shows_a_record() {
    let b = Bench::new();
    let backups = b.folder("backups");
    b.place("backup", &backups);
    b.import_people();
    b.import(&["AVS_download.pdf", "lipid-panel.pdf"]);
    b.ok("set_vault_password", json!({ "password": VAULT_PASSWORD }));
    b.ok("backup", json!({ "place": "backup" }));
    let report = b.ok("report", Value::Null).as_str().unwrap().to_string();
    assert!(
        report.contains("Documents: 2") && report.contains("backup_checked"),
        "{report}"
    );
    let privacy = b.ok("privacy", Value::Null);
    assert_eq!(privacy["encrypted"], true);

    let mut files = files_under(&b.dir.path().join("salus/data"));
    files.extend(files_under(&backups));
    assert!(files.len() >= 4);
    let holds = |bytes: &[u8], word: &[u8]| {
        bytes
            .iter()
            .enumerate()
            .any(|(i, first)| *first == word[0] && bytes[i..].starts_with(word))
    };
    for marker in MARKERS.iter().chain([&b.recovery.as_str()]) {
        assert!(
            !report.contains(marker) && !privacy.to_string().contains(marker),
            "{marker}"
        );
        let wide: Vec<u8> = marker.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for file in &files {
            let bytes = fs::read(file).unwrap();
            assert!(
                !holds(&bytes, marker.as_bytes()) && !holds(&bytes, &wide),
                "{marker} in {file:?}"
            );
        }
    }
    // The check does find what is there.
    assert!(holds(
        &fs::read(records().join("portal message.txt")).unwrap(),
        b"Robin Vale"
    ));
}
