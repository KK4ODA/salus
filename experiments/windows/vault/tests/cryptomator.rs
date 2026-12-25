//! Uses the real Cryptomator program and WinFsp. Contents are made up.
#![cfg(windows)]

use salus_vault::{add, remove_empty, OpenVault};
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const PASSWORD: &str = "made-up-password";
const DRIVE: &str = "X:\\";
const WAIT: Duration = Duration::from_secs(20);

fn open() -> OpenVault {
    let path = |name| PathBuf::from(env::var(name).unwrap());
    let began = Instant::now();
    let empty = remove_empty(&path("TEST_VAULT")).unwrap();
    if empty > 0 {
        println!("removed {empty} empty leftover");
    }
    let vault = OpenVault::open(
        &path("CRYPTOMATOR_CLI"),
        &path("TEST_VAULT"),
        PASSWORD,
        DRIVE,
    );
    println!("opened in {:.1} s", began.elapsed().as_secs_f32());
    vault.unwrap()
}

fn content(i: usize) -> Vec<u8> {
    let mut x = i as u32 + 1;
    (0..1_000_000 + i * 7919)
        .map(|_| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 24) as u8
        })
        .collect()
}

/// Returns the number of unfinished files, after removing them.
fn check(folder: &Path, finished: usize) -> usize {
    for i in 0..finished {
        let read = fs::read(folder.join(format!("{i}.pdf")));
        assert!(
            read.is_ok_and(|b| b == content(i)),
            "{i}.pdf is damaged or missing"
        );
    }
    let parts: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "part"))
        .collect();
    parts.iter().for_each(|p| fs::remove_file(p).unwrap());
    parts.len()
}

/// The encrypted files, as they stand on the disk.
fn stored(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .flat_map(|p| if p.is_dir() { stored(&p) } else { vec![p] })
        .collect()
}

/// Sets up the rare case of a crash between making a file and writing to it.
/// Opening the vault again must remove it.
fn leave_a_file_without_content() {
    let encrypted = PathBuf::from(env::var("TEST_VAULT").unwrap()).join("d");
    let before = stored(&encrypted);
    let mut vault = open();
    fs::write(vault.drive().join("Medical").join("cut.pdf.part"), "x").unwrap();
    assert!(vault.lock(WAIT).unwrap());
    vault.kill().unwrap();
    let new: Vec<_> = stored(&encrypted)
        .into_iter()
        .filter(|p| !before.contains(p))
        .collect();
    let [file] = new.as_slice() else {
        panic!("expected one new file: {new:?}")
    };
    fs::write(file, "").unwrap();
    let mut vault = open();
    assert!(!vault.drive().join("Medical").join("cut.pdf.part").exists());
    vault.kill().unwrap();
}

#[test]
fn fills_locks_and_survives_crashes() {
    let mut vault = open();
    let folder = vault.drive().join("Medical");
    fs::create_dir_all(&folder).unwrap();
    (0..5).for_each(|i| add(&folder, &format!("{i}.pdf"), &content(i)).unwrap());
    let began = Instant::now();
    let locked = vault.lock(WAIT).unwrap();
    println!(
        "locked: {locked}, {:.1} s, program ended: {}",
        began.elapsed().as_secs_f32(),
        vault.ended()
    );
    assert!(locked);
    vault.kill().unwrap();
    assert!(!folder.exists());

    leave_a_file_without_content();
    let mut finished = 5;
    let mut leftovers = 0;
    for round in 0..20 {
        let mut vault = open();
        leftovers += check(&folder, finished);
        let count = Arc::new(Mutex::new(finished));
        let (shared, to) = (count.clone(), folder.clone());
        let writer = std::thread::spawn(move || {
            for i in finished.. {
                if add(&to, &format!("{i}.pdf"), &content(i)).is_err() {
                    return;
                }
                *shared.lock().unwrap() = i + 1;
            }
        });
        std::thread::sleep(Duration::from_millis(100 + round * 47));
        vault.kill().unwrap();
        writer.join().unwrap();
        finished = *count.lock().unwrap();
        // Windows needs a moment to take the drive away.
        let began = Instant::now();
        while Path::new(DRIVE).exists() && began.elapsed() < WAIT {
            std::thread::sleep(Duration::from_millis(50));
        }
        println!(
            "crash {round}: drive gone after {:.1} s, {finished} files",
            began.elapsed().as_secs_f32()
        );
        assert!(!Path::new(DRIVE).exists());
    }

    let mut vault = open();
    leftovers += check(&folder, finished);
    println!("{finished} finished files are whole, {leftovers} unfinished ones were removed");
    assert!(vault.lock(WAIT).unwrap(), "locks after a crash too");
    vault.kill().unwrap();

    let mut vault = open();
    let held = fs::File::open(folder.join("0.pdf")).unwrap();
    println!(
        "locks while another program reads a file: {}",
        vault.lock(WAIT).unwrap()
    );
    drop(held);
    let _ = vault.kill();
}
