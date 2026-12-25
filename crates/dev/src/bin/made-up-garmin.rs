//! `made-up-garmin FILE FIRST_DAY LAST_DAY`: writes an account export with
//! invented measurements, in the shape of Garmin's.

use salus_dev::garmin::{day, export};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, first, last] = args.as_slice() else {
        eprintln!("made-up-garmin FILE FIRST_DAY LAST_DAY");
        std::process::exit(2)
    };
    let days = day(first).expect("a day")..=day(last).expect("a day");
    std::fs::write(file, export(days)).expect("the file can be written");
}
