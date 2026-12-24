//! Questions about a project, asked from its page. An agent reads the code; nothing is changed.

use std::sync::{Mutex, TryLockError};

use anyhow::anyhow;
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::process::Cancel;
use bigpace_engine::questions::{self, Question};
use bigpace_engine::store::{self, Store};
use bigpace_engine::{runtime, worker};
use serde::Serialize;

use crate::{open_store, said};

/// Held while a question is being answered: they share a folder in the sandbox.
static ASKING: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
pub struct Asked {
    #[serde(flatten)]
    question: Question,
    /// When it was asked, as the person reads it.
    when: String,
}

fn shown(store: &Store, question: Question) -> anyhow::Result<Asked> {
    Ok(Asked {
        when: store.date_and_time(question.at)?,
        question,
    })
}

#[tauri::command(async)]
pub fn read_questions(project: String) -> Result<Vec<Asked>, String> {
    said(open_store().and_then(|store| {
        let questions = store.questions(&project)?;
        questions
            .into_iter()
            .map(|question| shown(&store, question))
            .collect()
    }))
}

#[tauri::command(async)]
pub fn ask_question(project: String, question: String) -> Result<Asked, String> {
    said((|| {
        let _turn = match ASKING.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(broken)) => broken.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(anyhow!("another question is still being answered"));
            }
        };
        let data = store::data_folder()?;
        let store = open_store()?;
        let sandbox = runtime::sandbox(&data);
        let agent = ClaudeCli {
            cancel: Cancel::default(),
        };
        let logs = data.join("logs");
        let answered = questions::ask(
            &store,
            &sandbox,
            &agent,
            &project,
            &question,
            &logs,
            worker::now(),
        )?;
        shown(&store, answered)
    })())
}

#[tauri::command(async)]
pub fn delete_question(id: u64) -> Result<(), String> {
    said(open_store().and_then(|store| store.delete_question(id)))
}
