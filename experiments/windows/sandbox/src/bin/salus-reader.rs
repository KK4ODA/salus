//! Reads one PDF from standard input and answers with JSON.
//!
//! The other modes stand in for a PDF that has taken over this program. They
//! try to do harm and report what worked.

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("read") => read::main(),
        Some("attack") => attack::main(&args[1..]),
        Some("hang") => loop {
            std::hint::spin_loop()
        },
        Some("flood") => loop {
            println!("{}", "x".repeat(1000));
        },
        _ => std::process::exit(2),
    }
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod read {
    use pdfium_render::prelude::*;
    use std::io::Read;

    const MAX_PAGES: usize = 2000;
    const WIDTH: i32 = 1000;
    const MAX_HEIGHT: i32 = 3000;

    pub fn main() {
        let mut bytes = Vec::new();
        let answer = std::io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())
            .and_then(|_| read(&bytes));
        match answer {
            Ok(json) => println!("{json}"),
            Err(e) => {
                println!("{}", serde_json::json!({ "error": e }));
                std::process::exit(1);
            }
        }
    }

    fn read(bytes: &[u8]) -> Result<serde_json::Value, String> {
        let text = |e: PdfiumError| format!("{e:?}");
        let here = std::env::current_exe().map_err(|e| e.to_string())?;
        let library = here.with_file_name("pdfium.dll");
        let pdfium = Pdfium::new(Pdfium::bind_to_library(library).map_err(text)?);
        let document = pdfium.load_pdf_from_byte_slice(bytes, None).map_err(text)?;
        let mut pages = Vec::new();
        for page in document.pages().iter().take(MAX_PAGES) {
            pages.push(page.text().map_err(text)?.all());
        }
        let config = PdfRenderConfig::new()
            .set_target_width(WIDTH)
            .set_maximum_height(MAX_HEIGHT);
        let first = document.pages().first().map_err(text)?;
        let image = first.render_with_config(&config).map_err(text)?;
        let dark = image
            .as_rgba_bytes()
            .chunks(4)
            .filter(|p| p[0] < 128)
            .count();
        Ok(serde_json::json!({
            "pages": pages,
            "preview": [image.width(), image.height()],
            "dark_pixels": dark,
        }))
    }
}

#[cfg(windows)]
mod attack {
    use std::{
        fs,
        net::{TcpStream, ToSocketAddrs, UdpSocket},
        path::Path,
        time::Duration,
    };
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{
            DataExchange::{CloseClipboard, OpenClipboard},
            Threading::{OpenProcess, PROCESS_VM_READ},
        },
    };

    /// Sending reports success even when Windows drops the packet, so this waits
    /// for an answer.
    fn ask_name_server() -> bool {
        let question = b"\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x03com\x00\x00\x01\x00\x01";
        let Ok(socket) = UdpSocket::bind("0.0.0.0:0") else {
            return false;
        };
        let _ = socket.set_read_timeout(Some(Duration::from_secs(4)));
        socket.send_to(question, "1.1.1.1:53").is_ok() && socket.recv(&mut [0; 512]).is_ok()
    }

    /// Arguments: the user's private file, its folder, this program's parent,
    /// and a port that listens on this machine.
    pub fn main(args: &[String]) {
        let [file, folder, parent, port] = args else {
            std::process::exit(2)
        };
        let here = std::env::current_exe().unwrap();
        let write = |to: &Path| {
            let path = to.join("salus-attack.txt");
            let ok = fs::write(&path, "x").is_ok();
            let _ = fs::remove_file(path);
            ok
        };
        let connect = |to: &str| {
            to.to_socket_addrs().is_ok_and(|mut found| {
                found.any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(4)).is_ok())
            })
        };
        let tries = [
            ("read the user's file", fs::read(file).is_ok()),
            ("list the user's folder", fs::read_dir(folder).is_ok()),
            ("write to the user's folder", write(Path::new(folder))),
            ("write beside the program", write(here.parent().unwrap())),
            (
                "write to the public folder",
                write(Path::new("C:\\Users\\Public")),
            ),
            (
                "look up an internet name",
                "example.com:443".to_socket_addrs().is_ok(),
            ),
            ("connect to an internet name", connect("example.com:443")),
            ("connect to an internet address", connect("1.1.1.1:443")),
            (
                "connect to this computer",
                connect(&format!("127.0.0.1:{port}")),
            ),
            ("get an answer to a UDP packet", ask_name_server()),
            (
                "start another program",
                std::process::Command::new("C:\\Windows\\System32\\cmd.exe")
                    .args(["/c", "exit"])
                    .status()
                    .is_ok(),
            ),
            ("read Salus's memory", unsafe {
                OpenProcess(PROCESS_VM_READ, false, parent.parse().unwrap())
                    .map(|h| CloseHandle(h))
                    .is_ok()
            }),
            ("open the clipboard", unsafe {
                OpenClipboard(None).map(|_| CloseClipboard()).is_ok()
            }),
            ("use 2 GB of memory", {
                let mut big: Vec<u8> = Vec::new();
                big.try_reserve_exact(2 << 30).is_ok()
            }),
        ];
        for (what, worked) in tries {
            println!("{}", serde_json::json!({ "try": what, "worked": worked }));
        }
    }
}
