//! Comments on a task's pull request. They are never sent to agents by themselves: the person
//! reads them and chooses.

use anyhow::{Context, Result, ensure};
use serde::Serialize;

use crate::commands;
use crate::github::{Comment, Forge};
use crate::publish;
use crate::store::Store;

#[derive(Debug, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub comment: Comment,
    /// Already given to the agents.
    pub sent: bool,
}

pub fn list(store: &Store, forge: &dyn Forge, id: u64) -> Result<Vec<Shown>> {
    let task = store.task(id)?;
    let project = store.project(&task.project)?;
    let pr = task.pr.as_ref().context("there is no pull request")?;
    let said = forge.comments(project.on_github()?, pr.number)?;
    Ok(said
        .into_iter()
        .map(|comment| Shown {
            sent: task.sent_comments.contains(&comment.id),
            comment,
        })
        .collect())
}

/// The screens name comments; their words are read from GitHub again, not taken from a screen.
pub fn send(
    store: &Store,
    forge: &dyn Forge,
    id: u64,
    chosen: &[String],
    tests: bool,
) -> Result<()> {
    ensure!(!chosen.is_empty(), "no comment is chosen");
    let said = list(store, forge, id)?;
    let mut comments = Vec::new();
    for wanted in chosen {
        let found = said.iter().find(|shown| shown.comment.id == *wanted);
        let found = found.context("that comment is no longer on the pull request")?;
        ensure!(!found.sent, "that comment was sent already");
        comments.push(found.comment.clone());
    }
    store.by_you(|| commands::send_comments(store, id, &comments, tests))?;
    // GitHub must not merge what is about to change
    publish::disarm(store, forge, id)
}
