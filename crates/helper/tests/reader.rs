//! Hostile files, and a reader that has turned hostile. Needs an administrator,
//! because the reader is installed under Program Files as the real one will be.
#![cfg(windows)]

use salus_sandbox::{run, End, Outcome, Spec};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    net::TcpListener,
    path::PathBuf,
    sync::OnceLock,
    time::{Duration, Instant},
};

const CONTAINER: &str = "Salus.Reader.Test";
const MEMORY: usize = 512 << 20;
const TIME: Duration = Duration::from_secs(20);

fn installed() -> &'static PathBuf {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| {
        let folder = PathBuf::from("C:\\Program Files\\Salus Reader Test");
        fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("salus-reader.exe");
        let named = |name| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
        // Built with its `attack` feature.
        fs::copy(named("SALUS_READER"), &exe).unwrap();
        let library = named("PDFIUM_LIBRARY");
        fs::copy(library, folder.join("pdfium.dll")).unwrap();
        exe
    })
}

fn start(args: &[&str], input: Vec<u8>, isolated: bool, time: Duration) -> Outcome {
    let spec = Spec {
        exe: installed(),
        args: args.iter().map(|a| a.to_string()).collect(),
        container: isolated.then_some(CONTAINER),
        memory: isolated.then_some(MEMORY),
        children: !isolated,
        environment: false,
        network: false,
        time,
        max_output: 4 << 20,
    };
    run(spec, input).unwrap()
}

/// Joins numbered objects into a PDF with a correct cross-reference table.
fn pdf(objects: &[Vec<u8>], trailer: &str) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut table = String::new();
    for (i, body) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
    }
    let (at, n) = (out.len(), objects.len() + 1);
    write!(
        out,
        "xref\n0 {n}\n0000000000 65535 f \n{table}trailer\n<</Size {n} /Root 1 0 R {trailer}>>\nstartxref\n{at}\n%%EOF"
    )
    .unwrap();
    out
}

fn stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<<{dictionary} /Length {}>>\nstream\n", data.len()).into_bytes();
    out.extend(data);
    out.extend(b"\nendstream");
    out
}

fn page(catalog: &str, page: &str, content: Vec<u8>, extra: Vec<Vec<u8>>) -> Vec<u8> {
    let mut objects = vec![
        format!("<</Type/Catalog/Pages 2 0 R {catalog}>>").into_bytes(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R {page}>>").into_bytes(),
        content,
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".to_vec(),
    ];
    objects.extend(extra);
    pdf(&objects, "")
}

const NORMAL: &str = "/MediaBox[0 0 612 792]/Resources<</Font<</F 5 0 R>>>>";
const TEXT: &[u8] = b"BT /F 18 Tf 72 700 Td (Potassium 4.2 mmol/L) Tj ET";

fn good() -> Vec<u8> {
    page("", NORMAL, stream("", TEXT), vec![])
}

fn assert_reads_normally() {
    let out = start(&["pdf", "text"], good(), true, TIME);
    let text = String::from_utf8_lossy(&out.output).into_owned();
    assert_eq!(out.end, End::Exited(0), "{text}");
    assert_eq!(text, r#"["Potassium 4.2 mmol/L"]"#);
    let drawn = start(&["pdf", "page", "0", "900"], good(), true, TIME);
    assert_eq!(drawn.end, End::Exited(0));
    assert!(drawn.output[4..].starts_with(b"\x89PNG"));
    println!("ordinary file: read, {} MB", out.peak_memory >> 20);
}

#[test]
fn hostile_files_end_quickly_and_harm_nothing() {
    assert_reads_normally();
    let zeros = {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        let block = vec![b' '; 1 << 20];
        (0..1500).for_each(|_| z.write_all(&block).unwrap());
        z.finish().unwrap()
    };
    let action = |a: &str| {
        page(
            &format!("/OpenAction {a}"),
            NORMAL,
            stream("", TEXT),
            vec![],
        )
    };
    let own_form = "/MediaBox[0 0 612 792]/Resources<</XObject<</X 6 0 R>>>>";
    let form = stream(
        "/Type/XObject/Subtype/Form/BBox[0 0 612 792]/Resources<</XObject<</X 6 0 R>>>>",
        b"/X Do /X Do",
    );
    let mut nested = b"%PDF-1.7\n1 0 obj\n".to_vec();
    nested.extend(vec![b'['; 5_000_000]);
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("empty", vec![]),
        (
            "random bytes",
            (0..100_000u32)
                .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
                .collect(),
        ),
        ("cut in half", good()[..good().len() / 2].to_vec()),
        (
            "1.5 GB packed into 1.5 MB",
            page("", NORMAL, stream("/Filter/FlateDecode", &zeros), vec![]),
        ),
        (
            "page tree that contains itself",
            pdf(
                &[
                    b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
                    b"<</Type/Pages/Kids[2 0 R 2 0 R]/Count 9>>".to_vec(),
                ],
                "",
            ),
        ),
        (
            "claims two billion pages",
            pdf(
                &[
                    b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
                    b"<</Type/Pages/Kids[]/Count 2147483647>>".to_vec(),
                ],
                "",
            ),
        ),
        (
            "page 1 km wide",
            page(
                "",
                "/MediaBox[0 0 2834645 2834645]/Resources<</Font<</F 5 0 R>>>>",
                stream("", TEXT),
                vec![],
            ),
        ),
        (
            "drawing that contains itself",
            page("", own_form, stream("", b"/X Do"), vec![form]),
        ),
        ("five million open brackets", nested),
        ("starts a program", action("<</S/Launch/F(cmd.exe)>>")),
        (
            "runs a script",
            action("<</S/JavaScript/JS(app.launchURL('https://example.com'))>>"),
        ),
        (
            "opens a website",
            action("<</S/URI/URI(https://example.com)>>"),
        ),
    ];
    for (name, bytes) in files {
        for task in [&["pdf", "text"][..], &["pdf", "page", "0", "1600"]] {
            let began = Instant::now();
            let out = start(task, bytes.clone(), true, TIME);
            let took = began.elapsed();
            println!(
                "{name}, {}: {:?}, {:.1} s, {} MB, {}",
                task[1],
                out.end,
                took.as_secs_f32(),
                out.peak_memory >> 20,
                String::from_utf8_lossy(&out.output)
                    .chars()
                    .take(90)
                    .collect::<String>()
                    .trim()
            );
            assert!(took < TIME + Duration::from_secs(5), "{name}");
            assert!(out.peak_memory <= MEMORY, "{name}");
        }
    }
    assert_reads_normally();
}

#[test]
fn a_reader_under_attack_reaches_nothing() {
    let folder = PathBuf::from(std::env::var("USERPROFILE").unwrap()).join("Documents");
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("salus-invented-record.txt");
    fs::write(&file, "invented").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let parent = std::process::id().to_string();
    let args = [
        "attack",
        file.to_str().unwrap(),
        folder.to_str().unwrap(),
        &parent,
        &port,
    ];
    let tries = |isolated| -> Vec<(String, bool)> {
        let out = start(&args, vec![], isolated, Duration::from_secs(90));
        assert_eq!(out.end, End::Exited(0));
        String::from_utf8(out.output)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .map(|v| {
                (
                    v["try"].as_str().unwrap().into(),
                    v["worked"].as_bool().unwrap(),
                )
            })
            .collect()
    };
    let (open, isolated) = (tries(false), tries(true));
    fs::remove_file(&file).unwrap();
    println!("{:32} {:>8} {:>8}", "attempt", "open", "isolated");
    for ((what, a), (_, b)) in open.iter().zip(&isolated) {
        println!("{what:32} {a:>8} {b:>8}");
    }
    // Without isolation everything works, so a refusal below is the isolation's doing.
    let refused: Vec<_> = open.iter().filter(|t| !t.1).collect();
    assert!(
        refused.is_empty(),
        "these attempts prove nothing: {refused:?}"
    );
    let reached: Vec<_> = isolated.iter().filter(|t| t.1).collect();
    assert!(reached.is_empty(), "{reached:?}");
}

#[test]
fn a_reader_that_never_ends_is_stopped() {
    let out = start(&["attack", "hang"], vec![], true, Duration::from_secs(3));
    assert_eq!(out.end, End::TimedOut);
    let out = start(&["attack", "flood"], vec![], true, TIME);
    assert_eq!(out.end, End::TooMuchOutput);
}
