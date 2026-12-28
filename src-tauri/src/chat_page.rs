//! The Chat page: conversations about a project, answered one message at a time.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;

use bigpace_engine::chat::{self, Message, Pending, Row, View};
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::process::Cancel;
use bigpace_engine::{runtime, store, worker};
use serde::Serialize;

use crate::{open_store, said};

/// How to stop each chat that is being answered.
static STOPS: LazyLock<Mutex<HashMap<u64, Cancel>>> = LazyLock::new(Mutex::default);

fn stops() -> MutexGuard<'static, HashMap<u64, Cancel>> {
    STOPS.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command(async)]
pub fn read_chats() -> Result<Vec<Row>, String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        chat::rows(&open_store()?, &logs, worker::now())
    })())
}

#[tauri::command(async)]
pub fn read_chat(id: u64) -> Result<View, String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        chat::view(&open_store()?, &logs, id)
    })())
}

/// Answers in the background: the page watches for the answer.
fn answer(pending: Pending, cancel: Cancel) {
    let id = pending.id;
    thread::spawn(move || {
        let answered = (|| {
            let data = store::data_folder()?;
            let store = open_store()?;
            let mut sandbox = runtime::sandbox(&data);
            // Stop ends an installation too
            sandbox.cancel = cancel.clone();
            let agent = ClaudeCli {
                cancel: cancel.clone(),
            };
            let logs = data.join("logs");
            chat::answer(
                &store,
                &sandbox,
                &agent,
                pending,
                &logs,
                &cancel,
                worker::now(),
            )
        })();
        // only the database can fail here; the page then shows a message with no answer
        if let Err(error) = answered
            && let Ok(data) = store::data_folder()
        {
            runtime::log(&data, &format!("chat {id}: {error:#}"));
        }
        stops().remove(&id);
    });
}

/// Keeps a message and starts answering it. Gives the chat's number.
#[tauri::command(async)]
pub fn send_message(message: Message) -> Result<u64, String> {
    said((|| {
        let logs = store::data_folder()?.join("logs");
        let pending = chat::begin(&open_store()?, &logs, message, worker::now())?;
        let id = pending.id;
        let cancel = Cancel::default();
        stops().insert(id, cancel.clone());
        answer(pending, cancel);
        Ok(id)
    })())
}

#[tauri::command(async)]
pub fn stop_chat(id: u64) {
    if let Some(cancel) = stops().get(&id) {
        cancel.set();
    }
}

#[tauri::command(async)]
pub fn delete_chat(id: u64) -> Result<(), String> {
    said((|| {
        let data = store::data_folder()?;
        let logs = data.join("logs");
        chat::delete(&open_store()?, &runtime::sandbox(&data), &logs, id)
    })())
}

#[derive(Serialize)]
pub struct Started {
    id: u64,
    title: String,
}

#[tauri::command(async)]
pub fn start_proposal(chat: u64, turn: usize, index: usize) -> Result<Started, String> {
    said((|| {
        let task = chat::start(&open_store()?, chat, turn, index)?;
        Ok(Started {
            id: task.id,
            title: task.title,
        })
    })())
}

/// Gives how many tasks were made.
#[tauri::command(async)]
pub fn start_proposals(chat: u64, turn: usize) -> Result<usize, String> {
    said(open_store().and_then(|store| chat::start_all(&store, chat, turn)))
}

/// Notes which task New task made of a proposal.
#[tauri::command(async)]
pub fn link_proposal(chat: u64, turn: usize, index: usize, task: u64) -> Result<(), String> {
    said(open_store().and_then(|store| chat::link(&store, chat, turn, index, task)))
}
