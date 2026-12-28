//! Bringing an open pull request up to date: what others pushed to its branch, and what its base
//! branch has got since, are merged in the sandbox. Nothing is rebased, so nothing has to be
//! forced onto GitHub.

use anyhow::{Context, Result};

use crate::checks;
use crate::memory;
use crate::pipeline::{ALWAYS_EXCLUDED, Engine, author, literal_pattern};
use crate::protect;
use crate::sandbox::Profile;
use crate::state::{Event, Need};
use crate::task::{Merging, Project, Task};
use crate::tools;

impl Engine<'_> {
    pub(crate) fn update(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let into = task.pr_base(project).to_string();
        // what GitHub has now, of the base and of the branch itself
        let base = self.forge.fetch(&project.repo, &into)?;
        let pushed = self.forge.fetch(&project.repo, &task.branch)?;
        // what the person committed there says what the agents missed
        let by_hand = task
            .pr
            .as_ref()
            .map(|pr| memory::by_hand(project, &pr.head, &pushed))
            .unwrap_or_default();
        if !task.by_hand.contains(&by_hand) {
            task.by_hand.push_str(&by_hand);
        }
        self.open_folder(task, project, &pushed)?;
        // what earlier conversations read is about to change under them
        task.conversations.clear();
        let key = task.key();
        let repo = self.repo(task);
        self.sandbox
            .receive(&key, &project.repo, &[(&base, "base"), (&pushed, "pr")])?;
        task.merging = None;
        let theirs = repo.resolve("refs/bigpace/pr")?;

        // First what others pushed to the branch: nothing of theirs may be lost.
        let conflicts = repo.start_merge(author(project), "refs/bigpace/pr", true)?;
        if !conflicts.is_empty() {
            repo.abort_merge()?;
            return Ok(Event::Stuck(Need::Outdated {
                why: format!(
                    "Commits pushed on GitHub conflict with work that isn't pushed yet, in {}. \
                     Resolve it on GitHub or stop the task.",
                    conflicts.join(", ")
                ),
            }));
        }
        repo.commit(
            author(project),
            &format!("Merge {into} into {}", task.branch),
        )?;

        let conflicts = repo.start_merge(author(project), "refs/bigpace/base", false)?;
        let gated = project.tester_writes(task.size);
        let tests: Vec<&str> = conflicts
            .iter()
            .map(String::as_str)
            .filter(|path| gated && protect::is_test_file(path))
            .collect();
        if !tests.is_empty() {
            repo.abort_merge()?;
            return Ok(Event::Stuck(Need::Outdated {
                why: format!(
                    "{into} and this branch both changed {}. The implementer may not change \
                     tests, so resolve it on GitHub, then press Update.",
                    tests.join(", ")
                ),
            }));
        }
        // From here the task's own changes are what differs from the base as it is now.
        task.base_commit = Some(repo.resolve("refs/bigpace/base")?);
        // what was allowed to be pushed was allowed of another history
        task.ci_approved = None;
        let merging = repo.merging();
        // GitHub has all of it already
        if !merging && repo.head()? == theirs {
            if let Some(pr) = &mut task.pr {
                pr.head = theirs;
                pr.alert = None;
            }
            self.note(task, &format!("already up to date with {into}"))?;
            return Ok(Event::Published);
        }

        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        if !conflicts.is_empty() {
            let files = conflicts.join(", ");
            task.feedback = Some(format!(
                "{into} has been merged into this branch, and git could not combine these files: \
                 {files}. Resolve every conflict so that what both sides meant still works, and \
                 remove the conflict markers. Don't commit."
            ));
            task.merging = Some(Merging {
                tree: repo.staged_tree()?,
                conflicts,
            });
            self.record(task, 1, &format!("conflicts with {into} in {files}"))?;
            return Ok(Event::ChecksFailed);
        }
        if merging {
            repo.commit(
                author(project),
                &format!("Merge {into} into {}", task.branch),
            )?;
        }

        if let Some(setup) = &project.checks.setup {
            let result = self.sandbox.run(&key, Profile::Setup, setup)?;
            if !result.ok {
                return Ok(Event::Stuck(Need::SetupFailed {
                    output: result.output,
                }));
            }
        }
        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        // what setup and the checks leave behind is not part of the change
        self.exclude_leftovers(task, &repo, |_| false)?;
        self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        if !outcome.passed {
            task.feedback = Some(format!(
                "After merging {into}, the checks fail:\n{}",
                outcome.report
            ));
            let failed = outcome.failed.join(" and ");
            self.record(task, 1, &format!("updated from {into}, {failed} failed"))?;
            return Ok(Event::ChecksFailed);
        }
        task.check_report = Some(outcome.report);
        task.feedback = None;
        self.record(task, 1, &format!("updated from {into}, checks passed"))?;
        Ok(Event::ChecksPassed)
    }

    /// The task's folder, clean of anything not committed. Made again from what GitHub has if
    /// the sandbox no longer holds it.
    fn open_folder(&self, task: &Task, project: &Project, pushed: &str) -> Result<()> {
        let key = task.key();
        let repo = self.repo(task);
        if repo.head().is_ok() {
            if repo.merging() {
                repo.abort_merge()?;
            }
            self.restore_folder(task)?;
        } else {
            self.sandbox
                .create(&key, &project.repo, pushed, &task.branch)?;
            self.sandbox.exclude(&key, ALWAYS_EXCLUDED)?;
            for path in &task.env_files {
                self.sandbox.exclude(&key, &literal_pattern(path))?;
            }
        }
        // versions are read from a commit: what a task wrote can't choose tools
        let base = task.base_commit.clone().context("the task has no base")?;
        let wanted = tools::wanted(&|file| repo.show(&base, file));
        if !wanted.is_empty() {
            let result = self.sandbox.tools(&key, &wanted)?;
            anyhow::ensure!(result.ok, "could not get the tools:\n{}", result.output);
        }
        Ok(())
    }
}
