//! Trying a command in the sandbox before it is kept.

use std::time::Duration;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::checks::{self};
use crate::envfile;
use crate::git::Repo;
use crate::sandbox::{Profile, Sandbox};
use crate::task::Project;
use crate::tools;

/// The sandbox folder commands are tried in. Task folders are called `t-<number>`.
pub(super) const TRIAL: &str = "try";

/// Every git question here is answered from disk.
pub(super) const LIMIT: Duration = Duration::from_secs(60);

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
