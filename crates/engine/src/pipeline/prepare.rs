//! The task's folder: made from the base branch or a kept one, its tools and dependencies
//! installed, and the checks run on it as it is.

use anyhow::{Context, Result, ensure};

use super::ALWAYS_EXCLUDED;
use super::Engine;
use super::SETS_UP_TESTS;
use super::allow_for_gate;
use super::effective;
use super::literal_pattern;
use super::setup_failed;
use crate::checks;
use crate::envfile;
use crate::format;
use crate::git::Repo;
use crate::github::BranchUpdate;
use crate::projects;
use crate::protect;
use crate::sandbox::Profile;
use crate::state::{Event, Need, State};
use crate::store::Store;
use crate::task::{Gate, Plan, Project, Task, TaskType};
use crate::tools;

/// The kept branch holding the work a task was made to build on, where the project's base branch
/// doesn't have it. One that was stopped or removed is passed over for the one before it.
pub(crate) fn work_before(store: &Store, task: &Task, project: &Project) -> Option<String> {
    let mut next = task.after;
    while let Some(id) = next {
        let before = store.task(id).ok()?;
        match before.state {
            State::Merged => return None,
            State::Done => {
                let branch = format!("refs/heads/{}", before.branch);
                let base = format!("refs/heads/{}", project.base);
                let merged = ["merge-base", "--is-ancestor", &branch, &base];
                let kept = projects::ensure_branch(&project.repo, &before.branch).is_ok()
                    && projects::git(&project.repo, &merged).is_err();
                return kept.then_some(before.branch);
            }
            _ => next = before.after,
        }
    }
    None
}

/// The ref of the user's repository a task starts from: the branch the person named, or the
/// project's base branch.
pub(super) fn local_start(task: &Task, project: &Project) -> Result<String> {
    let Some(branch) = &task.from_branch else {
        return Ok(format!("refs/heads/{}", project.base));
    };
    projects::ensure_branch(&project.repo, branch)?;
    // The finished work would move the person's branch. Windows doesn't tell names apart by case.
    ensure!(
        !branch.eq_ignore_ascii_case(&task.branch),
        "this task's own work goes on a branch called {branch}, so it can't start from it: \
         rename one of the two"
    );
    Ok(format!("refs/heads/{branch}"))
}

/// The setup command without what stops it updating the lock file.
pub(super) fn unlocked(setup: &str) -> String {
    setup
        .replace("npm ci", "npm install")
        .replace(" --frozen-lockfile", "")
        .replace(" --immutable", "")
}

impl Engine<'_> {
    /// Puts the project's test values into the task folder, afresh: what ran there since may
    /// have changed them. Returns what to tell the person if that can't be done.
    pub(crate) fn place_env(&self, task: &mut Task, project: &Project) -> Result<Option<Event>> {
        let Some(path) = &project.env_file else {
            return Ok(None);
        };
        let content = match envfile::read(&project.repo, path) {
            Ok(content) => content,
            Err(error) => {
                let output = format!("{error:#}");
                return Ok(Some(Event::Stuck(Need::SetupFailed { output })));
            }
        };
        if !task.env_files.contains(path) {
            self.sandbox.exclude(&task.key(), &literal_pattern(path))?;
            task.env_files.push(path.clone());
        }
        self.sandbox.put(&task.key(), path, &content)?;
        Ok(None)
    }

    /// Has GitHub merge the base branch into the integration branch, so that the task starts
    /// from current code, or goes into it. Where it won't, the task goes on with the branch as
    /// it is, and what comes back says why. Only a project that isn't on GitHub is an error.
    fn update_branch(
        &self,
        task: &Task,
        project: &Project,
        branch: &str,
    ) -> Result<Option<String>> {
        let base = &project.base;
        let why = match self.forge.merge_branch(project.on_github()?, branch, base) {
            Ok(BranchUpdate::Current) => return Ok(None),
            Ok(BranchUpdate::Conflict) => "the two conflict".to_string(),
            Err(error) => format!("{error:#}"),
        };
        let so = match task.from_branch {
            Some(_) => format!("{branch} is behind {base}"),
            None => format!("this task started from {branch} as it was"),
        };
        Ok(Some(format!(
            "{base} could not be merged into {branch}, so {so}: {why}"
        )))
    }

    /// A project the app made has no tests until its first task has written them. Where that
    /// work is what this one starts from, the commands agreed for them apply.
    fn found_tests(&self, task: &mut Task, project: &Project, start: &str) -> Result<Project> {
        let (Gate::SetUp, Some(agreed)) = (project.gate, &project.agreed) else {
            return Ok(project.clone());
        };
        let files = projects::git(&project.repo, &["ls-tree", "-r", "--name-only", start])?;
        if !files.lines().any(protect::is_test_file) {
            return Ok(project.clone());
        }
        // on the base branch, every task from now on starts with them
        if task.from_branch.is_none() {
            let mut stored = self.store.project(&project.name)?;
            stored.gate = Gate::Tests;
            stored.checks = agreed.clone();
            self.store.save_project(&stored)?;
            self.note(task, "the project now has a test command")?;
            return Ok(stored);
        }
        task.tests_there = true;
        Ok(effective(project, task))
    }

    pub(super) fn prepare(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let key = task.key();
        // Why the integration branch may be behind the base branch, to say on the task.
        let mut behind = None;
        if task.after.is_some() {
            task.from_branch = work_before(self.store, task, project);
        }
        let local = local_start(task, project)?;
        let project = &self.found_tests(task, project, &local)?;
        // A pull request starts from what GitHub has, not from how old the local branch is.
        let start = if task.finish.opens_pr() {
            let base = task.pr_base(project);
            if base != project.base {
                self.forge
                    .ensure_branch(&project.repo, base, &project.base)?;
                behind = self.update_branch(task, project, base)?;
            }
            match task.from_branch {
                // the person's branch is wanted as they have it here
                Some(_) => local,
                None => self.forge.fetch(&project.repo, base)?,
            }
        } else {
            local
        };
        self.sandbox
            .create(&key, &project.repo, &start, &task.branch)?;
        let repo = self.repo(task);
        let head = repo.head()?;
        task.from_commit = task.from_branch.is_some().then(|| head.clone());
        task.start_report = None;
        task.base_commit = Some(head);
        task.tests_commit = None;
        task.plan = None;
        task.review = None;
        task.feedback = None;
        task.merging = None;
        task.check_report = None;
        task.handover = None;
        task.answered = None;
        task.warnings.clear();
        task.warnings.extend(behind);
        task.results.clear();
        task.formatters.clear();
        task.conversations.clear();
        task.polish = None;
        task.polished = false;
        task.asked_for_tests = false;
        task.asked_for_proof = false;
        task.disputed = false;
        self.store.clear_session(task.id)?;
        self.sandbox.exclude(&key, ALWAYS_EXCLUDED)?;
        match project.gate {
            Gate::Tests => {}
            Gate::SetUp => task.warnings.push(SETS_UP_TESTS.into()),
            Gate::Open => task
                .warnings
                .push("the project has no tests: nothing proves this works".into()),
        }
        task.env_files.clear();
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }

        // Versions are read from the base commit: what a task writes later can't choose tools.
        let base = task.base_commit.clone().context("the task has no base")?;
        let wanted = tools::wanted(&|file| repo.show(&base, file));
        if !wanted.is_empty() {
            self.note(task, &format!("getting {}", wanted.join(" ")))?;
            let result = self.sandbox.tools(&key, &wanted)?;
            if let Some(stuck) = setup_failed(result) {
                return Ok(stuck);
            }
        }

        if let Some(setup) = &project.checks.setup {
            let result = self.sandbox.run(&key, Profile::Setup, setup)?;
            if let Some(stuck) = setup_failed(result) {
                return Ok(stuck);
            }
        }
        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        task.formatters = self.formatters(task, project, &repo)?;
        // Whatever setup and the checks leave behind on untouched code is not part of the task.
        self.exclude_leftovers(task, &repo, |_| false)?;
        self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        if !outcome.passed {
            let Some(branch) = &task.from_branch else {
                return Ok(Event::Stuck(Need::BaselineFailing {
                    output: outcome.report,
                }));
            };
            // unfinished work often fails its checks: making them pass is part of the task
            let warning = format!(
                "{} already failed on {branch}, before any change",
                outcome.failed.join(" and ")
            );
            self.note(task, &warning)?;
            task.warnings.push(warning);
            task.start_report = Some(outcome.report);
        }
        if task.plan_step {
            return Ok(Event::Prepared);
        }
        // What setup saw stands where the plan would, for the agents and the screens.
        let brief = task.setup.as_ref().map(|setup| setup.brief.clone());
        let mut plan = Plan {
            summary: brief.unwrap_or_default(),
            task_type: match task.tests_first {
                true => TaskType::Feature,
                false => TaskType::Refactor,
            },
            steps: Vec::new(),
            interfaces: Vec::new(),
            risky_areas: Vec::new(),
            questions: Vec::new(),
            test_approach: String::new(),
            add_tests: false,
            no_tests: false,
            reading: Vec::new(),
            libraries: Vec::new(),
            notes: String::new(),
        };
        allow_for_gate(&mut plan, project);
        let write_tests = plan.writes_tests() && project.tester_writes(task.size);
        task.plan = Some(plan);
        Ok(Event::PreparedUnplanned { write_tests })
    }

    /// Makes the folder of a task whose kept branch is to change again, from the branch as the
    /// person's repository has it now. The new work then goes on top of theirs, and writing it
    /// back stays a plain fast-forward.
    pub(super) fn reopen(&self, task: &mut Task, project: &Project) -> Result<()> {
        let key = task.key();
        projects::ensure_branch(&project.repo, &task.branch)?;
        let start = format!("refs/heads/{}", task.branch);
        self.sandbox
            .create(&key, &project.repo, &start, &task.branch)?;
        // the folder is new: earlier conversations read another one
        self.store.clear_session(task.id)?;
        task.conversations.clear();
        task.answered = None;
        self.sandbox.exclude(&key, ALWAYS_EXCLUDED)?;
        task.env_files.clear();

        let repo = self.repo(task);
        let base = task.base_commit.clone().context("the task has no base")?;
        // the person may have rebased the branch: then it starts where it left the base branch
        if !repo.contains(&base) {
            let onto = format!("refs/heads/{}", project.base);
            self.sandbox
                .receive(&key, &project.repo, &[(&onto, "base")])?;
            task.base_commit = Some(repo.merge_base("refs/bigpace/base", "HEAD")?);
        }
        let base = task.base_commit.clone().context("the task has no base")?;
        let wanted = tools::wanted(&|file| repo.show(&base, file));
        if !wanted.is_empty() {
            self.note(task, &format!("getting {}", wanted.join(" ")))?;
            let result = self.sandbox.tools(&key, &wanted)?;
            ensure!(result.ok, "getting the tools failed:\n{}", result.output);
        }
        if let Some(setup) = &project.checks.setup {
            let result = self.sandbox.run(&key, Profile::Setup, &unlocked(setup))?;
            ensure!(result.ok, "setup failed:\n{}", result.output);
            // what installing wrote is not part of the change
            self.exclude_leftovers(task, &repo, |_| false)?;
            self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        }
        task.reopen = false;
        Ok(())
    }

    /// The formatters the untouched code passes: what agents write is then put through them.
    pub(super) fn formatters(
        &self,
        task: &Task,
        project: &Project,
        repo: &Repo,
    ) -> Result<Vec<String>> {
        let base = task.base_commit.clone().context("the task has no base")?;
        let found = format::find(&project.checks, &repo.files(&base)?, &|file| {
            repo.show(&base, file)
        });
        let mut kept = Vec::new();
        for formatter in found {
            let check = &formatter.check;
            if self.sandbox.run(&task.key(), Profile::Checks, check)?.ok {
                self.note(
                    task,
                    &format!("new code is formatted with `{}`", formatter.fix),
                )?;
                kept.push(formatter.fix);
            } else {
                self.note(
                    task,
                    &format!("not formatting: `{check}` fails on the code as it is"),
                )?;
            }
        }
        Ok(kept)
    }

    /// Puts what was just written through the project's formatters. Where one fails, the checks
    /// have their say.
    pub(super) fn tidy(&self, task: &Task) -> Result<()> {
        // a merge brings in what others wrote, which is theirs to format
        if task.merging.is_some() {
            return Ok(());
        }
        for fix in &task.formatters {
            if !self.sandbox.run(&task.key(), Profile::Checks, fix)?.ok {
                self.note(task, &format!("`{fix}` failed"))?;
            }
        }
        Ok(())
    }
}
