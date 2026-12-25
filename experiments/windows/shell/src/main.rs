#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod disclaimer;
#[cfg(feature = "probe")]
mod probe;

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

/// Keeps the window's own browser engine off the network. A firewall rule for
/// Salus does not cover it, because the engine is a separate, shared program.
pub const NO_NETWORK: &str = "--proxy-server=http://127.0.0.1:1 \
    --proxy-bypass-list=<-loopback> \
    --host-resolver-rules=\"MAP * ~NOTFOUND\" \
    --force-webrtc-ip-handling-policy=disable_non_proxied_udp \
    --disable-background-networking \
    --disable-component-update \
    --disable-features=msSmartScreenProtection,msWebOOUI,msPdfOOUI";

#[derive(serde::Serialize)]
struct Start {
    text: String,
    accepted_at: Option<String>,
}

// The local folder is used because Windows gives a container its own. The roaming
// folder is refused there.
#[tauri::command]
fn start(app: AppHandle) -> Result<Start, String> {
    let folder = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    Ok(Start {
        text: disclaimer::text(),
        accepted_at: disclaimer::accepted(&folder).map(|a| a.accepted_at),
    })
}

#[tauri::command]
fn accept(app: AppHandle) -> Result<(), String> {
    let folder = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
    let now = OffsetDateTime::now_utc()
        .replace_nanosecond(0)
        .map_err(|e| e.to_string())?;
    let now = now.format(&Rfc3339).map_err(|e| e.to_string())?;
    disclaimer::accept(&folder, now).map_err(|e| e.to_string())
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0)
}

fn main() {
    #[cfg(feature = "probe")]
    if probe::run_if_asked() {
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![start, accept, quit])
        .setup(|app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Salus")
                .inner_size(900.0, 640.0)
                .min_inner_size(480.0, 480.0)
                .additional_browser_args(NO_NETWORK)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Salus could not open its window");
}
