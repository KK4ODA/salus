//! `salus-dev FOLDER UI_FOLDER PORT`: serves the window to a browser on this
//! machine, with the real core behind it. For invented records only.

use serde_json::{json, Value};
use std::{fs, path::PathBuf};
use tiny_http::{Header, Method, Response, Server};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, ui, port] = args.as_slice() else {
        eprintln!("salus-dev FOLDER UI_FOLDER PORT");
        std::process::exit(2)
    };
    let setup = salus_dev::set_up(&PathBuf::from(folder));
    let server = Server::http(format!("127.0.0.1:{port}")).expect("the port is free");
    println!("http://127.0.0.1:{port}");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Ok(mut request) = server.recv() {
                    let kind = |k: &str| Header::from_bytes("Content-Type", k).unwrap();
                    if *request.method() == Method::Post {
                        let mut body = String::new();
                        request.as_reader().read_to_string(&mut body).unwrap();
                        let args: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                        let name = request.url().trim_start_matches("/call/").to_string();
                        let answer = if name == "test:answer" {
                            let paths = args
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|p| p.as_str().unwrap().into());
                            setup.answers.next(paths.collect::<Vec<PathBuf>>());
                            json!({ "ok": null })
                        } else if name == "test:given" {
                            json!({ "ok": setup.answers.given() })
                        } else {
                            match setup.salus.call(&name, args) {
                                Ok(value) => json!({ "ok": value }),
                                Err(fault) => json!({ "fault": fault }),
                            }
                        };
                        let _ = request.respond(
                            Response::from_string(answer.to_string())
                                .with_header(kind("application/json")),
                        );
                        continue;
                    }
                    let name = request
                        .url()
                        .split('?')
                        .next()
                        .unwrap()
                        .trim_start_matches('/')
                        .to_string();
                    let name = if name.is_empty() { "index.html" } else { &name };
                    let kinds = [
                        ("html", "text/html"),
                        ("js", "text/javascript"),
                        ("css", "text/css"),
                        ("svg", "image/svg+xml"),
                        ("woff2", "font/woff2"),
                    ];
                    let ending = name.rsplit('.').next().unwrap_or_default();
                    let mime = kinds
                        .iter()
                        .find(|(e, _)| *e == ending)
                        .map_or("application/octet-stream", |k| k.1);
                    let _ = match fs::read(PathBuf::from(ui).join(name)) {
                        Ok(bytes) if !name.contains("..") => {
                            request.respond(Response::from_data(bytes).with_header(kind(mime)))
                        }
                        _ => request.respond(Response::from_string("").with_status_code(404)),
                    };
                }
            });
        }
    });
}
