//! What the Projects page asks of the engine.

use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Context, Result, anyhow};
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::github;
use bigpace_engine::process::Cancel;
use bigpace_engine::projects::{
    self, Found, NewProject, Overrides, ProjectView, Scouted, Trial, Tried,
};
use bigpace_engine::screen::{self, TriedScreen};
use bigpace_engine::task::Checks;
use bigpace_engine::{memory, runtime, store, worker};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::{open_store, said};

#[tauri::command(async)]
pub fn project_views() -> Result<Vec<ProjectView>, String> {
    said((|| {
        let store = open_store()?;
        projects::refresh_remotes(&store, &github::login)?;
        projects::views(&store)
    })())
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

#[tauri::command(async)]
pub fn change_lookup(name: String, on: bool) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_lookup(&store, &name, on)))
}

#[tauri::command(async)]
pub fn change_trusted(name: String, on: bool) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_trusted(&store, &name, on)))
}

#[tauri::command(async)]
pub fn change_memory(name: String, text: String) -> Result<(), String> {
    said(open_store().and_then(|store| memory::change(&store, &name, &text, worker::now())))
}

/// Gives what to tell the person.
#[tauri::command(async)]
pub fn accept_suggestion(name: String, id: u64) -> Result<String, String> {
    said(open_store().and_then(|store| memory::accept(&store, &name, id)))
}

#[tauri::command(async)]
pub fn dismiss_suggestion(name: String, id: u64) -> Result<(), String> {
    said(open_store().and_then(|store| memory::dismiss(&store, &name, id)))
}

#[tauri::command(async)]
pub fn change_server(name: String, server: String, on: bool) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_server(&store, &name, &server, on)))
}

#[tauri::command(async)]
pub fn change_instructions(name: String, instructions: String) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_instructions(&store, &name, &instructions)))
}

#[tauri::command(async)]
pub fn change_branches(
    name: String,
    base: String,
    dev_branch: Option<String>,
) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_branches(&store, &name, &base, dev_branch)))
}

#[tauri::command(async)]
pub fn remove_project(name: String) -> Result<(), String> {
    said((|| {
        let sandbox = runtime::sandbox(&store::data_folder()?);
        projects::remove(&open_store()?, &sandbox, &name)
    })())
}

/// "Ask scout". One at a time: they share a folder in the sandbox.
#[tauri::command(async)]
pub fn scout_project(repo: PathBuf, base: String) -> Result<Scouted, String> {
    static RUNNING: Mutex<()> = Mutex::new(());
    said((|| {
        let _turn = RUNNING
            .try_lock()
            .map_err(|_| anyhow!("the scout is still reading another project"))?;
        let data = store::data_folder()?;
        let agent = ClaudeCli {
            cancel: Cancel::default(),
        };
        projects::scout(
            &open_store()?,
            &runtime::sandbox(&data),
            &agent,
            &repo,
            &base,
            &data.join("logs"),
        )
    })())
}

#[tauri::command(async)]
pub fn change_screen(name: String, start: String, address: String) -> Result<(), String> {
    said(open_store().and_then(|store| projects::change_screen(&store, &name, &start, &address)))
}

/// "Try it", with what is typed, saved or not. One at a time: they share a folder in the sandbox.
#[tauri::command(async)]
pub fn try_screen(name: String, start: String, address: String) -> Result<TriedScreen, String> {
    static RUNNING: Mutex<()> = Mutex::new(());
    said((|| {
        let _turn = RUNNING
            .try_lock()
            .map_err(|_| anyhow!("an app is still being tried"))?;
        let project = open_store()?.project(&name)?;
        let typed = screen::cleaned(&start, &address)?.context("Fill in both fields first.")?;
        let sandbox = runtime::sandbox(&store::data_folder()?);
        screen::try_out(&sandbox, &project, &typed)
    })())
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
        let sandbox = runtime::sandbox(&store::data_folder()?);
        projects::try_command(&sandbox, &project, &trial)
    })())
}
