//! Runs the steps of a task. Each step does its work, checks the result itself and returns an
//! event; the state machine decides what comes next.

mod implement;
mod plan;
mod prepare;
mod review;
mod runs;
mod setup;
mod tester;

use std::path::PathBuf;

use anyhow::{Result, bail};
use serde::Deserialize;

use crate::agent::AgentRunner;
use crate::git::Repo;
use crate::github::Forge;
use crate::lookup::Web;
use crate::newtask;
use crate::protect;
use crate::publish;
use crate::sandbox::{CommandResult, Sandbox};
use crate::state::{Event, Need, State, transition};
use crate::store::Store;
use crate::task::{Gate, Project, Task};

pub(crate) use self::implement::has_markers;
pub(crate) use self::implement::scripts_changed;
use self::implement::scripts_compared_with;
use self::plan::allow_for_gate;
use self::prepare::local_start;
use self::prepare::unlocked;
use self::review::spoils_polish;
use self::runs::Answer;
use self::setup::runs_by_itself;
pub(crate) use self::tester::Expected;

/// Never committed, whatever the project's .gitignore says.
pub(crate) const ALWAYS_EXCLUDED: &str = "node_modules/\ntarget/\n.venv/\n__pycache__/\n*.pyc\n\
                               .pytest_cache/\n.yarn/cache/\n.pnpm-store/\n.bigpace-screenshots/\n";

pub struct Engine<'a> {
    pub store: &'a Store,
    pub sandbox: &'a dyn Sandbox,
    pub agent: &'a dyn AgentRunner,
    pub forge: &'a dyn Forge,
    /// Where documentation is looked up.
    pub web: &'a dyn Web,
    pub logs: PathBuf,
    /// Shows a line about a task.
    pub progress: &'a dyn Fn(u64, &str),
}

#[derive(Deserialize)]
struct WorkerAnswer {
    summary: Option<String>,
    question: Option<String>,
    /// From a tester that wrote none.
    no_tests: Option<NoTests>,
    disputed_test: Option<Dispute>,
    /// From a tester asked to set tests up.
    test_command: Option<String>,
    setup_command: Option<String>,
}

#[derive(Default, Deserialize)]
struct NoTests {
    #[serde(default)]
    expected: bool,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize)]
struct Dispute {
    file: String,
    reason: String,
}

/// How a warning about an implementer's tests begins. Each round's proof replaces them.
const ABOUT_TESTS: &str = "tests: ";

/// What a task that is to set up a project's tests is marked with.
pub(crate) const SETS_UP_TESTS: &str = "this task sets up the tests: read them before merging";

/// Stands between a changed file and the risky path it is in, in a warning.
const IN_A_RISKY_PATH: &str = " is in a risky path (";

/// Whether a warning only says where the change is, not that its checks can't be relied on.
pub(crate) fn about_a_risky_path(warning: &str) -> bool {
    warning.contains(IN_A_RISKY_PATH) && warning.ends_with(')')
}

/// The event that stops a task whose tools or setup command failed; none if it worked.
pub(crate) fn setup_failed(result: CommandResult) -> Option<Event> {
    let output = result.output;
    (!result.ok).then_some(Event::Stuck(Need::SetupFailed { output }))
}

/// Notes on the task which changed files the person should look at themselves.
fn warn_about<'a>(task: &mut Task, project: &Project, paths: impl Iterator<Item = &'a str>) {
    let paths: Vec<&str> = paths.collect();
    let checking = paths
        .iter()
        .filter(|path| protect::is_check_config(path))
        .map(|path| format!("{path} changes how checks or commits work"));
    let risky = paths.iter().filter_map(|changed| {
        let under = |path: &&String| protect::is_under(changed, path);
        let path = project.risky_paths.iter().find(under)?;
        Some(format!("{changed}{IN_A_RISKY_PATH}{path})"))
    });
    for warning in checking.chain(risky).collect::<Vec<_>>() {
        if !task.warnings.contains(&warning) {
            task.warnings.push(warning);
        }
    }
}

/// The project as this task sees it: where it has no tests of its own, the task's commands.
pub(crate) fn effective(project: &Project, task: &Task) -> Project {
    let mut project = project.clone();
    if project.gate == Gate::SetUp
        && task.tests_there
        && let Some(agreed) = &project.agreed
    {
        project.gate = Gate::Tests;
        project.checks = agreed.clone();
    }
    if project.gate != Gate::Tests {
        project.checks.test = task.test_command.clone().unwrap_or_default();
        if task.setup_command.is_some() {
            project.checks.setup.clone_from(&task.setup_command);
        }
    }
    project
}

/// An agent's command, if it is one line of a sensible length.
pub(crate) fn one_command(command: Option<String>) -> Option<String> {
    let command = command?.trim().to_string();
    let fine = !command.is_empty()
        && command.chars().count() <= 200
        && !command.chars().any(char::is_control);
    fine.then_some(command)
}

pub(crate) fn author(project: &Project) -> (&str, &str) {
    (&project.author_name, &project.author_email)
}

/// The line for git's exclude list that matches exactly this path.
pub(crate) fn literal_pattern(path: &str) -> String {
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

impl Engine<'_> {
    /// Runs a task's steps until it is done, needs a person or has to wait. Stop and pause
    /// requests are acted on between steps; a step they cut short is thrown away.
    pub fn advance(&self, id: u64) -> Result<Task> {
        let mut task = self.store.task(id)?;
        let mut project = self.store.project(&task.project)?;
        loop {
            if let Some(request) = self.store.take_request(id)? {
                if transition(&task.state, request.event(), task.max_rounds).is_ok() {
                    self.apply(&mut task, request.event())?;
                }
                // the step it cut short may have just told GitHub to merge
                publish::disarm(self.store, self.forge, id)?;
                break;
            }
            if !task.state.is_running() {
                break;
            }
            let preparing = task.state == State::Preparing;
            let result = self.step(&mut task, &project);
            // preparing can find that the project has tests by now
            if preparing {
                project = self.store.project(&task.project)?;
            }
            if self.store.request(id)?.is_some() {
                task = self.store.task(id)?;
                continue;
            }
            if result.is_ok() {
                task.answered = None;
            }
            let mut event = result.unwrap_or_else(|error| {
                Event::Stuck(Need::StepFailed {
                    reason: format!("{error:#}"),
                })
            });
            if let Some(why) = spoils_polish(&task, &event) {
                self.drop_polish(&mut task, &why)?;
                event = Event::PolishDropped;
            }
            self.apply(&mut task, event)?;
            if task.state == State::SetupReady && runs_by_itself(&task, &project) {
                task = newtask::confirm_for_trusted(self.store, id)?;
            }
        }
        Ok(task)
    }

    fn apply(&self, task: &mut Task, event: Event) -> Result<()> {
        task.state = transition(&task.state, event, task.max_rounds)?;
        if !task.state.keeps_session() {
            self.store.clear_session(task.id)?;
        }
        let mut label = task.state.label(task.max_rounds);
        if let State::Waiting { until, .. } = task.state {
            label = format!("{label} until {}", self.store.clock(until)?);
        }
        self.store.save_task(task)?;
        self.note(task, &label)
    }

    /// Adds a line to the task's history and shows it.
    pub(crate) fn note(&self, task: &Task, text: &str) -> Result<()> {
        (self.progress)(task.id, text);
        self.store.log(task.id, text)
    }

    pub(super) fn step(&self, task: &mut Task, project: &Project) -> Result<Event> {
        if task.state == State::Preparing {
            task.test_command = None;
            task.setup_command = None;
            task.verify_tests = false;
            task.tests_there = false;
        }
        let project = &effective(project, task);
        // the app was stopped while tests were being tried: what is there is not the work
        if task.proving {
            self.restore_folder(task)?;
            task.proving = false;
        }
        if task.reopen {
            self.reopen(task, project)?;
        }
        match task.state {
            State::SettingUp => self.set_up(task, project),
            State::Preparing => self.prepare(task, project),
            State::Planning => self.plan(task, project),
            State::WritingTests { .. } => self.write_tests(task, project),
            State::Implementing { round } => self.implement(task, project, round),
            State::Reviewing { .. } => self.review(task, project),
            State::Finishing { .. } => self.finish(task, project),
            State::Updating => self.update(task, project),
            State::CheckingBack => self.check_back(task, project),
            _ => bail!("there is no step for this state"),
        }
    }

    pub(crate) fn repo(&self, task: &Task) -> Repo<'_> {
        Repo {
            sandbox: self.sandbox,
            task: task.key(),
            keep_out: task.env_files.clone(),
        }
    }

    /// How a round ended: kept for the panel, and put in the timeline.
    pub(crate) fn record(&self, task: &mut Task, round: u32, ended: &str) -> Result<()> {
        // a pass over a change that passed is no round, and mustn't read as one that failed
        if task.polish.is_some() {
            return self.note(task, &format!("fixing small findings: {ended}"));
        }
        let line = format!("Round {round}: {ended}");
        self.note(task, &line)?;
        task.results.push(line);
        Ok(())
    }

    /// Puts the folder back to the last commit: what was tried there, by a planner's or a
    /// reviewer's commands among others, is no part of the work.
    pub(crate) fn restore_folder(&self, task: &Task) -> Result<()> {
        self.repo(task).as_committed()
    }

    /// Keeps what setup and checks left in the folder out of the task, apart from `keep`.
    pub(crate) fn exclude_leftovers(
        &self,
        task: &Task,
        repo: &Repo,
        keep: impl Fn(&str) -> bool,
    ) -> Result<()> {
        let leftovers: String = repo
            .untracked()?
            .split_terminator('\0')
            .filter(|path| !keep(path))
            .map(literal_pattern)
            .collect();
        self.sandbox.exclude(&task.key(), &leftovers)
    }
}

impl WorkerAnswer {
    fn question(&self) -> Option<Event> {
        let text = self.question.as_deref()?.trim();
        (!text.is_empty()).then(|| Event::Stuck(Need::Question { text: text.into() }))
    }
}

#[cfg(test)]
pub(crate) mod tests;
