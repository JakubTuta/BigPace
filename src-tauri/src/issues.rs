//! What the screens ask about GitHub issues.

use bigpace_engine::github;
use bigpace_engine::inbox::{self, Draft, Inbox};

use crate::{open_in_browser, open_store, said};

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
            .and_then(|address| open_in_browser(&address)),
    )
}
