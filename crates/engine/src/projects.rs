//! Adding a project and changing how it is checked, for the command line and the app.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::checks::{self, Sources};
use crate::envfile;
use crate::git::Repo;
use crate::github;
use crate::newtask::{self, FinishOption};
use crate::process::{self, Cancel, capture};
use crate::sandbox::{Profile, Sandbox};
use crate::settings::{self, Defaults, MOST_ROUNDS};
use crate::store::Store;
use crate::task::{Check, Checks, Finish, Project};
use crate::tools;

/// The sandbox folder commands are tried in. Task folders are called `t-<number>`.
const TRIAL: &str = "try";

/// Every git question here is answered from disk.
const LIMIT: Duration = Duration::from_secs(60);

/// Git on the user's own repository.
fn git(folder: &Path, args: &[&str]) -> Result<String> {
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
    let branches: Vec<String> = git(
        &repo,
        &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
    )?
    .lines()
    .map(str::to_string)
    .collect();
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
}

/// Commands as they are kept: trimmed, without the empty ones.
fn cleaned(checks: Checks) -> Result<Checks> {
    let test = checks.test.trim().to_string();
    ensure!(!test.is_empty(), "the project needs a test command");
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
    let checks = cleaned(new.checks)?;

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
            .context("set git user.name for this repository")?,
        author_email: git(&repo, &["config", "user.email"])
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
        repo,
    })
}

/// Saves a new project. One that is already there is not replaced.
pub fn add(store: &Store, project: &Project) -> Result<()> {
    // Windows doesn't tell names of folders apart by case
    let key = |folder: &Path| folder.to_string_lossy().replace('/', "\\").to_lowercase();
    for other in store.projects()? {
        ensure!(
            !other.name.eq_ignore_ascii_case(&project.name),
            "there is already a project called {}",
            other.name
        );
        ensure!(
            key(&other.repo) != key(&project.repo),
            "this folder is already the project {}",
            other.name
        );
    }
    store.save_project(project)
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
}

pub fn views(store: &Store) -> Result<Vec<ProjectView>> {
    let settings = store.settings()?;
    Ok(store
        .projects()?
        .into_iter()
        .map(|project| {
            let following = Project {
                finish: None,
                plan_first: None,
                max_rounds: None,
                ..project.clone()
            };
            let (detected, sources) = checks::detect(&project.repo);
            ProjectView {
                detected,
                sources,
                finishes: newtask::choices(&project),
                missing: !project.repo.is_dir(),
                app: settings::defaults(&following, &settings),
                overrides: Overrides {
                    finish: project.finish,
                    plan_first: project.plan_first,
                    max_rounds: project.max_rounds,
                },
                name: project.name,
                repo: project.repo,
                base: project.base,
                github: project.github,
                checks: project.checks,
                env_file: project.env_file,
            }
        })
        .collect())
}

/// Replaces the commands. Tasks in this project use them from their next step on.
pub fn change_checks(store: &Store, name: &str, checks: Checks) -> Result<()> {
    let mut project = store.project(name)?;
    project.checks = cleaned(checks)?;
    store.save_project(&project)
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
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Overrides {
    pub finish: Option<Finish>,
    pub plan_first: Option<bool>,
    pub max_rounds: Option<u32>,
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
    let start = format!("refs/heads/{}", project.base);
    let env = match &project.env_file {
        Some(path) => Some((path, envfile::read(&project.repo, path)?)),
        None => None,
    };
    sandbox.create(TRIAL, &project.repo, &start, "try")?;
    let tried = env
        .map_or(Ok(()), |(path, content)| sandbox.put(TRIAL, path, &content))
        .and_then(|()| run_trial(sandbox, setup.as_deref(), command.as_deref()));
    // whatever it left goes, and a failure to tidy up must not hide the result
    let _ = sandbox.remove(TRIAL);
    tried
}

fn run_trial(sandbox: &dyn Sandbox, setup: Option<&str>, command: Option<&str>) -> Result<Tried> {
    let ended = |passed, output: &str| {
        Ok(Tried {
            passed,
            output: checks::tail(output).to_string(),
        })
    };
    let repo = Repo {
        sandbox,
        task: TRIAL.into(),
        keep_out: Vec::new(),
    };
    let head = repo.head()?;
    let wanted = tools::wanted(&|file| repo.show(&head, file));
    if !wanted.is_empty() {
        let got = sandbox.tools(TRIAL, &wanted)?;
        if !got.ok {
            return ended(false, &got.output);
        }
    }
    if let Some(setup) = setup {
        let ran = sandbox.run(TRIAL, Profile::Setup, setup)?;
        if command.is_none() {
            return ended(ran.ok, &ran.output);
        }
        if !ran.ok {
            return ended(false, &format!("Setup failed:\n{}", ran.output));
        }
    }
    let ran = sandbox.run(TRIAL, Profile::Checks, command.unwrap_or_default())?;
    ended(ran.ok, &ran.output)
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
