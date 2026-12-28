//! Finding out about a folder, and adding it as a project.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::branches;
use super::git;
use crate::checks::{self, Sources};
use crate::github;
use crate::store::Store;
use crate::task::{Check, Checks, Finish, Gate, Project};

/// The top folder of the repository `folder` is in. The sandbox checks out all of it, so this
/// is where the commands run.
pub(super) fn top(folder: &Path) -> Result<PathBuf> {
    let top = git(folder, &["rev-parse", "--show-toplevel"])
        .context("that folder is not in a git repository")?;
    Ok(std::path::absolute(top)?)
}

fn github_of(repo: &Path) -> Option<String> {
    git(repo, &["remote", "get-url", "origin"])
        .ok()
        .and_then(|url| github::repo_from_url(&url))
}

/// What a folder holds, before it is a project.
#[derive(Debug, Serialize)]
pub struct Found {
    pub repo: PathBuf,
    pub name: String,
    /// The branch tasks would start from: the one checked out.
    pub base: String,
    pub branches: Vec<String>,
    pub github: Option<String>,
    pub checks: Checks,
    /// The file each command was found in.
    pub sources: Sources,
}

pub fn inspect(folder: &Path) -> Result<Found> {
    let repo = top(folder)?;
    let branches = branches(&repo)?;
    ensure!(!branches.is_empty(), "the repository has no commits yet");
    let current = git(&repo, &["branch", "--show-current"])?;
    let (checks, sources) = checks::detect(&repo);
    Ok(Found {
        name: repo
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        base: if branches.contains(&current) {
            current
        } else {
            branches[0].clone()
        },
        branches,
        github: github_of(&repo),
        checks,
        sources,
        repo,
    })
}

#[derive(Debug, Deserialize)]
pub struct NewProject {
    pub repo: PathBuf,
    pub name: String,
    pub base: String,
    pub checks: Checks,
    /// None to follow the app's settings.
    pub finish: Option<Finish>,
    /// None for `dev/<login>`.
    pub dev_branch: Option<String>,
    /// What to do where there is no test command.
    #[serde(default)]
    pub gate: Gate,
}

/// Commands as they are kept: trimmed, without the empty ones.
pub(super) fn cleaned(checks: Checks, gate: Gate) -> Result<Checks> {
    let test = checks.test.trim().to_string();
    ensure!(
        !test.is_empty() || gate != Gate::Tests,
        "the project needs a test command"
    );
    Ok(Checks {
        setup: checks
            .setup
            .map(|command| command.trim().to_string())
            .filter(|command| !command.is_empty()),
        test,
        others: checks
            .others
            .into_iter()
            .map(|check| Check {
                name: check.name,
                command: check.command.trim().to_string(),
            })
            .filter(|check| !check.command.is_empty())
            .collect(),
    })
}

/// Checks what was asked for and reads the rest from the repository. Saves nothing. `login`
/// is asked for the GitHub user only if the integration branch needs naming after them.
pub fn build(new: NewProject, login: &dyn Fn() -> Result<String>) -> Result<Project> {
    let repo = top(&new.repo)?;
    let name = new.name.trim().to_string();
    ensure!(!name.is_empty(), "give the project a name");
    let base = new.base;
    git(
        &repo,
        &["rev-parse", "--verify", &format!("refs/heads/{base}")],
    )
    .with_context(|| format!("there is no branch called {base}"))?;
    // a test command, where there is one, is what tasks have to pass
    let gate = match new.checks.test.trim() {
        "" => new.gate,
        _ => Gate::Tests,
    };
    let checks = cleaned(new.checks, gate)?;

    let github = github_of(&repo);
    ensure!(
        github.is_some() || !new.finish.is_some_and(Finish::opens_pr),
        "pull requests need an origin on GitHub"
    );
    let dev_branch = match (&github, new.dev_branch) {
        (None, _) => None,
        (Some(_), Some(branch)) => Some(branch),
        (Some(_), None) => Some(format!(
            "dev/{}",
            login()
                .context("sign in to GitHub with: gh auth login")?
                .to_lowercase()
        )),
    };
    ensure!(
        dev_branch.as_ref() != Some(&base),
        "the integration branch can't be the base branch"
    );
    Ok(Project {
        author_name: git(&repo, &["config", "user.name"])
            .ok()
            .context("set git user.name for this repository")?,
        author_email: git(&repo, &["config", "user.email"])
            .ok()
            .context("set git user.email for this repository")?,
        name,
        base,
        checks,
        github,
        finish: new.finish,
        plan_first: None,
        max_rounds: None,
        dev_branch,
        env_file: None,
        gate,
        risky_paths: Vec::new(),
        lookup: false,
        servers: Vec::new(),
        instructions: String::new(),
        trusted: false,
        agreed: None,
        screen: None,
        repo,
    })
}

/// Windows doesn't tell names of folders apart by case.
fn folder_key(folder: &Path) -> String {
    folder.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// The project in this folder, if the folder is one.
pub fn in_folder(store: &Store, repo: &Path) -> Result<Option<Project>> {
    let projects = store.projects()?;
    Ok(projects
        .into_iter()
        .find(|project| folder_key(&project.repo) == folder_key(repo)))
}

/// The project of this name, if it is the one in this folder. The name on another folder, or
/// the folder under another name, is refused.
pub fn existing(store: &Store, name: &str, repo: &Path) -> Result<Option<Project>> {
    let mut found = None;
    for other in store.projects()? {
        let same_name = other.name.eq_ignore_ascii_case(name);
        let same_folder = folder_key(&other.repo) == folder_key(repo);
        ensure!(
            same_folder || !same_name,
            "there is already a project called {}",
            other.name
        );
        ensure!(
            same_name || !same_folder,
            "this folder is already the project {}",
            other.name
        );
        if same_name {
            found = Some(other);
        }
    }
    Ok(found)
}

/// Saves a new project. One that is already there is not replaced.
pub fn add(store: &Store, project: &Project) -> Result<()> {
    ensure!(
        existing(store, &project.name, &project.repo)?.is_none(),
        "there is already a project called {}",
        project.name
    );
    store.save_project(project)
}

/// A project that is added a second time, with what was chosen for it since it was first.
pub fn keeping(project: Project, before: &Project) -> Project {
    Project {
        // the name its tasks know it by
        name: before.name.clone(),
        env_file: before.env_file.clone(),
        risky_paths: before.risky_paths.clone(),
        lookup: before.lookup,
        servers: before.servers.clone(),
        instructions: before.instructions.clone(),
        trusted: before.trusted,
        agreed: before.agreed.clone(),
        screen: before.screen.clone(),
        plan_first: before.plan_first,
        max_rounds: before.max_rounds,
        ..project
    }
}

/// Reads each project's origin again: one may have got its GitHub remote since it was added.
/// `login` is asked for the GitHub user only where an integration branch needs naming.
pub fn refresh_remotes(store: &Store, login: &dyn Fn() -> Result<String>) -> Result<()> {
    for mut project in store.projects()? {
        let Some(github) = github_of(&project.repo) else {
            continue;
        };
        if project.github.as_ref() == Some(&github) {
            continue;
        }
        if project.github.is_none() && project.dev_branch.is_none() {
            // without a login, the branch can still be named on the project's page
            project.dev_branch = login()
                .ok()
                .map(|login| format!("dev/{}", login.to_lowercase()))
                .filter(|branch| *branch != project.base);
        }
        project.github = Some(github);
        store.save_project(&project)?;
    }
    Ok(())
}
