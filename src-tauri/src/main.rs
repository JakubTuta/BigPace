//! The Big Pace desktop app: screens over the engine. Everything it decides is decided there.

// no console window behind the app
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bigpace_engine::overview::{self, Overview};
use bigpace_engine::store::{self, Store};
use bigpace_engine::worker::now;

/// What the task screens show. Off the main thread, so a busy database never freezes them.
#[tauri::command(async)]
fn overview() -> Result<Overview, String> {
    let read = || -> anyhow::Result<Overview> {
        let store = Store::open(&store::database(&store::data_folder()?))?;
        overview::overview(&store, now())
    };
    read().map_err(|error| format!("{error:#}"))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![overview])
        .run(tauri::generate_context!())
        .expect("could not start Big Pace");
}
