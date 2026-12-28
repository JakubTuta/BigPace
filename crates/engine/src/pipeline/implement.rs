//! The implement step: the change, then the checks and the proof of its tests.

use anyhow::{Context, Result, ensure};
use serde_json::Value;

use super::Answer;
use super::Dispute;
use super::Engine;
use super::WorkerAnswer;
use super::author;
use super::unlocked;
use super::warn_about;
use crate::checks;
use crate::git::Repo;
use crate::github::plain;
use crate::models::Role;
use crate::prompts;
use crate::protect;
use crate::reading::{self, For};
use crate::sandbox::Profile;
use crate::state::{Event, Need};
use crate::task::{Gate, Project, Task};

/// The end of a report, which is where it says what failed.
fn end_of(report: &str) -> &str {
    let from = report.char_indices().rev().nth(499);
    from.map_or(report, |(at, _)| &report[at..])
}

/// Whether a file still has the lines git puts around a conflict.
pub(crate) fn has_markers(content: Option<String>) -> bool {
    content.is_some_and(|text| {
        text.lines()
            .any(|line| line.starts_with("<<<<<<< ") || line.starts_with(">>>>>>> "))
    })
}

/// What the commit of a round that passed says.
fn commit_message(task: &Task, merge: bool) -> String {
    let title = plain(&task.title);
    if merge {
        format!("Merge the base branch into {}", task.branch)
    } else if task.pr.is_some() {
        format!("{title}: fixes")
    } else if task.review.is_some() {
        format!("{title}: review fixes")
    } else {
        title
    }
}

/// npm runs these by itself while it installs.
const INSTALL_SCRIPTS: &[&str] = &[
    "preinstall",
    "install",
    "postinstall",
    "prepublish",
    "preprepare",
    "prepare",
    "postprepare",
    "dependencies",
];

/// The commit or tree whose package.json scripts the implementer's are compared with. In a
/// merge, what git made of it, unless a conflict left no scripts there to compare with.
pub(super) fn scripts_compared_with(task: &Task, head: &str) -> String {
    let Some(merge) = &task.merging else {
        return head.into();
    };
    let unreadable = merge.conflicts.iter().any(|path| path == "package.json");
    match &task.base_commit {
        Some(base) if unreadable => base.clone(),
        _ => merge.tree.clone(),
    }
}

/// The check commands run package.json scripts, so the implementer can't change those, or add
/// one that runs without being asked for. Other new scripts are part of the work.
pub(crate) fn scripts_changed(repo: &Repo, commit: &str) -> bool {
    let scripts = |text: Option<String>| {
        let package: Value = serde_json::from_str(&text?).ok()?;
        Some(package["scripts"].as_object().cloned().unwrap_or_default())
    };
    let Some(before) = scripts(repo.show(commit, "package.json")) else {
        return false;
    };
    // removed, or no longer readable
    let Some(after) = scripts(repo.show_staged("package.json")) else {
        return true;
    };
    let runs_by_itself = |name: &str| {
        INSTALL_SCRIPTS.contains(&name)
            || ["pre", "post"].iter().any(|when| {
                name.strip_prefix(when)
                    .is_some_and(|around| after.contains_key(around))
            })
    };
    before
        .iter()
        .any(|(name, command)| after.get(name) != Some(command))
        || after
            .keys()
            .any(|name| !before.contains_key(name) && runs_by_itself(name))
}

impl Engine<'_> {
    /// The files the plan names, as they are now.
    pub(super) fn files_for(&self, task: &Task, who: For) -> String {
        let reading = task.plan.as_ref().map(|plan| plan.reading.as_slice());
        reading::of(&self.repo(task), reading.unwrap_or_default(), who)
    }

    pub(super) fn implement(
        &self,
        task: &mut Task,
        project: &Project,
        round: u32,
    ) -> Result<Event> {
        let prompt = prompts::worker(task, project, &self.files_for(task, For::Worker));
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        // fixing small findings is no last attempt, whatever round it follows
        let last = round >= task.max_rounds && task.polish.is_none();
        let again = self.earlier(task, Role::Implementer, last)?.map(|before| {
            let said = prompts::implementer_again(task, &before);
            (before.session, said)
        });
        let answer: WorkerAnswer = match self.ask(task, Role::Implementer, prompt, again, last)? {
            Answer::Got(answer) => answer,
            Answer::Stop(event) => return Ok(event),
        };
        if let Some(question) = answer.question() {
            return Ok(question);
        }
        task.handover.clone_from(&answer.summary);
        let key = task.key();
        let repo = self.repo(task);
        // where a tester wrote them, the implementer may not change them, only dispute one
        let gated = project.tester_writes(task.size);
        if let Some(dispute) = answer.disputed_test.filter(|_| gated) {
            return self.dispute(task, round, dispute);
        }

        // before the gate, so that a test file the formatter touched goes back with the rest
        self.tidy(task)?;

        // The test gate: everything the last commit protects goes back. In a merge, what git
        // made of it is what is protected.
        let head = repo.head()?;
        let merging = task.merging.clone();
        let gate = merging.as_ref().map_or(&head, |merge| &merge.tree).clone();
        let mut changes = repo.stage_and_compare(&gate)?;
        let mut undone = Vec::new();
        for change in changes
            .iter()
            .filter(|c| gated && protect::is_test_file(&c.path))
        {
            repo.restore(&gate, change)?;
            undone.push(change.path.clone());
        }
        let mut problems = String::new();
        if !undone.is_empty() {
            let list = undone.join(", ");
            self.note(task, &format!("undid changes to test files: {list}"))?;
            problems.push_str(&format!("Your changes to test files were undone: {list}\n"));
        }
        if scripts_changed(&repo, &scripts_compared_with(task, &head)) {
            task.feedback = Some(
                "You changed a script in package.json that was there already, or added one npm \
                 runs by itself. Put \"scripts\" back as it was. A new script of another name is \
                 fine."
                    .into(),
            );
            task.learn("package.json scripts were changed, which isn't allowed");
            self.record(task, round, "package.json scripts were changed")?;
            return Ok(Event::ChecksFailed);
        }

        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        // after a merge, the base may have brought dependencies that aren't installed yet
        if let Some(setup) = &project.checks.setup
            && (merging.is_some() || changes.iter().any(|c| protect::is_manifest(&c.path)))
        {
            // a locked install refuses a manifest the lock file doesn't match yet
            let setup = unlocked(setup);
            let result = self.sandbox.run(&key, Profile::Setup, &setup)?;
            if !result.ok {
                task.feedback = Some(format!("Setup failed:\n{}", result.output));
                self.record(task, round, "setup failed")?;
                return Ok(Event::ChecksFailed);
            }
            changes = repo.stage_and_compare(&gate)?;
        }
        if let Some(merge) = &merging {
            let marked: Vec<&str> = merge
                .conflicts
                .iter()
                .map(String::as_str)
                .filter(|path| has_markers(repo.show_staged(path)))
                .collect();
            if !marked.is_empty() {
                let files = marked.join(", ");
                task.feedback = Some(format!("Conflict markers are still in: {files}"));
                self.record(task, round, "conflicts are not resolved")?;
                return Ok(Event::ChecksFailed);
            }
        }
        warn_about(
            task,
            project,
            changes.iter().map(|change| change.path.as_str()),
        );

        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        if !outcome.passed {
            task.learn(&format!("checks failed:\n{}", end_of(&outcome.report)));
            task.feedback = Some(format!("{problems}{}", outcome.report));
            self.record(
                task,
                round,
                &format!("{} failed", outcome.failed.join(" and ")),
            )?;
            return Ok(Event::ChecksFailed);
        }
        // Commits what was staged before the checks ran, so their output stays out.
        let message = commit_message(task, merging.is_some());
        let committed = repo.commit(author(project), &message)?;
        if !committed && task.polish.is_some() {
            self.drop_polish(task, "nothing was changed")?;
            return Ok(Event::PolishDropped);
        }
        // a change asked of a pull request, and all that was done for it has been undone
        if !committed && !undone.is_empty() && task.pr.is_some() {
            task.feedback = Some(problems);
            self.record(task, round, "only test files were changed")?;
            return Ok(Event::Stuck(Need::OnlyTests {
                files: undone.join("\n"),
            }));
        }
        if !committed && task.base_commit.as_deref() == Some(head.as_str()) {
            task.feedback = Some(format!("{problems}You changed nothing."));
            self.record(task, round, "nothing was changed")?;
            return Ok(Event::ChecksFailed);
        }
        // the tests of a merge are two people's, and proving them would be proving theirs
        if !gated && project.gate == Gate::Tests && merging.is_none() {
            // a pass over small findings can't fail for this: the change has passed already
            let may_ask = task.polish.is_none() && round < task.max_rounds;
            if let Some(back) = self.prove_tests(task, project, answer.no_tests, may_ask)? {
                task.feedback = Some(back);
                self.record(task, round, "the tests are not enough")?;
                return Ok(Event::ChecksFailed);
            }
        }
        task.check_report = Some(outcome.report);
        // not sooner: until this is committed, a disputed test puts the folder back to the start
        task.start_report = None;
        task.feedback = None;
        task.merging = None;
        self.record(task, round, "checks passed")?;
        Ok(Event::ChecksPassed)
    }

    /// The implementer says a tester's test is wrong. The tester looks first; where the two
    /// still disagree, the person decides.
    fn dispute(&self, task: &mut Task, round: u32, dispute: Dispute) -> Result<Event> {
        let repo = self.repo(task);
        // a tester can't work in the middle of a merge
        if task.merging.take().is_some() {
            repo.abort_merge()?;
            return Ok(Event::Stuck(Need::Outdated {
                why: format!(
                    "While resolving the conflict, the implementer found the test in {} \
                         wrong: {}. Resolve it on GitHub, then press Update.",
                    dispute.file, dispute.reason
                ),
            }));
        }
        // The attempt is built on a test that may be wrong: start again from the commit.
        task.conversations.clear();
        self.restore_folder(task)?;
        task.feedback = Some(format!(
            "The implementer says the test in {} is wrong: {}. Check it, and fix it if so.",
            dispute.file, dispute.reason
        ));
        task.learn(&format!(
            "the implementer said the test in {} was wrong: {}",
            dispute.file, dispute.reason
        ));
        self.record(task, round, "a test is disputed")?;
        // the tester looks first: the person is asked if the two still disagree
        if !task.disputed && round < task.max_rounds {
            task.disputed = true;
            return Ok(Event::Disputed);
        }
        Ok(Event::Stuck(Need::TestDisputed {
            file: dispute.file,
            reason: dispute.reason,
        }))
    }

    /// What the person finished by hand, or with another tool: checked as it is committed on
    /// their branch. What fails goes to the implementer, and what passes to the reviewer.
    pub(super) fn check_back(&self, task: &mut Task, project: &Project) -> Result<Event> {
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        let key = task.key();
        let repo = self.repo(task);
        let mut base = task.base_commit.clone().context("the task has no base")?;
        // where they merged the base branch in, what it brought is not the task's change
        let onto = if task.finish.opens_pr() {
            self.forge.fetch(&project.repo, task.pr_base(project))?
        } else {
            format!("refs/heads/{}", project.base)
        };
        self.sandbox
            .receive(&key, &project.repo, &[(&onto, "base")])?;
        let parted = repo.merge_base("refs/bigpace/base", "HEAD")?;
        if repo.merge_base(&base, &parted)? == base {
            base = parted;
            task.base_commit = Some(base.clone());
        }
        ensure!(
            repo.head()? != base,
            "{} holds nothing of this task: commit your work on it first",
            task.branch
        );
        let changed = repo.changed(&base)?;
        warn_about(task, project, changed.iter().map(String::as_str));
        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        // what the checks wrote is not part of the change
        self.exclude_leftovers(task, &repo, |_| false)?;
        self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        if !outcome.passed {
            task.feedback = Some(outcome.report);
            let failed = format!("{} failed", outcome.failed.join(" and "));
            self.record(task, 1, &failed)?;
            return Ok(Event::ChecksFailed);
        }
        task.check_report = Some(outcome.report);
        self.note(task, "checks passed on what you committed")?;
        Ok(Event::ChecksPassed)
    }
}
