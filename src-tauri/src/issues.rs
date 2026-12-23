//! What the screens ask of GitHub: issues, and comments on a pull request.

use bigpace_engine::comments::{self, Shown};
use bigpace_engine::github::{self, Gh};
use bigpace_engine::inbox::{self, Draft, Inbox};

use crate::{open_in_explorer, open_store, said};

#[tauri::command(async)]
pub fn read_inbox() -> Result<Inbox, String> {
    said(open_store().and_then(|store| inbox::list(&store, None, &github::assigned_issues)))
}

#[tauri::command(async)]
pub fn read_issue(project: String, number: u64) -> Result<Draft, String> {
    said(open_store().and_then(|store| inbox::draft(&store, &project, number, &github::issue)))
}

#[tauri::command(async)]
pub fn open_issue(project: String, number: u64) -> Result<(), String> {
    said(
        open_store()
            .and_then(|store| inbox::address(&store, &project, number))
            .and_then(|address| open_in_explorer(&address)),
    )
}

#[tauri::command(async)]
pub fn read_comments(id: u64) -> Result<Vec<Shown>, String> {
    said(open_store().and_then(|store| comments::list(&store, &Gh, id)))
}

#[tauri::command(async)]
pub fn send_comments(id: u64, chosen: Vec<String>, tests: bool) -> Result<(), String> {
    said(open_store().and_then(|store| comments::send(&store, &Gh, id, &chosen, tests)))
}
