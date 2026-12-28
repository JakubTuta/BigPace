//! "Take over": a task that isn't going puts its unfinished work on a branch in the person's
//! repository, for them to finish. The task ends there, so that they and the agents don't both
//! write to it.

use anyhow::{Context, Result, bail, ensure};

use crate::commands;
use crate::git::Repo;
use crate::github::{Forge, plain};
use crate::pipeline::{author, effective, has_markers};
use crate::projects;
use crate::protect;
use crate::publish;
use crate::sandbox::Sandbox;
use crate::state::{Event, State};
use crate::store::{Request, Store};
use crate::task::{Project, Task};

/// Why a task couldn't be taken over: the agents had written nothing yet.
#[derive(Debug)]
pub struct NothingWritten;

impl std::fmt::Display for NothingWritten {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        out.write_str("Nothing has been written for it yet, so there is nothing to take over.")
    }
}

impl std::error::Error for NothingWritten {}

/// Puts the work of task `id` in the person's repository and says what happened.
pub fn take_over(
    store: &Store,
    sandbox: &dyn Sandbox,
    forge: &dyn Forge,
    id: u64,
) -> Result<String> {
    let seen = store.task(id)?;
    ensure!(
        seen.state.can_be_taken_over(),
        "task {id} has no unfinished work that can be taken over now"
    );
    let project = effective(&store.project(&seen.project)?, &seen);
    if let Some(folder) = publish::checked_out_in(&project.repo, &seen.branch)? {
        bail!(
            "{} is checked out in {folder}, so it can't be written to. Switch that folder to \
             another branch, then try again.",
            seen.branch
        );
    }
    // the worker wakes a waiting task by itself, and must not do that halfway through
    if matches!(seen.state, State::Waiting { .. }) {
        commands::interrupt(store, id, Request::Pause, false)?;
    }
    let task = store.task(id)?;
    let stood = seen.state.label(task.max_rounds);
    let left = bring_over(sandbox, &task, &project, &stood)?;

    store.update_task(id, |stored| {
        ensure!(
            stored.state == task.state,
            "The task changed while its work was being brought over. Check it and try again."
        );
        stored.merging = None;
        stored.answered = None;
        if let Some(warning) = &left.ci_warning
            && !stored.warnings.contains(warning)
        {
            stored.warnings.push(warning.clone());
        }
        commands::move_task(store, stored, Event::TakeOver)
    })?;
    let mut notes = left.notes;
    // the work is the person's now, whether or not GitHub can be told
    if let Err(error) = publish::disarm(store, forge, id) {
        notes.push(format!(
            "GitHub is still set to merge its pull request by itself, so turn that off there \
             ({error:#})."
        ));
    }
    for note in &notes {
        store.log(id, note)?;
    }
    // nothing works there again
    if let Err(error) = sandbox.remove(&task.key()) {
        store.log(id, &format!("could not delete its folder: {error:#}"))?;
    }

    let mut said = format!("The work is on {} in your repository.", task.branch);
    for note in notes.into_iter().chain(left.ci_warning) {
        said.push(' ');
        said.push_str(&sentence(&note));
    }
    Ok(said)
}

/// What the person should know about the branch they got.
struct Left {
    notes: Vec<String>,
    ci_warning: Option<String>,
}

/// Commits what the agents had not, and brings the branch to the person's repository. Where
/// that fails, the task's folder is left as it was.
fn bring_over(sandbox: &dyn Sandbox, task: &Task, project: &Project, stood: &str) -> Result<Left> {
    let repo = Repo {
        sandbox,
        task: task.key(),
        keep_out: task.env_files.clone(),
    };
    // tests were being tried on older code when the task stopped
    if task.proving {
        repo.as_committed()?;
    }
    let named = format!("refs/heads/{}", task.branch);
    let theirs = projects::git(&project.repo, &["rev-parse", "--verify", "-q", &named]);
    if let Ok(theirs) = theirs {
        ensure!(
            repo.contains(&theirs),
            "{} in your repository has commits this task doesn't have. Rename that branch, \
             then try again.",
            task.branch
        );
    }
    let before = repo.head()?;
    let merging = repo.merging();
    let done = commit_and_export(&repo, task, project, stood, merging);
    // Commits left behind by a failure would be what a retry protects, with the tests an
    // unfinished attempt changed among them. A merge can't be taken back that way, and needs
    // no protecting from what it holds.
    if done.is_err() && !merging {
        repo.uncommit(&before)?;
    }
    done
}

fn commit_and_export(
    repo: &Repo,
    task: &Task,
    project: &Project,
    stood: &str,
    merging: bool,
) -> Result<Left> {
    let base = task
        .base_commit
        .as_deref()
        .context("the task has no base")?;
    let mut notes = Vec::new();
    match task.state.stopped_at() {
        _ if merging => notes.extend(end_merge(repo, task, project, stood)?),
        // past these two steps the work is committed, and what else is in the folder is what
        // running the checks left
        Some(at @ (State::WritingTests { .. } | State::Implementing { .. })) => {
            let gated =
                project.tester_writes(task.size) && !matches!(at, State::WritingTests { .. });
            notes.extend(commit_rest(repo, task, project, stood, gated)?);
        }
        _ => {}
    }
    if repo.within(base) {
        bail!(NothingWritten);
    }
    let edits_ci = repo
        .changed(base)?
        .iter()
        .any(|path| path.starts_with(publish::CI_FOLDER));
    repo.sandbox
        .export(&task.key(), &project.repo, base, &task.branch)
        .with_context(|| format!("{} could not be written in your repository", task.branch))?;
    Ok(Left {
        notes,
        ci_warning: edits_ci.then(|| {
            "it changes files under .github/, which run with the repository's secrets once pushed"
                .into()
        }),
    })
}

/// Commits what is in the folder. What an implementer changed in tests was never allowed, so
/// where tests are protected it goes in a commit of its own, to look at and drop.
fn commit_rest(
    repo: &Repo,
    task: &Task,
    project: &Project,
    stood: &str,
    gated: bool,
) -> Result<Option<String>> {
    let head = repo.head()?;
    let tests: Vec<String> = repo
        .stage_and_compare(&head)?
        .into_iter()
        .filter(|change| gated && protect::is_test_file(&change.path))
        .map(|change| change.path)
        .collect();
    repo.unstage(&tests)?;
    let title = plain(&task.title);
    let about = about(task, stood);
    repo.commit(author(project), &format!("{title}: unfinished\n\n{about}"))?;
    if tests.is_empty() {
        return Ok(None);
    }
    repo.stage(&tests)?;
    let message = format!(
        "{title}: unfinished changes to tests\n\n\
         The agents may not change these. Look at them before you keep them."
    );
    repo.commit(author(project), &message)?;
    Ok(Some(format!(
        "changes to tests are in a commit of their own, to check: {}",
        tests.join(", ")
    )))
}

/// Keeps a merge whose conflicts are all resolved, and drops one that has some left: the person
/// merges that with their own tools.
fn end_merge(repo: &Repo, task: &Task, project: &Project, stood: &str) -> Result<Option<String>> {
    repo.stage_and_compare("HEAD")?;
    let unresolved = task.merging.as_ref().is_some_and(|merge| {
        merge
            .conflicts
            .iter()
            .any(|path| has_markers(repo.show_staged(path)))
    });
    let into = task.pr_base(project);
    if unresolved {
        repo.abort_merge()?;
        return Ok(Some(format!(
            "the merge of {into} had conflicts left, so it is not in the branch"
        )));
    }
    let about = about(task, stood);
    let message = format!("Merge {into}, unfinished\n\n{about}");
    repo.commit(author(project), &message)?;
    Ok(None)
}

/// For the commit, so that whoever goes on with the branch knows what it was for.
fn about(task: &Task, stood: &str) -> String {
    let mut text = format!("Where it stood: {}.", plain(stood));
    if !task.done_when.is_empty() {
        text.push_str("\n\nDone when:");
        for item in &task.done_when {
            text.push_str(&format!("\n- {}", plain(item)));
        }
    }
    text
}

/// A note of the timeline as a sentence of its own.
fn sentence(note: &str) -> String {
    let mut letters = note.chars();
    let mut text: String = match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => return String::new(),
    };
    if !text.ends_with('.') {
        text.push('.');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Cancel;
    use crate::sandbox::{WslSandbox, host_git};
    use crate::task::Size;

    /// Needs the sandbox, so it doesn't run by default: `cargo test -- --ignored`. What else a
    /// take over does is tested with the whole pipeline.
    #[test]
    #[ignore = "needs the bigpace WSL distribution"]
    fn work_from_the_real_sandbox_reaches_the_repository() {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().join("project");
        std::fs::create_dir_all(&repo).unwrap();
        host_git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "start"];
        host_git(&repo, &[&who[..], &commit[..]].concat()).unwrap();
        let sandbox = WslSandbox {
            temp: folder.path().to_path_buf(),
            cancel: Cancel::default(),
        };
        let project = Project {
            repo: repo.clone(),
            ..Project::example("demo")
        };
        // a number no task of the person's has, so that no folder of theirs is touched
        let mut task = Task::new(900_001, "demo".into(), "Try".into(), vec![], Size::Small);
        task.state = State::Stopped {
            resume: Box::new(State::Implementing { round: 1 }),
        };
        let key = task.key();
        sandbox.create(&key, &repo, "main", &task.branch).unwrap();
        let brought = (|| {
            let base = sandbox
                .git(&key, &["rev-parse", "HEAD"])?
                .trim()
                .to_string();
            task.base_commit = Some(base);
            sandbox.put(&key, "feature.txt", b"half")?;
            sandbox.put(&key, "tests/feature.txt", b"changed")?;
            bring_over(&sandbox, &task, &project, "Stopped by you")
        })();
        sandbox.remove(&key).unwrap();

        assert_eq!(brought.unwrap().notes.len(), 1);
        let log = host_git(&repo, &["log", "--name-only", "--format=%s", &task.branch]).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&log),
            "Try: unfinished changes to tests\n\ntests/feature.txt\n\
             Try: unfinished\n\nfeature.txt\nstart\n"
        );
    }
}
