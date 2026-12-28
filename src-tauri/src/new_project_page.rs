//! The New project screens, under Projects: an idea, the agent's questions, then the plan.

use std::env;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;

use anyhow::Context;
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::github::{self, Gh};
use bigpace_engine::newproject::{self, Chosen, Form, Pending, View};
use bigpace_engine::process::Cancel;
use bigpace_engine::{runtime, store, worker};
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::{open_store, said};

/// How to stop the run that is going.
static STOP: LazyLock<Mutex<Option<Cancel>>> = LazyLock::new(Mutex::default);

fn stop() -> MutexGuard<'static, Option<Cancel>> {
    STOP.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command(async)]
pub fn read_new_project() -> Result<View, String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        let home = env::home_dir().context("there is no home folder")?;
        newproject::view(&open_store()?, &logs, &home)
    })())
}

/// Takes the draft's next step in the background: the page watches for what comes of it.
fn run(pending: Pending) {
    let cancel = Cancel::default();
    *stop() = Some(cancel.clone());
    thread::spawn(move || {
        let done = (|| {
            let data = store::data_folder()?;
            let store = open_store()?;
            let mut sandbox = runtime::sandbox(&data);
            sandbox.cancel = cancel.clone();
            let agent = ClaudeCli {
                cancel: cancel.clone(),
            };
            newproject::run(
                &store,
                &sandbox,
                &agent,
                pending,
                &data,
                &cancel,
                worker::now(),
            )
        })();
        // only the database can fail here; the page then offers the step again
        if let Err(error) = done
            && let Ok(data) = store::data_folder()
        {
            runtime::log(&data, &format!("new project: {error:#}"));
        }
    });
}

#[tauri::command(async)]
pub fn start_new_project(form: Form) -> Result<(), String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        run(newproject::begin(&open_store()?, &logs, form)?);
        Ok(())
    })())
}

#[tauri::command(async)]
pub fn answer_new_project(answers: Vec<String>) -> Result<(), String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        run(newproject::reply(&open_store()?, &logs, answers)?);
        Ok(())
    })())
}

#[tauri::command(async)]
pub fn stop_new_project() {
    if let Some(cancel) = stop().as_ref() {
        cancel.set();
    }
}

#[tauri::command(async)]
pub fn back_new_project() -> Result<(), String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        newproject::back(&open_store()?, &logs)
    })())
}

#[tauri::command(async)]
pub fn discard_new_project() -> Result<(), String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        newproject::discard(&open_store()?, &logs)
    })())
}

/// Returns the new project's name.
#[tauri::command(async)]
pub fn create_new_project(chosen: Chosen) -> Result<String, String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        newproject::create(&open_store()?, &Gh, &github::login, &logs, chosen)
    })())
}

/// Asks for the folder new projects go in. Nothing if the person changed their mind.
#[tauri::command(async)]
pub fn choose_parent_folder(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<PathBuf>, String> {
    let chosen = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose the folder new projects go in")
        .blocking_pick_folder();
    said(chosen.map(|folder| Ok(folder.into_path()?)).transpose())
}
