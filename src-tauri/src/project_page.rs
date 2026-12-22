//! What the Projects page asks of the engine.

use std::sync::Mutex;

use anyhow::{Result, anyhow};
use bigpace_engine::github;
use bigpace_engine::process::Cancel;
use bigpace_engine::projects::{self, Found, NewProject, Overrides, ProjectView, Trial, Tried};
use bigpace_engine::sandbox::WslSandbox;
use bigpace_engine::store;
use bigpace_engine::task::Checks;
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::{open_store, said};

#[tauri::command(async)]
pub fn project_views() -> Result<Vec<ProjectView>, String> {
    said(open_store().and_then(|store| projects::views(&store)))
}

/// Asks for a folder and looks at it. Nothing if the person changed their mind.
#[tauri::command(async)]
pub fn choose_project_folder(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<Found>, String> {
    let chosen = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose the project's folder")
        .blocking_pick_folder();
    let found = chosen.map(|folder| projects::inspect(&folder.into_path()?));
    said(found.transpose())
}

/// Returns the name it was added under.
#[tauri::command(async)]
pub fn add_project(new: NewProject) -> Result<String, String> {
    said((|| {
        let project = projects::build(new, &github::login)?;
        projects::add(&open_store()?, &project)?;
        Ok(project.name)
    })())
}

#[tauri::command(async)]
pub fn change_checks(name: String, checks: Checks) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_checks(&store, &name, checks)))
}

#[tauri::command(async)]
pub fn change_env_file(name: String, path: Option<String>) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_env_file(&store, &name, path)))
}

#[tauri::command(async)]
pub fn change_overrides(name: String, overrides: Overrides) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_overrides(&store, &name, overrides)))
}

/// "Run once". One at a time: they share a folder in the sandbox.
#[tauri::command(async)]
pub fn try_command(name: String, trial: Trial) -> Result<Tried, String> {
    static RUNNING: Mutex<()> = Mutex::new(());
    said((|| {
        let _turn = RUNNING
            .try_lock()
            .map_err(|_| anyhow!("another command is still running"))?;
        let project = open_store()?.project(&name)?;
        let sandbox = WslSandbox {
            temp: store::data_folder()?.join("temp"),
            cancel: Cancel::default(),
        };
        projects::try_command(&sandbox, &project, &trial)
    })())
}
