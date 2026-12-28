//! `bigpace ask`: chats about a project.

use std::path::Path;

use anyhow::{Result, bail, ensure};
use bigpace_engine::chat::{self, Turn};
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::process::Cancel;
use bigpace_engine::runtime;
use bigpace_engine::sandbox::Sandbox;
use bigpace_engine::store::{self, Store};
use bigpace_engine::task::{Effort, Model};
use bigpace_engine::worker;

pub(super) fn ask(
    store: &Store,
    data: &Path,
    project: &str,
    earlier: Option<u64>,
    model: Option<Model>,
    effort: Option<Effort>,
    text: String,
) -> Result<()> {
    let before = earlier.map(|id| store.chat(id)).transpose()?;
    if let Some(before) = &before {
        ensure!(
            before.project == project,
            "chat {} is about {}",
            before.id,
            before.project
        );
    }
    let message = chat::Message {
        chat: earlier,
        project: project.into(),
        model: model
            .or(before.as_ref().map(|chat| chat.model))
            .unwrap_or(Model::Opus),
        effort: effort
            .or(before.as_ref().map(|chat| chat.effort))
            .unwrap_or(Effort::Medium),
        text,
    };
    let logs = store::logs(data);
    let pending = chat::begin(store, &logs, message, worker::now())?;
    let id = pending.id;
    let cancel = Cancel::default();
    let sandbox = runtime::sandbox(data);
    let agent = ClaudeCli {
        cancel: cancel.clone(),
    };
    chat::answer(
        store,
        &sandbox,
        &agent,
        pending,
        &logs,
        &cancel,
        worker::now(),
    )?;
    match store.chat(id)?.turns.last() {
        Some(Turn::Agent { answer, tasks, .. }) => {
            println!("{answer}\n");
            for task in tasks {
                println!("Proposed task: {}\n  {}", task.title, task.description);
                for item in &task.done_when {
                    println!("  - {item}");
                }
            }
            println!("Go on with: bigpace ask {project} --chat {id} \"...\"");
        }
        Some(Turn::Failed { why }) => bail!("{why}"),
        _ => bail!("no answer was kept"),
    }
    Ok(())
}

pub(super) fn chats(
    store: &Store,
    sandbox: &dyn Sandbox,
    data: &Path,
    project: &str,
    list: bool,
    delete: Option<u64>,
) -> Result<()> {
    // an unknown name is a mistake, not a project without chats
    store.project(project)?;
    let logs = store::logs(data);
    if let Some(id) = delete {
        ensure!(
            store.chat(id)?.project == project,
            "{project} has no chat {id}"
        );
        chat::delete(store, sandbox, &logs, id)?;
        println!("Forgotten.");
        return Ok(());
    }
    ensure!(list, "ask a question");
    let rows = chat::rows(store, &logs, worker::now())?;
    let about: Vec<_> = rows.iter().filter(|row| row.project == project).collect();
    if about.is_empty() {
        println!("There is no chat about {project}.");
    }
    for row in about {
        println!("#{}  {}  ({})", row.id, row.title, row.time);
    }
    Ok(())
}
