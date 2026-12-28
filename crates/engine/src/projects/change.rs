//! Changing how a project is worked on, and removing it.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::cleaned;
use super::git;
use crate::chat;
use crate::envfile;
use crate::newtask::{self};
use crate::sandbox::Sandbox;
use crate::screen;
use crate::settings::{self, MOST_ROUNDS};
use crate::state::State;
use crate::store::Store;
use crate::task::{Checks, Finish, Gate, Task};

/// Replaces the commands. Tasks in this project use them from their next step on.
pub fn change_checks(store: &Store, name: &str, checks: Checks) -> Result<()> {
    let mut project = store.project(name)?;
    if !checks.test.trim().is_empty() {
        project.gate = Gate::Tests;
    }
    project.checks = cleaned(checks, project.gate)?;
    store.save_project(&project)
}

/// Lets the project's agents search the web and read documentation, or stops that. It counts
/// from a task's next step on.
pub fn change_lookup(store: &Store, name: &str, on: bool) -> Result<()> {
    let mut project = store.project(name)?;
    project.lookup = on;
    store.save_project(&project)
}

/// Turning trust on turns looking things up on too: with the internet open to commands, keeping
/// documentation from the agents would guard nothing. Each can be turned off by itself after.
pub fn change_trusted(store: &Store, name: &str, on: bool) -> Result<()> {
    let mut project = store.project(name)?;
    project.trusted = on;
    project.lookup |= on;
    store.save_project(&project)
}

/// Replaces what the person wrote for the project's agents.
pub fn change_screen(store: &Store, name: &str, start: &str, address: &str) -> Result<()> {
    let mut project = store.project(name)?;
    project.screen = screen::cleaned(start, address)?;
    store.save_project(&project)
}

pub fn change_instructions(store: &Store, name: &str, written: &str) -> Result<()> {
    let mut project = store.project(name)?;
    project.instructions = settings::instructions(written)?;
    store.save_project(&project)
}

/// Adds what the person said, as a line of its own, to what the project's agents are told.
pub fn remember(store: &Store, name: &str, said: &str) -> Result<()> {
    let line = format!(
        "- {}",
        said.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    let kept = store.project(name)?.instructions;
    if line == "- " || kept.lines().any(|one| one == line) {
        return Ok(());
    }
    change_instructions(store, name, &format!("{kept}\n{line}"))
}

/// Lets the project's agents use a connected server's tools, or stops that.
pub fn change_server(store: &Store, name: &str, server: &str, on: bool) -> Result<()> {
    let mut project = store.project(name)?;
    project.servers.retain(|kept| kept != server);
    if on {
        let settings = store.settings()?;
        ensure!(
            settings.mcp_servers.iter().any(|one| one.name == server),
            "there is no server named {server}"
        );
        project.servers.push(server.into());
    }
    store.save_project(&project)
}

/// Changes where tasks start from, and the branch they can be merged into. Tasks that have
/// started keep what they started from.
pub fn change_branches(
    store: &Store,
    name: &str,
    base: &str,
    dev_branch: Option<String>,
) -> Result<()> {
    let mut project = store.project(name)?;
    git(
        &project.repo,
        &["rev-parse", "--verify", &format!("refs/heads/{base}")],
    )
    .with_context(|| format!("there is no branch called {base}"))?;
    let dev_branch = dev_branch
        .map(|branch| branch.trim().to_string())
        .filter(|branch| !branch.is_empty() && project.github.is_some());
    if let Some(branch) = &dev_branch {
        git(&project.repo, &["check-ref-format", "--branch", branch])
            .with_context(|| format!("{branch} can't be a branch's name"))?;
        ensure!(
            branch != base,
            "the integration branch can't be the base branch"
        );
    }
    project.base = base.into();
    project.dev_branch = dev_branch;
    // a choice that can no longer be done gives way to the app's
    let gone = newtask::choices(&project)
        .into_iter()
        .any(|choice| Some(choice.value) == project.finish && choice.unavailable.is_some());
    if gone {
        project.finish = None;
    }
    store.save_project(&project)
}

/// Forgets a project and its finished tasks. The folder and its branches are untouched.
pub fn remove(store: &Store, sandbox: &dyn Sandbox, name: &str) -> Result<()> {
    store.project(name)?;
    let tasks: Vec<Task> = store
        .tasks()?
        .into_iter()
        .filter(|task| task.project == name)
        .collect();
    let unfinished = tasks
        .iter()
        .filter(|task| {
            !matches!(
                task.state,
                State::Done | State::Merged | State::Stopped { .. } | State::TakenOver { .. }
            )
        })
        .count();
    ensure!(
        unfinished == 0,
        "tasks in {name} that aren't finished: {unfinished}. Stop or remove them first"
    );
    for task in tasks {
        // a folder left behind in the sandbox is no reason to keep the project
        let _ = sandbox.remove(&task.key());
        store.delete_task(task.id)?;
    }
    for chat in store.chats()? {
        if chat.project == name && chat.folder {
            let _ = sandbox.remove(&chat::folder(chat.id));
        }
    }
    store.delete_project(name)
}

/// Names the file of test values that tasks are given, or none.
pub fn change_env_file(store: &Store, name: &str, path: Option<String>) -> Result<()> {
    let mut project = store.project(name)?;
    project.env_file = match path.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(path) => {
            // refused here rather than when a task runs into it
            envfile::read(&project.repo, path)?;
            Some(envfile::clean(path)?)
        }
    };
    store.save_project(&project)
}

/// What a project chooses for itself. None follows the app's settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Overrides {
    pub finish: Option<Finish>,
    pub plan_first: Option<bool>,
    pub max_rounds: Option<u32>,
    /// Folders and files where a change is risky, on top of the app's risky areas.
    #[serde(default)]
    pub risky_paths: Vec<String>,
}

/// Paths as they are kept: from the top of the project, with forward slashes, each once.
fn paths(written: &[String]) -> Result<Vec<String>> {
    let mut paths: Vec<String> = Vec::new();
    for path in written {
        let path = path.trim().replace('\\', "/");
        let path = path.trim_start_matches("./").trim_matches('/');
        ensure!(
            path.chars().count() <= 200
                && !path.contains('`')
                && !path.chars().any(char::is_control),
            "{path} can't be a risky path"
        );
        if !path.is_empty() && !paths.iter().any(|other| other == path) {
            paths.push(path.into());
        }
    }
    ensure!(paths.len() <= 50, "at most 50 risky paths");
    Ok(paths)
}

/// Changes what new tasks in the project start with.
pub fn change_overrides(store: &Store, name: &str, overrides: Overrides) -> Result<()> {
    let mut project = store.project(name)?;
    if let Some(why) = newtask::choices(&project)
        .into_iter()
        .find(|choice| Some(choice.value) == overrides.finish)
        .and_then(|choice| choice.unavailable)
    {
        anyhow::bail!("that can't be chosen: {why}");
    }
    ensure!(
        overrides
            .max_rounds
            .is_none_or(|rounds| (1..=MOST_ROUNDS).contains(&rounds)),
        "a task has 1 to {MOST_ROUNDS} rounds"
    );
    project.finish = overrides.finish;
    project.plan_first = overrides.plan_first;
    project.max_rounds = overrides.max_rounds;
    project.risky_paths = paths(&overrides.risky_paths)?;
    store.save_project(&project)
}
