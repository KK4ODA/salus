//! An archive in a folder of its own. Not every test file uses all of it.
#![allow(dead_code)]

use salus_core::Fault;
use salus_dev::{set_up, Setup};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempDir;

pub const PASSWORD: &str = "made-up password";

pub fn records() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/synthetic")
}

pub struct Bench {
    pub dir: TempDir,
    pub on: Setup,
    pub recovery: String,
}

impl Bench {
    pub fn new() -> Self {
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

    pub fn ok(&self, name: &str, args: Value) -> Value {
        self.on
            .salus
            .call(name, args)
            .unwrap_or_else(|f| panic!("{name}: {f:?}"))
    }

    pub fn list(&self, name: &str) -> Vec<Value> {
        self.ok(name, Value::Null).as_array().unwrap().clone()
    }

    pub fn fault(&self, name: &str, args: Value) -> String {
        let fault = self.on.salus.call(name, args).expect_err(name);
        serde_json::to_value(fault)
            .unwrap()
            .as_str()
            .unwrap()
            .into()
    }

    pub fn place(&self, place: &str, path: &Path) {
        self.on.answers.next([path.to_path_buf()]);
        self.ok("pick_place", json!({ "place": place }));
    }

    pub fn folder(&self, name: &str) -> PathBuf {
        let folder = self.dir.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    pub fn import(&self, names: &[&str]) -> Vec<Value> {
        self.on
            .answers
            .next(names.iter().map(|n| records().join(n)));
        let files = self.list("pick_documents");
        files
            .iter()
            .map(|f| self.ok("import", json!({ "file": f })))
            .collect()
    }

    pub fn import_people(&self) {
        self.on.answers.next([records().join("My doctors.md")]);
        let mut found = self.list("pick_note");
        found.retain(|p| p["unsure"] == false);
        self.ok("import_people", json!({ "people": found }));
    }

    pub fn document(&self, file: &str) -> Value {
        let mut all = self
            .list("documents")
            .into_iter()
            .map(|d| self.ok("document", json!({ "id": d["id"] })));
        all.find(|d| d["original_name"] == file)
            .unwrap_or_else(|| panic!("{file}"))
    }

    pub fn search(&self, text: &str) -> Value {
        self.ok("search", json!({ "text": text, "limit": 50 }))
    }
}
