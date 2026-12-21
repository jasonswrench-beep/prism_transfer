//! The Prism Transfer window. It calls the engine and holds no format logic.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .run(tauri::generate_context!())
        .expect("Prism Transfer could not start its window");
}
