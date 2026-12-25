//! Uses the real Cryptomator program and WinFsp. Contents are made up.
#![cfg(windows)]

use salus_helper::{windows::WindowsDesk, Desk};
use salus_link::Trouble;
use std::{env, fs, io::Write, path::PathBuf, sync::Arc, time::Instant};

const PASSWORD: &str = "made-up-password";

#[test]
fn opens_fills_and_locks_the_vault() {
    let path =
        |name: &str| PathBuf::from(env::var(name).unwrap_or_else(|_| panic!("{name} is not set")));
    let (program, vault) = (path("CRYPTOMATOR_CLI"), path("TEST_VAULT"));
    let desk = Arc::new(WindowsDesk::new("no-reader-here.exe".into()));

    let began = Instant::now();
    let wrong = desk.open_vault(&program, &vault, "not the password");
    println!(
        "a wrong password took {:.1} s",
        began.elapsed().as_secs_f32()
    );
    assert_eq!(wrong, Err(Trouble::VaultPassword));

    let name = "Salus/2026/2026-11-19 After-visit summary, Dr. Daniel Osei.pdf";
    const ROUNDS: usize = 12;
    for round in 0..ROUNDS {
        let began = Instant::now();
        let drive = desk.open_vault(&program, &vault, PASSWORD).unwrap();
        println!(
            "opened as {} in {:.1} s",
            drive.display(),
            began.elapsed().as_secs_f32()
        );
        // Written like a document, and written without waiting for the disk.
        let (file, hasty) = (drive.join(name), drive.join("Salus/hasty.txt"));
        if round > 0 {
            let before = format!("made up {}", round - 1);
            assert_eq!(fs::read_to_string(&file).unwrap(), before);
            assert_eq!(fs::read_to_string(&hasty).unwrap(), before);
        }
        let now = format!("made up {round}");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let part = drive.join(format!("{name}.part"));
        let mut writing = fs::File::create(&part).unwrap();
        writing.write_all(now.as_bytes()).unwrap();
        writing.sync_all().unwrap();
        drop(writing);
        fs::rename(&part, &file).unwrap();
        fs::write(&hasty, &now).unwrap();
        // Another program that still reads a file must not keep the vault open.
        let held = (round == ROUNDS - 1).then(|| fs::File::open(&file).unwrap());
        let began = Instant::now();
        desk.lock_vault().unwrap();
        println!("locked in {:.1} s", began.elapsed().as_secs_f32());
        assert!(!drive.exists());
        drop(held);
    }
    // Nothing readable is left beside the encrypted files.
    fn all(folder: PathBuf) -> Vec<PathBuf> {
        let entries = fs::read_dir(folder).unwrap().map(|e| e.unwrap().path());
        entries
            .flat_map(|p| if p.is_dir() { all(p) } else { vec![p] })
            .collect()
    }
    for file in all(vault) {
        assert!(!file.to_string_lossy().contains("Osei"));
        assert!(!fs::read(file).unwrap().windows(7).any(|w| w == b"made up"));
    }
}
