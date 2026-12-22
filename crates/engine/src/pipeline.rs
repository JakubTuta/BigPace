//! Runs the steps of a task. Each step does its work, checks the result itself and returns an
//! event; the state machine decides what comes next.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::agent::{AgentEnd, AgentRequest, AgentRunner};
use crate::checks;
use crate::git::{Change, Repo};
use crate::models::Role;
use crate::prompts;
use crate::protect;
use crate::sandbox::{Profile, Sandbox};
use crate::state::{Event, Need, State, transition};
use crate::store::Store;
use crate::task::{Plan, Project, Review, Size, Task};

/// Never committed, whatever the project's .gitignore says.
const ALWAYS_EXCLUDED: &str = "node_modules/\ntarget/\n.venv/\n__pycache__/\n*.pyc\n\
                               .pytest_cache/\n";

pub struct Engine<'a> {
    pub store: &'a Store,
    pub sandbox: &'a dyn Sandbox,
    pub agent: &'a dyn AgentRunner,
    pub logs: PathBuf,
    pub progress: &'a dyn Fn(&str),
}

#[derive(Deserialize)]
struct ImplementerAnswer {
    disputed_test: Option<Dispute>,
}

#[derive(Deserialize)]
struct Dispute {
    file: String,
    reason: String,
}

/// An agent's answer, or the event that ends the step because there is none.
enum Answer<T> {
    Got(T),
    Stop(Event),
}

impl Engine<'_> {
    /// Works on a task until it is done or needs a person. Also how a stuck task is retried.
    pub fn run(&self, id: u64) -> Result<Task> {
        let mut task = self.store.task(id)?;
        let project = self.store.project(&task.project)?;
        match task.state {
            State::New => self.apply(&mut task, Event::Started)?,
            State::NeedsYou { .. } => self.apply(&mut task, Event::Retried)?,
            _ => {}
        }
        while task.state.is_running() {
            let event = self.step(&mut task, &project).unwrap_or_else(|error| {
                Event::Stuck(Need::StepFailed {
                    reason: format!("{error:#}"),
                })
            });
            self.apply(&mut task, event)?;
        }
        Ok(task)
    }

    pub fn approve(&self, id: u64) -> Result<Task> {
        let mut task = self.store.task(id)?;
        let Some(plan) = &task.plan else {
            bail!("there is no plan to approve");
        };
        let write_tests = plan.task_type.writes_tests_first();
        self.apply(&mut task, Event::Approved { write_tests })?;
        self.run(id)
    }

    pub fn request_changes(&self, id: u64, comment: &str) -> Result<Task> {
        let mut task = self.store.task(id)?;
        task.feedback = Some(format!(
            "The person asked for changes to the plan:\n{comment}"
        ));
        self.apply(&mut task, Event::ChangesRequested)?;
        self.run(id)
    }

    fn apply(&self, task: &mut Task, event: Event) -> Result<()> {
        task.state = transition(&task.state, event, task.max_rounds)?;
        let label = task.state.label(task.max_rounds);
        self.store.save_task(task)?;
        self.note(task, &label)
    }

    /// Adds a line to the task's history and shows it.
    fn note(&self, task: &Task, text: &str) -> Result<()> {
        (self.progress)(text);
        self.store.log(task.id, text)
    }

    fn step(&self, task: &mut Task, project: &Project) -> Result<Event> {
        match task.state {
            State::Preparing => self.prepare(task, project),
            State::Planning => self.plan(task, project),
            State::WritingTests => self.write_tests(task, project),
            State::Implementing { round } => self.implement(task, project, round),
            State::Reviewing { .. } => self.review(task, project),
            State::Finishing => self.finish(task, project),
            _ => bail!("there is no step for this state"),
        }
    }

    fn repo(&self, task: &Task) -> Repo<'_> {
        Repo {
            sandbox: self.sandbox,
            task: task.key(),
        }
    }

    fn ask<T: DeserializeOwned>(
        &self,
        task: &Task,
        role: Role,
        prompt: String,
        last_round: bool,
    ) -> Result<Answer<T>> {
        let base = task
            .base_commit
            .as_deref()
            .context("the task has no base")?;
        // From the base commit, not the folder: task code can't change what agents are told.
        let project_instructions = self.repo(task).show(base, "CLAUDE.md");
        let model = role.model(task.size, last_round);
        let number = self.store.history(task.id)?.len();
        let request = AgentRequest {
            task: task.key(),
            role,
            model,
            prompt,
            instructions: prompts::instructions(role, project_instructions.as_deref()),
            schema: prompts::schema(role),
            log: self
                .logs
                .join(task.key())
                .join(format!("{number:03}-{}.jsonl", role.name())),
        };
        self.note(task, &format!("{} started ({model})", role.name()))?;
        let report = self.agent.run(&request)?;
        if let Some(usage) = report.usage {
            let text = format!(
                "usage: 5-hour {:.0}%, week {:.0}%",
                usage.five_hour * 100.0,
                usage.seven_day * 100.0
            );
            self.note(task, &text)?;
        }
        Ok(match report.end {
            AgentEnd::Ok(value) => Answer::Got(parse(role, value)?),
            AgentEnd::UsageLimit { resets_at } => {
                Answer::Stop(Event::Stuck(Need::UsageLimit { resets_at }))
            }
            AgentEnd::Blocked(reason) => Answer::Stop(Event::Stuck(Need::Blocked { reason })),
            AgentEnd::Failed(reason) => Answer::Stop(Event::Stuck(Need::StepFailed { reason })),
        })
    }

    fn prepare(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let key = task.key();
        self.sandbox
            .create(&key, &project.repo, &project.base, &task.branch)?;
        let repo = self.repo(task);
        task.base_commit = Some(repo.head()?);
        task.tests_commit = None;
        task.plan = None;
        task.review = None;
        task.feedback = None;
        task.check_report = None;
        task.warnings.clear();
        self.sandbox.exclude(&key, ALWAYS_EXCLUDED)?;

        if let Some(setup) = &project.checks.setup {
            let result = self.sandbox.run(&key, Profile::Setup, setup)?;
            if !result.ok {
                return Ok(Event::Stuck(Need::SetupFailed {
                    output: result.output,
                }));
            }
        }
        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        // Whatever setup and the checks leave behind on untouched code is not part of the task.
        let leftovers: String = repo
            .untracked()?
            .split_terminator('\0')
            .map(literal_pattern)
            .collect();
        self.sandbox.exclude(&key, &leftovers)?;
        self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        Ok(if outcome.passed {
            Event::Prepared
        } else {
            Event::Stuck(Need::BaselineFailing {
                output: outcome.report,
            })
        })
    }

    fn plan(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let prompt = prompts::planner(task, project);
        let plan: Plan = match self.ask(task, Role::Planner, prompt, false)? {
            Answer::Got(plan) => plan,
            Answer::Stop(event) => return Ok(event),
        };
        let needs_approval = task.plan_first
            || task.size == Size::Critical
            || !plan.risky_areas.is_empty()
            || !plan.questions.is_empty();
        let write_tests = plan.task_type.writes_tests_first();
        task.plan = Some(plan);
        task.feedback = None;
        Ok(Event::Planned {
            needs_approval,
            write_tests,
        })
    }

    fn write_tests(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let prompt = prompts::worker(task, project);
        match self.ask::<Value>(task, Role::Tester, prompt, false)? {
            Answer::Got(_) => {}
            Answer::Stop(event) => return Ok(event),
        }
        let repo = self.repo(task);
        let head = repo.head()?;
        let (tests, others): (Vec<Change>, Vec<Change>) = repo
            .stage_and_compare(&head)?
            .into_iter()
            .partition(|change| protect::is_test_file(&change.path));
        for change in &others {
            repo.restore(&head, change)?;
            self.note(
                task,
                &format!("undid the tester's change to {}", change.path),
            )?;
        }
        if tests.is_empty() {
            task.feedback = Some("You wrote no test files.".into());
            return Ok(Event::Stuck(Need::NoTestsWritten));
        }
        let result = self
            .sandbox
            .run(&task.key(), Profile::Checks, &project.checks.test)?;
        if result.ok {
            task.feedback = Some(
                "The tests passed before the change existed. Make them check what is missing."
                    .into(),
            );
            return Ok(Event::Stuck(Need::NewTestsPass));
        }
        repo.commit(author(project), &format!("test: {}", task.title))?;
        task.tests_commit = Some(repo.head()?);
        task.feedback = None;
        Ok(Event::TestsWritten)
    }

    fn implement(&self, task: &mut Task, project: &Project, round: u32) -> Result<Event> {
        let prompt = prompts::worker(task, project);
        let last = round >= task.max_rounds;
        let answer: ImplementerAnswer = match self.ask(task, Role::Implementer, prompt, last)? {
            Answer::Got(answer) => answer,
            Answer::Stop(event) => return Ok(event),
        };
        let key = task.key();
        let repo = self.repo(task);
        if let Some(dispute) = answer.disputed_test {
            // The attempt is built on a test that may be wrong: start again from the commit.
            self.sandbox.git(&key, &["reset", "-q", "--hard", "HEAD"])?;
            self.sandbox.git(&key, &["clean", "-fdq"])?;
            task.feedback = Some(format!(
                "The implementer says the test in {} is wrong: {}. Check it, and fix it if so.",
                dispute.file, dispute.reason
            ));
            return Ok(Event::Stuck(Need::TestDisputed {
                file: dispute.file,
                reason: dispute.reason,
            }));
        }

        // The test gate: everything the last commit protects goes back.
        let head = repo.head()?;
        let mut changes = repo.stage_and_compare(&head)?;
        let mut undone = Vec::new();
        for change in changes.iter().filter(|c| protect::is_test_file(&c.path)) {
            repo.restore(&head, change)?;
            undone.push(change.path.clone());
        }
        let mut problems = String::new();
        if !undone.is_empty() {
            let list = undone.join(", ");
            self.note(task, &format!("undid changes to test files: {list}"))?;
            problems.push_str(&format!("Your changes to test files were undone: {list}\n"));
        }
        if scripts_changed(&repo, &head) {
            task.feedback =
                Some("You changed \"scripts\" in package.json. They run the checks.".into());
            return Ok(Event::ChecksFailed);
        }

        if let Some(setup) = &project.checks.setup
            && changes.iter().any(|c| protect::is_manifest(&c.path))
        {
            // `npm ci` refuses a manifest the lock file doesn't match yet
            let setup = setup.replace("npm ci", "npm install");
            let result = self.sandbox.run(&key, Profile::Setup, &setup)?;
            if !result.ok {
                task.feedback = Some(format!("Setup failed:\n{}", result.output));
                return Ok(Event::ChecksFailed);
            }
            changes = repo.stage_and_compare(&head)?;
        }
        for change in changes.iter().filter(|c| protect::is_check_config(&c.path)) {
            let warning = format!("{} changes how checks or commits work", change.path);
            if !task.warnings.contains(&warning) {
                task.warnings.push(warning);
            }
        }

        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        if !outcome.passed {
            task.feedback = Some(format!("{problems}{}", outcome.report));
            return Ok(Event::ChecksFailed);
        }
        // Commits what was staged before the checks ran, so their output stays out.
        let message = if task.review.is_some() {
            format!("{}: review fixes", task.title)
        } else {
            task.title.clone()
        };
        let committed = repo.commit(author(project), &message)?;
        if !committed && task.base_commit.as_deref() == Some(head.as_str()) {
            task.feedback = Some(format!("{problems}You changed nothing."));
            return Ok(Event::ChecksFailed);
        }
        task.check_report = Some(outcome.report);
        task.feedback = None;
        Ok(Event::ChecksPassed)
    }

    fn review(&self, task: &mut Task, _project: &Project) -> Result<Event> {
        let base = task.base_commit.clone().context("the task has no base")?;
        let prompt = prompts::reviewer(task, &self.repo(task).diff(&base)?);
        let review: Review = match self.ask(task, Role::Reviewer, prompt, false)? {
            Answer::Got(review) => review,
            Answer::Stop(event) => return Ok(event),
        };
        if review.done_when.len() != task.done_when.len() {
            bail!("the reviewer didn't judge every \"Done when\" item");
        }
        let passes = review.passes(task.done_when.len());
        if !passes {
            let mut feedback = String::from("The review found:\n");
            for (item, verdict) in task.done_when.iter().zip(&review.done_when) {
                if !verdict.met {
                    feedback.push_str(&format!("- not done: {item}: {}\n", verdict.evidence));
                }
            }
            for finding in review.findings.iter().filter(|f| f.blocking) {
                feedback.push_str(&format!("- {} {}\n", finding.file, finding.description));
            }
            task.feedback = Some(feedback);
        }
        task.review = Some(review);
        Ok(if passes {
            Event::ReviewPassed
        } else {
            Event::ReviewFailed
        })
    }

    fn finish(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let base = task
            .base_commit
            .as_deref()
            .context("the task has no base")?;
        self.sandbox
            .export(&task.key(), &project.repo, base, &task.branch)?;
        Ok(Event::Exported)
    }
}

fn author(project: &Project) -> (&str, &str) {
    (&project.author_name, &project.author_email)
}

fn parse<T: DeserializeOwned>(role: Role, value: Value) -> Result<T> {
    serde_json::from_value(value)
        .with_context(|| format!("the {}'s answer has the wrong shape", role.name()))
}

/// The line for git's exclude list that matches exactly this path.
fn literal_pattern(path: &str) -> String {
    let mut pattern = String::from("/");
    for character in path.chars() {
        if matches!(character, '*' | '?' | '[' | '\\' | ' ') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push('\n');
    pattern
}

/// The check commands run package.json scripts, so the implementer can't change those.
fn scripts_changed(repo: &Repo, commit: &str) -> bool {
    let scripts = |text: Option<String>| {
        text.and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .map(|package| package["scripts"].clone())
    };
    match scripts(repo.show(commit, "package.json")) {
        Some(before) => scripts(repo.show_staged("package.json")) != Some(before),
        None => false,
    }
}

#[cfg(test)]
mod tests;
