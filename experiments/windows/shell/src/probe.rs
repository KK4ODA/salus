//! Tries to reach the internet from the program and from its window, as if both
//! had been taken over. `--probe NAME DATA_FOLDER open|closed`

use std::{
    net::{TcpStream, ToSocketAddrs},
    time::Duration,
};
use tauri::{AppHandle, WebviewUrl, WebviewWindowBuilder};

#[tauri::command]
fn report(what: String, result: String) {
    println!(
        "{}",
        serde_json::json!({ "from": "window", "try": what, "result": result })
    );
}

#[tauri::command]
fn finish(app: AppHandle) {
    app.exit(0)
}

pub fn run_if_asked() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [flag, name, folder, network] = args.as_slice() else {
        return false;
    };
    if flag != "--probe" {
        return false;
    }
    let result = "example.com:443"
        .to_socket_addrs()
        .and_then(|mut a| a.next().ok_or(std::io::ErrorKind::NotFound.into()))
        .and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(5)));
    let result = result.map_or_else(|e| e.to_string(), |_| "reached".into());
    println!(
        "{}",
        serde_json::json!({ "from": "program", "try": "connect", "result": result })
    );

    let args = if network == "closed" {
        super::NO_NETWORK
    } else {
        ""
    };
    let page = format!("probe.html?{name}");
    let folder = std::path::PathBuf::from(folder);
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![report, finish])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "probe", WebviewUrl::App(page.into()))
                .data_directory(folder)
                .additional_browser_args(args)
                .build()?;
            println!(
                "{}",
                serde_json::json!({ "from": "program", "try": "open window", "result": "opened" })
            );
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the probe window could not open");
    true
}
