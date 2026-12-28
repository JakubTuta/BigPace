//! The tests step: a tester writes them first, and code proves how they do.

use std::ops::ControlFlow;

use anyhow::{Context, Result};

use super::ABOUT_TESTS;
use super::Answer;
use super::Engine;
use super::NoTests;
use super::WorkerAnswer;
use super::author;
use super::effective;
use super::one_command;
use super::setup_failed;
use super::unlocked;
use crate::checks;
use crate::git::{Change, Repo};
use crate::github::plain;
use crate::models::Role;
use crate::prompts;
use crate::protect;
use crate::reading::For;
use crate::sandbox::Profile;
use crate::state::{Event, Need};
use crate::task::{Gate, Project, Task};

/// How the new tests should do before the implementer has had a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    Fail,
    Pass,
    /// Either is fine.
    Either,
}

/// Whether a Rust source file's own test module differs from what it was. Such tests can't be
/// run against the old code, being in the file that holds the new.
fn inline_tests_changed(repo: &Repo, base: &str, path: &str) -> bool {
    let module = |commit: &str| {
        let text = repo.show(commit, path)?;
        Some(text.split_once("#[cfg(test)]")?.1.to_string())
    };
    path.ends_with(".rs") && module("HEAD").is_some_and(|now| module(base) != Some(now))
}

impl Engine<'_> {
    pub(super) fn write_tests(&self, task: &mut Task, project: &Project) -> Result<Event> {
        // What is asked of an open pull request may be a change, or only more coverage, and so
        // may what a review asks of code that is already committed. For the rest: new behaviour
        // is tested by tests that fail until it exists, and where behaviour isn't meant to
        // change, tests that fail now would be asking for a change.
        let expected = if task.pr.is_some() || task.check_report.is_some() {
            Expected::Either
        } else if task
            .plan
            .as_ref()
            .is_none_or(|plan| plan.task_type.writes_tests_first())
        {
            Expected::Fail
        } else {
            Expected::Pass
        };
        if std::mem::take(&mut task.skip_tests) {
            // what the tester left, such as a test configuration, is no part of the change
            self.restore_folder(task)?;
            return Ok(Event::TestsSkipped);
        }
        let mut none = NoTests::default();
        if !task.verify_tests {
            match self.run_tester(task, project, expected)? {
                ControlFlow::Break(stuck) => return Ok(stuck),
                ControlFlow::Continue(said) => none = said,
            }
        }
        task.verify_tests = false;
        // the tester may just have given the commands that run its tests
        let project = &effective(project, task);
        let repo = self.repo(task);
        let base = task.base_commit.clone().context("the task has no base")?;
        // Compared with the base, so tests committed by an interrupted attempt count too.
        let tests: Vec<Change> = repo
            .stage_and_compare(&base)?
            .into_iter()
            .filter(|change| protect::is_test_file(&change.path))
            .collect();
        if tests.is_empty() {
            return self.no_tests(task, none);
        }
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        // tests that were just set up need what the setup installs
        let set_up = project.gate == Gate::SetUp;
        if set_up && let Some(setup) = &project.checks.setup {
            let result = self
                .sandbox
                .run(&task.key(), Profile::Setup, &unlocked(setup))?;
            if let Some(stuck) = setup_failed(result) {
                return Ok(stuck);
            }
            // of what installing wrote, only a new lock file or manifest is part of the change
            self.exclude_leftovers(task, &repo, protect::is_manifest)?;
            repo.stage_and_compare(&base)?;
        }
        let result = self
            .sandbox
            .run(&task.key(), Profile::Checks, &project.checks.test)?;
        if set_up {
            // no test ran on the untouched code, so what a run leaves behind is noted now
            self.exclude_leftovers(task, &repo, |_| false)?;
            self.sandbox
                .git(&task.key(), &["checkout", "-q", "--", "."])?;
        }
        if expected == Expected::Fail && result.ok {
            task.feedback = Some(format!(
                "The tests passed before the change existed. Make them check what is missing:\n{}",
                result.output
            ));
            return Ok(Event::Stuck(Need::NewTestsPass));
        }
        // where the tests failed before the tester began, a failure says nothing about its own
        let failed_before = task
            .start_report
            .as_deref()
            .is_some_and(checks::tests_failed);
        if expected == Expected::Pass && !result.ok && !failed_before {
            task.feedback = Some(format!(
                "The tests have to pass before the change, and they failed:\n{}",
                result.output
            ));
            return Ok(Event::Stuck(Need::NewTestsFail));
        }
        let committed = repo.commit(author(project), &format!("test: {}", plain(&task.title)))?;
        task.tests_commit = Some(repo.head()?);
        if expected == Expected::Either {
            // what was asked for is still the implementer's to hear
            if !committed {
                let why = match none.reason.as_str() {
                    "" => String::new(),
                    reason => format!(": {reason}"),
                };
                self.note(task, &format!("the tester changed no tests{why}"))?;
            }
        } else {
            task.feedback = None;
        }
        Ok(Event::TestsWritten)
    }

    /// Stops for the person where there is no test, with what the tester said about it.
    pub(super) fn no_tests(&self, task: &mut Task, said: NoTests) -> Result<Event> {
        let asked = "You wrote no test files. Write them, or say in no_tests why there are none.";
        // on an open pull request the feedback holds what was asked for, which still stands
        task.feedback = Some(match task.feedback.take() {
            Some(before) if task.pr.is_some() && !before.contains(asked) => {
                format!("{before}\n{asked}")
            }
            Some(before) if task.pr.is_some() => before,
            _ => asked.into(),
        });
        if !said.reason.is_empty() {
            self.note(task, &format!("the tester wrote no tests: {}", said.reason))?;
        }
        Ok(Event::Stuck(Need::NoTestsWritten {
            reason: said.reason,
            expected: said.expected,
        }))
    }

    /// Has the tests written, and keeps only what a tester may change. Breaks with what stops
    /// the step there, and otherwise goes on with what the tester said about writing none.
    fn run_tester(
        &self,
        task: &mut Task,
        project: &Project,
        expected: Expected,
    ) -> Result<ControlFlow<Event, NoTests>> {
        let set_up = project.gate == Gate::SetUp;
        let files = self.files_for(task, For::Worker);
        let prompt = prompts::tester(task, project, expected, set_up, &files);
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(ControlFlow::Break(stuck));
        }
        let answer: WorkerAnswer = match self.ask(task, Role::Tester, prompt, None, false)? {
            Answer::Got(answer) => answer,
            Answer::Stop(event) => return Ok(ControlFlow::Break(event)),
        };
        if let Some(question) = answer.question() {
            return Ok(ControlFlow::Break(question));
        }
        task.handover.clone_from(&answer.summary);
        let mut said = answer.no_tests.unwrap_or_default();
        if said.reason.trim().is_empty() {
            said.reason = answer.summary.unwrap_or_default();
        }
        said.reason = said.reason.trim().to_string();
        self.tidy(task)?;
        let repo = self.repo(task);
        let head = repo.head()?;
        for change in repo.stage_and_compare(&head)? {
            if !protect::is_test_file(&change.path)
                && !(set_up && protect::is_test_setup(&change.path))
            {
                repo.restore(&head, &change)?;
                self.note(
                    task,
                    &format!("undid the tester's change to {}", change.path),
                )?;
            }
        }
        if !set_up || task.test_command.is_some() {
            return Ok(ControlFlow::Continue(said));
        }
        // a command the person reads and allows before it is the task's
        let Some(command) = one_command(answer.test_command) else {
            task.feedback = Some("Put the command that runs the tests in test_command.".into());
            return Ok(ControlFlow::Break(Event::Stuck(Need::NoTestsWritten {
                reason: "The tester set tests up without one command that runs them.".into(),
                expected: false,
            })));
        };
        let setup = one_command(answer.setup_command);
        // commands the person read when the project was made don't need reading again
        if let Some(agreed) = &project.agreed
            && agreed.test == command
            && (setup.is_none() || setup == agreed.setup)
        {
            task.test_command = Some(command);
            task.setup_command.clone_from(&agreed.setup);
            return Ok(ControlFlow::Continue(said));
        }
        Ok(ControlFlow::Break(Event::Stuck(Need::ConfirmTests {
            command,
            setup,
        })))
    }

    /// Proves what it can of the tests an implementer wrote along with its change: that there
    /// are some where the plan calls for them, that new ones fail without the change, and that
    /// old ones weren't loosened to pass it. Returns what to send the implementer back with,
    /// which `may_ask` allows once for each. What else is found is a warning, for the reviewer
    /// and the person.
    pub(super) fn prove_tests(
        &self,
        task: &mut Task,
        project: &Project,
        said: Option<NoTests>,
        may_ask: bool,
    ) -> Result<Option<String>> {
        let Some(plan) = &task.plan else {
            return Ok(None);
        };
        let (wanted, fails_first) = (plan.writes_tests(), plan.task_type.writes_tests_first());
        task.warnings.retain(|w| !w.starts_with(ABOUT_TESTS));
        let base = task.base_commit.clone().context("the task has no base")?;
        let repo = self.repo(task);
        let changes = repo.committed(&base)?;
        let (tests, code): (Vec<&Change>, Vec<&Change>) = changes
            .iter()
            .partition(|change| protect::is_test_file(&change.path));
        let added = tests.iter().any(|change| change.status != 'D');
        let inline = code
            .iter()
            .any(|change| inline_tests_changed(&repo, &base, &change.path));
        if wanted && !added && !inline {
            let said = said.unwrap_or_default();
            let reason = said.reason.trim();
            if reason.is_empty() && may_ask && !task.asked_for_tests {
                task.asked_for_tests = true;
                task.learn("the implementer wrote no tests where the change needed them");
                return Ok(Some(
                    "You wrote no tests. Write them, or say in no_tests why there are none.".into(),
                ));
            }
            let why = match reason {
                "" => String::new(),
                reason => format!(": {reason}"),
            };
            if said.expected {
                self.note(task, &format!("no new tests{why}"))?;
            } else {
                task.warnings
                    .push(format!("{ABOUT_TESTS}none were written{why}"));
            }
            return Ok(None);
        }
        let test = &project.checks.test;
        // What new tests may need in order to run at all stays as the change made it.
        let taken_back: Vec<&&Change> = code
            .iter()
            .filter(|change| !protect::is_test_setup(&change.path))
            .collect();
        // Only where the old code is the agents' own starting point, and it is meant to differ.
        let fresh = task.pr.is_none() && !task.starts_unfinished();
        if fails_first
            && fresh
            && added
            && !taken_back.is_empty()
            && self.passes_with(task, &base, &taken_back, test, false)?
        {
            if may_ask && !task.asked_for_proof {
                task.asked_for_proof = true;
                task.learn("the implementer's new tests also passed without its change");
                return Ok(Some(
                    "Your new tests also pass with the old code, so they don't test your \
                     change. Make them fail without it, and check that the test command runs \
                     them."
                        .into(),
                ));
            }
            task.warnings.push(format!(
                "{ABOUT_TESTS}the new ones pass without the change too"
            ));
        }
        let older: Vec<&&Change> = tests.iter().filter(|change| change.status != 'A').collect();
        if !older.is_empty() {
            // tried again before it counts, as any check is
            if !self.passes_with(task, &base, &older, test, true)? {
                let files: Vec<&str> = older.iter().map(|change| change.path.as_str()).collect();
                task.warnings.push(format!(
                    "{ABOUT_TESTS}older ones were changed, and as they were they fail now: {}",
                    files.join(", ")
                ));
            }
        }
        Ok(None)
    }

    /// Whether the tests pass with `changes` put back to how they were at `base`. The folder is
    /// as committed again afterwards, and the task is marked while it isn't.
    fn passes_with(
        &self,
        task: &mut Task,
        base: &str,
        changes: &[&&Change],
        test: &str,
        again: bool,
    ) -> Result<bool> {
        task.proving = true;
        self.store.save_task(task)?;
        let ran = (|| {
            let repo = self.repo(task);
            for change in changes {
                repo.restore(base, change)?;
            }
            let run = || self.sandbox.run(&task.key(), Profile::Checks, test);
            let mut result = run()?;
            if !result.ok && again {
                result = run()?;
            }
            anyhow::Ok(result.ok)
        })();
        self.restore_folder(task)?;
        task.proving = false;
        ran
    }
}
