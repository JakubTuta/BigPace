//! Reviews you owe: the pull requests that wait for you, and drafting a review of one. Nothing
//! here writes to GitHub.

use std::sync::{Mutex, TryLockError};

use anyhow::anyhow;
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::github::{self, Gh};
use bigpace_engine::inbox;
use bigpace_engine::process::Cancel;
use bigpace_engine::reviews::{self, Draft, Outside, Waitings};
use bigpace_engine::store::{self, Store};
use bigpace_engine::{runtime, worker};
use serde::Serialize;

use crate::{open_in_explorer, open_store, said};

/// Held while a review is being drafted: they share a folder in the sandbox.
static DRAFTING: Mutex<()> = Mutex::new(());

#[derive(Serialize)]
pub struct Shown {
    draft: Draft,
    /// When it was made, as the person reads it.
    made: String,
    /// What the Copy button copies.
    text: String,
}

fn shown(store: &Store, draft: Draft) -> anyhow::Result<Shown> {
    Ok(Shown {
        made: store.clock(draft.at)?,
        text: draft.text(),
        draft,
    })
}

#[tauri::command(async)]
pub fn read_reviews() -> Result<Waitings, String> {
    said(open_store().and_then(|store| reviews::list(&store, &github::review_requests)))
}

#[tauri::command(async)]
pub fn read_review(project: String, number: u64) -> Result<Option<Shown>, String> {
    said(open_store().and_then(|store| {
        let draft = store.review(&project, number)?;
        draft.map(|draft| shown(&store, draft)).transpose()
    }))
}

#[tauri::command(async)]
pub fn draft_review(project: String, number: u64) -> Result<Shown, String> {
    said((|| {
        let _turn = match DRAFTING.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(broken)) => broken.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(anyhow!("another review is still being drafted"));
            }
        };
        let data = store::data_folder()?;
        let store = open_store()?;
        let sandbox = runtime::sandbox(&data);
        let agent = ClaudeCli {
            cancel: Cancel::default(),
        };
        let outside = Outside {
            sandbox: &sandbox,
            agent: &agent,
            forge: &Gh,
        };
        let logs = data.join("logs");
        let draft = reviews::draft(&store, &outside, &project, number, &logs, worker::now())?;
        shown(&store, draft)
    })())
}

#[tauri::command(async)]
pub fn open_review(project: String, number: u64) -> Result<(), String> {
    said(
        open_store()
            .and_then(|store| inbox::pull_address(&store, &project, number))
            .and_then(|address| open_in_explorer(&address)),
    )
}
