//! The Big Pace desktop app: screens over the engine. Everything it decides is decided there.

// no console window behind the app
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use bigpace_engine::actions;
use bigpace_engine::detail::{self, Detail, Kind};
use bigpace_engine::github::Gh;
use bigpace_engine::newtask::{self, NewTask, ProjectOptions};
use bigpace_engine::overview::{self, Overview};
use bigpace_engine::process;
use bigpace_engine::runtime::{self, PARALLEL};
use bigpace_engine::store::{self, Store};
use bigpace_engine::worker::now;
use serde::Serialize;

/// How long before looking again whether the app should be the one working on tasks.
const WORKER_RETRY: Duration = Duration::from_secs(5);

fn open_store() -> Result<Store> {
    Store::open(&store::database(&store::data_folder()?))
}

fn said<T>(result: Result<T>) -> Result<T, String> {
    result.map_err(|error| format!("{error:#}"))
}

/// What the task list shows. Off the main thread, so a busy database never freezes the screens.
#[tauri::command(async)]
fn overview() -> Result<Overview, String> {
    said(open_store().and_then(|store| overview::overview(&store, now())))
}

#[tauri::command(async)]
fn new_task_options() -> Result<Vec<ProjectOptions>, String> {
    said(open_store().and_then(|store| newtask::options(&store)))
}

/// Why GitHub won't merge by itself in a project, if it won't.
#[tauri::command(async)]
fn auto_merge_refusal(project: String) -> Result<Option<String>, String> {
    said(open_store().and_then(|store| newtask::auto_merge_refusal(&store, &Gh, &project)))
}

#[derive(Serialize)]
struct Created {
    id: u64,
    title: String,
}

#[tauri::command(async)]
fn create_task(new: NewTask) -> Result<Created, String> {
    said(
        open_store()
            .and_then(|store| newtask::create(&store, new))
            .map(|task| Created {
                id: task.id,
                title: task.title,
            }),
    )
}

/// What the main panel shows for one task.
#[tauri::command(async)]
fn detail(id: u64) -> Result<Detail, String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        detail::detail(&open_store()?, &logs, id, now())
    })())
}

/// A button of the main panel. Returns what to tell the person, if anything.
#[tauri::command(async)]
fn act(id: u64, kind: Kind, text: String, seen: String) -> Result<String, String> {
    said((|| {
        let store = open_store()?;
        if kind == Kind::OpenPr {
            open_pr(&store, id)?;
            return Ok(String::new());
        }
        // Stop and pause need to know whether a worker is on tasks, and to keep one from
        // starting on this one while it is changed.
        let lock = match kind {
            Kind::Stop | Kind::Pause => store::try_lock(&store::data_folder()?)?,
            _ => None,
        };
        actions::perform(&store, &Gh, lock.is_none(), id, kind, &text, &seen)
    })())
}

/// Opens the task's pull request in the browser. The screens name a task, never an address.
fn open_pr(store: &Store, id: u64) -> Result<()> {
    let pr = store.task(id)?.pr.context("there is no pull request")?;
    ensure!(
        pr.url.starts_with("https://github.com/"),
        "not a GitHub address: {}",
        pr.url
    );
    // Through Explorer: a browser started as our own child would close with the app.
    process::command("explorer")
        .arg(&pr.url)
        .spawn()
        .context("could not open the browser")?;
    Ok(())
}

/// Works on queued tasks while the app is open. If `bigpace work` already does, waits its turn.
fn work() {
    thread::spawn(|| {
        loop {
            let worked = store::data_folder()
                .and_then(|data| runtime::drive(&data, PARALLEL, true, &|_| {}, &|_, _| {}));
            if let Err(error) = worked {
                eprintln!("{error:#}");
            }
            thread::sleep(WORKER_RETRY);
        }
    });
}

fn main() {
    tauri::Builder::default()
        .setup(|_| {
            work();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            overview,
            detail,
            act,
            new_task_options,
            auto_merge_refusal,
            create_task
        ])
        .run(tauri::generate_context!())
        .expect("could not start Big Pace");
}
