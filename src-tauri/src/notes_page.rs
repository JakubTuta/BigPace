//! What the Notes page asks for, and writing notes at their times.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError, TryLockError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::github;
use bigpace_engine::notes::{self, Automatic, Entry, Kind, Outside, Told, Written};
use bigpace_engine::process::Cancel;
use bigpace_engine::settings::Settings;
use bigpace_engine::worker::now;
use bigpace_engine::{runtime, store};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::{notify, open_in_explorer, open_store, said};

/// How often it is looked whether a note is due.
const EVERY: Duration = Duration::from_secs(30);

/// Held while a note is being written: they share a folder in the sandbox.
static WRITING: Mutex<()> = Mutex::new(());

/// Where notes go unless Settings says otherwise: `dev-notes` in Documents, wherever Windows
/// keeps that.
pub fn documents(app: &AppHandle) -> Result<PathBuf> {
    app.path()
        .document_dir()
        .context("Windows didn't say where Documents is")
}

fn folder(app: &AppHandle, settings: &Settings) -> Result<PathBuf> {
    Ok(notes::folder(&settings.notes, &documents(app)?))
}

fn current_folder(app: &AppHandle) -> Result<PathBuf> {
    folder(app, &open_store()?.settings()?)
}

/// Writes one note. The caller holds `WRITING`.
fn write(app: &AppHandle, kind: Kind, replace: bool) -> Result<Written> {
    let data = store::data_folder()?;
    let store = open_store()?;
    let folder = folder(app, &store.settings()?)?;
    let sandbox = runtime::sandbox(&data);
    let agent = ClaudeCli {
        cancel: Cancel::default(),
    };
    let outside = Outside {
        sandbox: &sandbox,
        agent: &agent,
        pulls: &github::my_pulls,
    };
    notes::write(&store, &outside, kind, &data, &folder, now(), replace)
}

#[tauri::command(async)]
pub fn list_notes(app: AppHandle) -> Result<Vec<Entry>, String> {
    said(current_folder(&app).and_then(|folder| notes::list(&folder)))
}

#[tauri::command(async)]
pub fn read_note(app: AppHandle, kind: Kind, date: String) -> Result<String, String> {
    said(current_folder(&app).and_then(|folder| notes::read(&folder, kind, &date)))
}

#[tauri::command(async)]
pub fn save_note(
    app: AppHandle,
    kind: Kind,
    date: String,
    seen: String,
    text: String,
) -> Result<(), String> {
    said(current_folder(&app).and_then(|folder| notes::save(&folder, kind, &date, &seen, &text)))
}

/// The buttons of the Notes page. One that is there already is replaced only with `replace`.
#[tauri::command(async)]
pub fn write_note(app: AppHandle, kind: Kind, replace: bool) -> Result<Written, String> {
    said((|| {
        let _turn = match WRITING.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(broken)) => broken.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(anyhow!("another note is still being written"));
            }
        };
        write(&app, kind, replace)
    })())
}

#[tauri::command(async)]
pub fn open_notes_folder(app: AppHandle) -> Result<(), String> {
    said((|| {
        let folder = current_folder(&app)?;
        std::fs::create_dir_all(&folder).context("could not make the notes folder")?;
        open_in_explorer(&folder.to_string_lossy())
    })())
}

/// Asks for a folder. Nothing if the person changed their mind.
#[tauri::command(async)]
pub fn choose_notes_folder(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<PathBuf>, String> {
    let chosen = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Choose the folder for notes")
        .blocking_pick_folder();
    said(chosen.map(|folder| Ok(folder.into_path()?)).transpose())
}

fn tick(app: &AppHandle, schedule: &mut Automatic) -> Result<()> {
    let store = open_store()?;
    let settings = store.settings()?.notes;
    let told = schedule.tick(&store, &settings, now(), &mut |kind| {
        let _turn = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        write(app, kind, false)
    })?;
    for one in told {
        match one {
            Told::Ready(kind) => {
                let title = format!("Your {} note is ready", kind.name());
                notify::show(app, &title, "It's on the Notes page.");
                let _ = app.emit("note-written", ());
            }
            Told::Failed(kind, why) => {
                let title = format!("Couldn't write the {} note", kind.name());
                notify::show(app, &title, &why);
            }
        }
    }
    Ok(())
}

/// Writes notes at their times for as long as the app runs.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let mut schedule = Automatic::default();
        loop {
            if let Err(error) = tick(&app, &mut schedule) {
                crate::log_error(&format!("{error:#}"));
            }
            thread::sleep(EVERY);
        }
    });
}
