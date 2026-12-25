use salus_core::{About, Fault, Salus};
use salus_link::{Event, Pipe};
use serde_json::Value;
use std::{
    fs::File,
    os::windows::io::FromRawHandle,
    path::PathBuf,
    sync::{mpsc, Arc},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use windows::Win32::{
    Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT},
    System::Console::{
        GetStdHandle, SetStdHandle, STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    },
};

/// The container has no way to the network. These settings also keep the browser
/// engine from trying.
const NO_NETWORK: &str = "--proxy-server=http://127.0.0.1:1 \
    --proxy-bypass-list=<-loopback> \
    --host-resolver-rules=\"MAP * ~NOTFOUND\" \
    --force-webrtc-ip-handling-policy=disable_non_proxied_udp \
    --disable-background-networking \
    --disable-component-update \
    --disable-features=msSmartScreenProtection,msWebOOUI,msPdfOOUI";

/// Takes one of the two pipes to the helper. Nothing else may write to it by
/// accident, and the web view's own programs may not inherit it.
fn take(which: STD_HANDLE) -> File {
    unsafe {
        let handle = GetStdHandle(which).expect("the helper gives two pipes");
        let _ = SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
        let _ = SetStdHandle(which, HANDLE::default());
        File::from_raw_handle(handle.0)
    }
}

/// Keeps an open archive out of screenshots, unless the person turned that off.
fn protect(app: &AppHandle, salus: &Salus) {
    let hide = salus.is_open()
        && salus
            .call("settings", Value::Null)
            .is_ok_and(|s| s["hide_window"] == true);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_content_protected(hide);
    }
}

fn say_locked(app: &AppHandle, salus: &Salus) {
    let _ = app.emit("locked", ());
    protect(app, salus);
}

#[tauri::command]
async fn call(
    app: AppHandle,
    salus: State<'_, Arc<Salus>>,
    name: String,
    args: Value,
) -> Result<Value, Fault> {
    let salus = salus.inner().clone();
    // Reading documents and stretching passwords take a while.
    tauri::async_runtime::spawn_blocking(move || {
        let result = salus.call(&name, args);
        let opens = ["create", "unlock", "recover", "restore"];
        if opens.contains(&name.as_str()) || ["lock", "change_setting"].contains(&name.as_str()) {
            protect(&app, &salus);
        }
        result
    })
    .await
    .unwrap_or(Err(Fault::Outside(salus_link::Trouble::Failed)))
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0)
}

pub fn run() {
    let (tell, events) = mpsc::channel();
    let host = Pipe::new(
        take(STD_INPUT_HANDLE),
        take(STD_OUTPUT_HANDLE),
        move |event| {
            let _ = tell.send(event);
        },
    );
    // Windows points this at the container's own folder.
    let local = std::env::var_os("LOCALAPPDATA").expect("a container has a folder");
    let folder = PathBuf::from(local).join("Salus");
    let about = About {
        contained: salus_sandbox::contained(),
        synthetic: false,
    };
    let web = folder.join("window");
    let salus = Arc::new(
        Salus::new(folder.join("archive"), Arc::new(host), about)
            .expect("a container may write to its folder"),
    );

    tauri::Builder::default()
        .manage(salus.clone())
        .invoke_handler(tauri::generate_handler![call, quit])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Salus")
                .inner_size(1320.0, 840.0)
                .min_inner_size(960.0, 600.0)
                .prevent_overflow()
                .center()
                .data_directory(web)
                .incognito(true)
                .additional_browser_args(NO_NETWORK)
                .build()?;
            let (app, salus) = (app.handle().clone(), salus.clone());
            let (idle_app, idle) = (app.clone(), salus.clone());
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(5));
                if idle.lock_if_idle() {
                    say_locked(&idle_app, &idle);
                }
            });
            std::thread::spawn(move || {
                while let Ok(Some(Event::Lock)) = events.recv() {
                    salus.lock("locked_windows");
                    say_locked(&app, &salus);
                }
                // The window can do nothing useful without its helper.
                salus.lock("closed");
                app.exit(1);
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                window.state::<Arc<Salus>>().lock("closed");
            }
        })
        .run(tauri::generate_context!())
        .expect("Salus could not open its window");
}
