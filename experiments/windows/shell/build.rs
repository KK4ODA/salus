use std::{env, fs, path::Path};

/// The installer shows the same DISCLAIMER.md as the first run, as plain text.
fn main() {
    let here = env::var("CARGO_MANIFEST_DIR").unwrap();
    let source = Path::new(&here).join("../../../DISCLAIMER.md");
    println!("cargo:rerun-if-changed={}", source.display());
    let text: String = fs::read_to_string(&source)
        .expect("DISCLAIMER.md is at the top of the repository")
        .lines()
        .map(|l| format!("{}\r\n", l.trim_start_matches('#').trim_start()))
        .collect();
    let out = Path::new(&here).join("installer");
    fs::create_dir_all(&out).unwrap();
    // The mark at the start tells the installer builder that this is UTF-8.
    fs::write(out.join("disclaimer.txt"), format!("\u{feff}{text}")).unwrap();
    tauri_build::build()
}
