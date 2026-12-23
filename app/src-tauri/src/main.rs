//! The Prism Transfer window. It calls the engine and holds no format logic.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use transfer_engine::session::{problem, Session};

const RELEASES: &str = "https://github.com/jasonswrench-beep/prism_transfer/releases";

/// Every command of the engine. The work runs off the window's thread, so the window never freezes.
#[tauri::command]
async fn call(session: tauri::State<'_, Arc<Session>>, cmd: String, args: Value) -> Result<Value, Value> {
    let s = session.inner().clone();
    tauri::async_runtime::spawn_blocking(move || s.call(&cmd, args))
        .await
        .map_err(|_| json!({ "kind": "failed", "choice": null, "message": "Something went wrong inside Prism Transfer. Your file is unchanged. Close the program and try again." }))?
        .map_err(|e| problem(&e))
}

/// The files the computer asked the program to open, until the window takes them.
struct Opened(Mutex<Vec<String>>);

/// The files the program was started with. A saved transfer opens ready to run, and never runs by itself.
#[tauri::command]
fn startup(opened: tauri::State<'_, Opened>) -> Vec<String> {
    std::mem::take(&mut *opened.0.lock().unwrap_or_else(|e| e.into_inner()))
}

fn arguments() -> Vec<String> {
    std::env::args_os().skip(1).filter_map(|a| std::path::absolute(a).ok()).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).collect()
}

fn started(r: std::io::Result<std::process::Child>, what: &str) -> Result<(), Value> {
    r.map(drop).map_err(|e| json!({ "kind": "failed", "choice": null, "message": format!("{what} could not be opened: {e}") }))
}

/// Shows the last new file in its folder. The window cannot name another place.
#[tauri::command]
fn reveal(session: tauri::State<'_, Arc<Session>>) -> Result<(), Value> {
    let Some(p) = session.made() else { return Ok(()) };
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer.exe");
        if p.is_dir() {
            c.arg(&p);
        } else {
            // Explorer reads its own command line: the path goes in quotes after the comma. A Windows path holds no quotes.
            c.raw_arg(format!("/select,\"{}\"", p.display()));
        }
        c.spawn()
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg("-R").arg(&p).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(&p)).spawn();
    started(r, "The folder")
}

/// Check for updates: the download page opens in the browser. The program itself makes no connection.
#[tauri::command]
fn releases() -> Result<(), Value> {
    #[cfg(windows)]
    let r = std::process::Command::new("rundll32.exe").args(["url.dll,FileProtocolHandler", RELEASES]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(RELEASES).spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(RELEASES).spawn();
    started(r, "The download page")
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Arc::new(Session::default()))
        .manage(Opened(Mutex::new(arguments())))
        .invoke_handler(tauri::generate_handler![call, startup, reveal, releases])
        .build(tauri::generate_context!())
        .expect("Prism Transfer could not start its window")
        .run(|_app, _event| {
            // A Mac names a file opened from the Finder in an event, also while the program is already open.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                use tauri::{Emitter, Manager};
                let files = urls.iter().filter_map(|u| u.to_file_path().ok()).filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned());
                _app.state::<Opened>().0.lock().unwrap_or_else(|e| e.into_inner()).extend(files);
                let _ = _app.emit("opened", ());
            }
        });
}
