//! Adding a project and changing how it is checked, for the command line and the app.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::agent::{AgentRunner, Reach};
use crate::chat;
use crate::checks::{self, Sources};
use crate::envfile;
use crate::errand::{self, Brief, Errand};
use crate::git::Repo;
use crate::github;
use crate::memory::{self, Suggestion};
use crate::models::Role;
use crate::newtask::{self, FinishOption};
use crate::pipeline::one_command;
use crate::process::{self, Cancel, capture};
use crate::sandbox::{Profile, Sandbox};
use crate::screen;
use crate::settings::{self, Defaults, MOST_ROUNDS};
use crate::state::State;
use crate::store::Store;
use crate::task::{Check, Checks, Finish, Gate, Project, Screen, Task};
use crate::tools;
use crate::worker::now;

/// The sandbox folder commands are tried in. Task folders are called `t-<number>`.
const TRIAL: &str = "try";

/// Every git question here is answered from disk.
const LIMIT: Duration = Duration::from_secs(60);

/// Git on the user's own repository.
pub(crate) fn git(folder: &Path, args: &[&str]) -> Result<String> {
    let mut command = process::command("git");
    command.arg("-C").arg(folder).args(args);
    let (finished, stdout) = capture(command, b"", LIMIT, &Cancel::default())?;
    ensure!(finished.ok(), "{}", finished.stderr.trim());
    Ok(String::from_utf8_lossy(&stdout).trim().to_string())
}

/// The top folder of the repository `folder` is in. The sandbox checks out all of it, so this
/// is where the commands run.
fn top(folder: &Path) -> Result<PathBuf> {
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
fn cleaned(checks: Checks, gate: Gate) -> Result<Checks> {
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

/// One command to try out, after the setup it relies on. Without a command, the setup alone.
#[derive(Debug, Deserialize)]
pub struct Trial {
    pub setup: Option<String>,
    pub command: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Tried {
    pub passed: bool,
    /// The end of what it printed, or of what went wrong before it.
    pub output: String,
}

/// Runs a command once in the sandbox, on a fresh copy of the base branch, as a task would.
pub fn try_command(sandbox: &dyn Sandbox, project: &Project, trial: &Trial) -> Result<Tried> {
    let given = |command: &Option<String>| {
        command
            .as_deref()
            .map(str::trim)
            .filter(|command| !command.is_empty())
            .map(str::to_string)
    };
    let (setup, command) = (given(&trial.setup), given(&trial.command));
    ensure!(
        setup.is_some() || command.is_some(),
        "there is no command to run"
    );
    in_trial(sandbox, project, TRIAL, || {
        run_trial(sandbox, TRIAL, setup.as_deref(), command.as_deref())
    })
}

/// Runs `then` with a fresh copy of the base branch in the sandbox folder `folder`, with the
/// file of test values a task would have, and removes the folder afterwards.
pub(crate) fn in_trial<T>(
    sandbox: &dyn Sandbox,
    project: &Project,
    folder: &str,
    then: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let start = format!("refs/heads/{}", project.base);
    let env = match &project.env_file {
        Some(path) => Some((path, envfile::read(&project.repo, path)?)),
        None => None,
    };
    sandbox.create(folder, &project.repo, &start, "try")?;
    let done = env
        .map_or(Ok(()), |(path, content)| {
            sandbox.put(folder, path, &content)
        })
        .and_then(|()| then());
    // whatever it left goes, and a failure to tidy up must not hide the result
    let _ = sandbox.remove(folder);
    done
}

pub(crate) fn run_trial(
    sandbox: &dyn Sandbox,
    folder: &str,
    setup: Option<&str>,
    command: Option<&str>,
) -> Result<Tried> {
    let ended = |passed, output: &str| {
        Ok(Tried {
            passed,
            output: checks::tail(output).to_string(),
        })
    };
    let repo = Repo {
        sandbox,
        task: folder.into(),
        keep_out: Vec::new(),
    };
    let head = repo.head()?;
    let wanted = tools::wanted(&|file| repo.show(&head, file));
    if !wanted.is_empty() {
        let got = sandbox.tools(folder, &wanted)?;
        if !got.ok {
            return ended(false, &got.output);
        }
    }
    if let Some(setup) = setup {
        let ran = sandbox.run(folder, Profile::Setup, setup)?;
        if command.is_none() {
            return ended(ran.ok, &ran.output);
        }
        if !ran.ok {
            return ended(false, &format!("Setup failed:\n{}", ran.output));
        }
    }
    let ran = sandbox.run(folder, Profile::Checks, command.unwrap_or_default())?;
    ended(ran.ok, &ran.output)
}

/// The sandbox folder the scout reads; apart from the one commands are tried in.
const SCOUT: &str = "scout";

/// What the scout suggests. The person confirms the commands before anything uses them.
#[derive(Debug, Serialize)]
pub struct Scouted {
    pub checks: Checks,
    /// What it went by, in its words.
    pub why: String,
    /// How to use the app on screen, if it is one that shows.
    pub screen: Option<Screen>,
}

#[derive(Deserialize)]
struct ScoutAnswer {
    setup: Option<String>,
    test: Option<String>,
    lint: Option<String>,
    typecheck: Option<String>,
    build: Option<String>,
    start: Option<String>,
    address: Option<String>,
    #[serde(default)]
    why: String,
}

/// Has an agent read a fresh copy of the base branch and suggest the check commands.
pub fn scout(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    repo: &Path,
    base: &str,
    logs: &Path,
) -> Result<Scouted> {
    let repo = top(repo)?;
    let errand = Errand {
        role: Role::Scout,
        folder: SCOUT,
        repo: &repo,
        start: &format!("refs/heads/{base}"),
        log: logs.join(SCOUT).join("scout.jsonl"),
        reach: Reach::default(),
        own: None,
        memory: None,
        choice: None,
        schema: None,
    };
    let asked = "Find the commands that set up, test, lint, type-check and build this project.";
    let done: errand::Done<ScoutAnswer> =
        errand::run(store, sandbox, agent, now(), errand, &mut |_| {
            Ok(Brief {
                prompt: asked.into(),
                trusted: "HEAD".into(),
            })
        })?;
    let answer = done.answer;
    let others = [
        ("lint", answer.lint),
        ("typecheck", answer.typecheck),
        ("build", answer.build),
    ];
    Ok(Scouted {
        checks: Checks {
            setup: one_command(answer.setup),
            test: one_command(answer.test).unwrap_or_default(),
            others: others
                .into_iter()
                .filter_map(|(name, command)| {
                    Some(Check {
                        name: name.into(),
                        command: one_command(command)?,
                    })
                })
                .collect(),
        },
        why: answer.why.chars().take(400).collect(),
        // a suggestion that wouldn't be accepted is none
        screen: screen::cleaned(
            &answer.start.unwrap_or_default(),
            &answer.address.unwrap_or_default(),
        )
        .ok()
        .flatten(),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::pipeline::tests::LocalSandbox;

    fn repository() -> (tempfile::TempDir, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().join("thing");
        fs::create_dir_all(repo.join("src")).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        git(&repo, &["config", "user.name", "Me"]).unwrap();
        git(&repo, &["config", "user.email", "me@example.com"]).unwrap();
        fs::write(repo.join("package.json"), r#"{"scripts":{"test":"x"}}"#).unwrap();
        fs::write(repo.join("src/a.js"), "").unwrap();
        git(&repo, &["add", "-A"]).unwrap();
        git(&repo, &["commit", "-qm", "start"]).unwrap();
        (folder, repo)
    }

    fn new(found: Found) -> NewProject {
        NewProject {
            repo: found.repo,
            name: found.name,
            base: found.base,
            checks: found.checks,
            finish: None,
            dev_branch: None,
            gate: Default::default(),
        }
    }

    fn no_login() -> Result<String> {
        anyhow::bail!("not on GitHub")
    }

    #[test]
    fn a_folder_inside_a_repository_is_added_as_the_repository_once() {
        let (folder, repo) = repository();
        let found = inspect(&repo.join("src")).unwrap();
        assert_eq!(found.name, "thing");
        assert_eq!(found.base, "main");
        assert_eq!(found.checks.test, "npm test");
        assert_eq!(found.sources["test"], "package.json");

        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let project = build(new(found), &no_login).unwrap();
        assert_eq!(project.finish, None);
        add(&store, &project).unwrap();
        let mut again = project.clone();
        assert!(add(&store, &again).is_err());
        again.name = "other".into();
        assert!(add(&store, &again).is_err());
        assert!(!views(&store).unwrap()[0].missing);
    }

    #[test]
    fn a_github_remote_added_later_is_noticed() {
        let (folder, repo) = repository();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        add(
            &store,
            &build(new(inspect(&repo).unwrap()), &no_login).unwrap(),
        )
        .unwrap();

        let login = || Ok("Me".to_string());
        refresh_remotes(&store, &login).unwrap();
        assert_eq!(store.project("thing").unwrap().github, None);
        git(
            &repo,
            &["remote", "add", "origin", "https://github.com/me/thing.git"],
        )
        .unwrap();
        refresh_remotes(&store, &login).unwrap();
        let project = store.project("thing").unwrap();
        assert_eq!(project.github.as_deref(), Some("me/thing"));
        assert_eq!(project.dev_branch.as_deref(), Some("dev/me"));
    }

    #[test]
    fn adding_a_project_again_keeps_what_was_chosen_for_it() {
        let (folder, repo) = repository();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let first = build(new(inspect(&repo).unwrap()), &no_login).unwrap();
        add(&store, &first).unwrap();
        let chosen = Overrides {
            max_rounds: Some(5),
            risky_paths: vec!["src".into()],
            ..Overrides::default()
        };
        change_overrides(&store, "thing", chosen).unwrap();

        let found = inspect(&repo).unwrap();
        let before = existing(&store, "Thing", &found.repo).unwrap().unwrap();
        let again = keeping(build(new(found), &no_login).unwrap(), &before);
        assert_eq!(
            (again.max_rounds, again.risky_paths),
            (Some(5), vec!["src".into()])
        );
        assert_eq!(
            in_folder(&store, &first.repo).unwrap().unwrap().name,
            "thing"
        );
        // the name is taken: it is not for a project in another folder
        let (_other, elsewhere) = repository();
        assert!(existing(&store, "thing", &elsewhere).is_err());
        assert!(existing(&store, "another", &first.repo).is_err());
    }

    #[test]
    fn commands_are_tidied_and_a_project_keeps_its_test_command() {
        let (folder, repo) = repository();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let project = build(new(inspect(&repo).unwrap()), &no_login).unwrap();
        add(&store, &project).unwrap();

        let mut checks = project.checks.clone();
        checks.setup = Some("  ".into());
        checks.test = " npm run unit ".into();
        change_checks(&store, "thing", checks.clone()).unwrap();
        let saved = store.project("thing").unwrap().checks;
        assert_eq!((saved.setup, saved.test.as_str()), (None, "npm run unit"));
        checks.test.clear();
        assert!(change_checks(&store, "thing", checks).is_err());
        let pull_request = Overrides {
            finish: Some(Finish::PullRequest),
            ..Overrides::default()
        };
        assert!(change_overrides(&store, "thing", pull_request).is_err());
    }

    #[test]
    fn a_command_is_tried_on_a_copy_that_is_removed_afterwards() {
        let (folder, repo) = repository();
        let project = build(new(inspect(&repo).unwrap()), &no_login).unwrap();
        let sandbox = LocalSandbox::new(folder.path().join("sandbox"));
        let tried = try_command(
            &sandbox,
            &project,
            &Trial {
                setup: None,
                command: Some("npm test".into()),
            },
        )
        .unwrap();
        assert!(tried.passed);
        assert_eq!(sandbox.removed(), [TRIAL]);
        let nothing = Trial {
            setup: None,
            command: Some(" ".into()),
        };
        assert!(try_command(&sandbox, &project, &nothing).is_err());
    }
}
