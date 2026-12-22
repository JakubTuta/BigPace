//! The Big Pace desktop app.

// no console window behind the app
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("could not start Big Pace");
}
