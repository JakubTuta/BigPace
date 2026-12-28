//! A project as the app shows it, and its branches.

use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use serde::Serialize;

use super::Overrides;
use super::git;
use crate::checks::{self, Sources};
use crate::memory::{self, Suggestion};
use crate::newtask::{self, FinishOption};
use crate::settings::{self, Defaults};
use crate::store::Store;
use crate::task::{Checks, Gate, Project, Screen};

/// A project as its page shows it.
#[derive(Debug, Serialize)]
pub struct ProjectView {
    pub name: String,
    pub repo: PathBuf,
    pub base: String,
    pub github: Option<String>,
    /// The commands in use.
    pub checks: Checks,
    /// What the folder's files suggest now, and the file that says so.
    pub detected: Checks,
    pub sources: Sources,
    pub finishes: Vec<FinishOption>,
    /// The project's own choices.
    pub overrides: Overrides,
    /// What it would get from the app's settings instead.
    pub app: Defaults,
    /// The folder isn't where it was.
    pub missing: bool,
    pub env_file: Option<String>,
    pub gate: Gate,
    /// Agents may look things up outside the sandbox.
    pub lookup: bool,
    /// Its tasks run without confirmations, and their commands may reach the internet.
    pub trusted: bool,
    /// The connected servers, and whether its agents may use each.
    pub servers: Vec<ServerChoice>,
    /// What the person wrote for its agents.
    pub instructions: String,
    /// How agents use its app on screen.
    pub screen: Option<Screen>,
    /// The notes the app keeps about it, and when they were last written.
    pub memory: String,
    pub memory_updated: Option<String>,
    /// Ways to stop a mistake that happened again, waiting for the person.
    pub suggestions: Vec<Suggestion>,
    /// Branches of the folder, and the one "Merge into my integration branch" uses.
    pub branches: Vec<String>,
    pub dev_branch: Option<String>,
}

/// The branches tasks could start from: all but the ones tasks made.
pub(crate) fn branches(repo: &Path) -> Result<Vec<String>> {
    let list = git(
        repo,
        &["for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads"],
    )?;
    Ok(list
        .lines()
        .filter(|branch| !branch.starts_with("agent/t-"))
        .map(str::to_string)
        .collect())
}

/// Refuses a name that isn't exactly one of the folder's own branches. `rev-parse` would take
/// `main~1` for one.
pub(crate) fn ensure_branch(repo: &Path, branch: &str) -> Result<()> {
    let wanted = format!("refs/heads/{branch}");
    let list = git(repo, &["for-each-ref", "--format=%(refname)", "refs/heads"])?;
    ensure!(
        list.lines().any(|name| name == wanted),
        "there is no branch called {branch}"
    );
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct ServerChoice {
    pub name: String,
    /// How many of its tools are ticked in Settings.
    pub tools: usize,
    pub on: bool,
}

pub fn views(store: &Store) -> Result<Vec<ProjectView>> {
    let settings = store.settings()?;
    store
        .projects()?
        .into_iter()
        .map(|project| {
            let kept = store.memory(&project.name)?;
            let following = Project {
                finish: None,
                plan_first: None,
                max_rounds: None,
                ..project.clone()
            };
            let (detected, sources) = checks::detect(&project.repo);
            Ok(ProjectView {
                memory_updated: kept
                    .as_ref()
                    .filter(|kept| !kept.text.is_empty())
                    .map(|kept| store.when(kept.updated))
                    .transpose()?,
                memory: kept.map(|kept| kept.text).unwrap_or_default(),
                suggestions: memory::suggestions(store, &project.name)?,
                detected,
                sources,
                finishes: newtask::choices(&project),
                missing: !project.repo.is_dir(),
                app: settings::defaults(&following, &settings),
                overrides: Overrides {
                    finish: project.finish,
                    plan_first: project.plan_first,
                    max_rounds: project.max_rounds,
                    risky_paths: project.risky_paths,
                },
                gate: project.gate,
                lookup: project.lookup,
                trusted: project.trusted,
                instructions: project.instructions,
                screen: project.screen,
                servers: settings
                    .mcp_servers
                    .iter()
                    .map(|server| ServerChoice {
                        name: server.name.clone(),
                        tools: server.tools.len(),
                        on: project.servers.contains(&server.name),
                    })
                    .collect(),
                branches: branches(&project.repo).unwrap_or_default(),
                dev_branch: project.dev_branch,
                name: project.name,
                repo: project.repo,
                base: project.base,
                github: project.github,
                checks: project.checks,
                env_file: project.env_file,
            })
        })
        .collect()
}
