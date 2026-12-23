//! What the main panel says about one task: what its state means, what can be done, and what has
//! happened. Like the list, the screens only draw it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

use crate::commands;
use crate::newtask;
use crate::overview;
use crate::publish;
use crate::queue;
use crate::state::{Need, State};
use crate::store::{Entry, Store};
use crate::task::{Alert, Finding, Gate, Plan, Project, Task};

/// Rounds listed under "Latest result".
const RESULTS_SHOWN: usize = 4;
/// Things the agent did last, shown while it works.
const ACTIVITY_SHOWN: usize = 3;
/// How much of the end of an agent's log is read for them.
const LOG_TAIL: u64 = 64 * 1024;

#[derive(Debug, Serialize)]
pub struct Detail {
    /// Setup has a suggestion for the person to confirm: the panel shows its form.
    pub confirm_setup: bool,
    /// The task's own text.
    pub description: String,
    /// What the person said about it when adding it, and since.
    pub notes: Vec<String>,
    /// What the task was started with, and the models that have worked on it.
    pub settings: Vec<Fact>,
    /// The queue a held task is in, and its place there.
    pub spot: Option<String>,
    /// Which state of the task this shows. An action is refused if the task has moved on.
    pub seen: String,
    pub sentence: String,
    /// Risky areas and other things to look at before going on.
    pub cautions: Vec<String>,
    /// The main one first.
    pub actions: Vec<Action>,
    pub stage: Stage,
    pub sections: Vec<Section>,
    pub done_when: Vec<Criterion>,
    /// Newest first.
    pub timeline: Vec<Moment>,
    /// The GitHub issue the task came from.
    pub issue: Option<u64>,
    /// Comments on its pull request can be sent to the agents.
    pub comments: bool,
    /// A change asked of its pull request can say that the tests have to change too.
    pub asks_tests: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Has an agent size the task and suggest how to work on it.
    SetUp,
    /// Opens the confirmed setup of a task that hasn't started.
    ChangeSetup,
    Start,
    Approve,
    RequestChanges,
    Answer,
    Retry,
    Pause,
    Stop,
    OpenPr,
    /// Forgets a task that was never started.
    Remove,
    MoveUp,
    MoveDown,
    ContinueQueue,
    /// The app opens the form on the task, to change it or to make another like it.
    Edit,
    Duplicate,
    /// Forgets a stopped task and throws away its work.
    Delete,
    /// Merges into an open pull request what its base and its branch have got since.
    Update,
    /// The app shows the system check.
    HowToFix,
}

#[derive(Debug, Serialize)]
pub struct Action {
    pub kind: Kind,
    pub label: String,
    /// A question to put in place of the buttons before doing it.
    pub ask: Option<Ask>,
}

#[derive(Debug, Serialize)]
pub struct Ask {
    pub question: String,
    pub confirm: String,
    pub cancel: String,
    pub input: Input,
}

/// Whether the question has a text area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Input {
    None,
    Optional,
    Required,
}

/// Of Setup, Plan, Tests, Implement, Review and Merge: how many are behind, and which is in
/// hand.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Stage {
    pub finished: usize,
    pub current: Option<usize>,
}

/// A titled block: lines of text, then output in its own scrolling box.
#[derive(Debug, Serialize)]
pub struct Section {
    pub title: String,
    pub lines: Vec<String>,
    pub code: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Criterion {
    pub text: String,
    /// The reviewer's verdict, once there is one that still holds.
    pub met: Option<bool>,
    pub evidence: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Fact {
    pub name: &'static str,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct Moment {
    pub when: String,
    pub text: String,
    pub tone: Tone,
}

/// What kind of thing happened, so that the timeline can be read at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// It waited for the person.
    Needs,
    /// Something failed.
    Failed,
    /// Something to look at.
    Caution,
    /// Something passed or finished.
    Passed,
    /// An agent or a step at work.
    Working,
    Waiting,
    /// The person did or said something.
    You,
    Plain,
}

/// The tone of a line of the history, going by the words the engine writes.
fn tone(text: &str) -> Tone {
    let starts = |words: &[&str]| words.iter().any(|word| text.starts_with(word));
    // a round's result: "Round 2: tests failed"
    if text.starts_with("Round ") {
        return match text {
            _ if text.ends_with("passed") || text.ends_with("passed review") => Tone::Passed,
            _ => Tone::Failed,
        };
    }
    if starts(&["Needs you:", "Plan ready", "PR ready", "Setup ready"]) {
        Tone::Needs
    } else if starts(&["CI failed", "could not"]) {
        Tone::Failed
    } else if text == "on GitHub: Approved" {
        Tone::Passed
    } else if starts(&[
        "on GitHub:",
        "undid ",
        "no CI ran",
        "not merging",
        "the pull request was changed",
    ]) {
        Tone::Caution
    } else if starts(&["Branch kept", "Merged", "opened "]) {
        Tone::Passed
    } else if starts(&[
        "Waiting for the usage limit",
        "Paused",
        "queued in",
        "scheduled for",
    ]) {
        Tone::Waiting
    } else if starts(&["you ", "Stopped by you"]) {
        Tone::You
    } else if starts(&[
        "Setting up",
        "Preparing",
        "Planning",
        "Writing tests",
        "Implementing",
        "Reviewing",
        "Finishing",
        "Waiting for CI",
        "getting ",
    ]) || text.contains(" started (")
        || text.contains(" continued (")
    {
        Tone::Working
    } else {
        Tone::Plain
    }
}

/// Names the state a task is in, and since when.
pub fn stamp(task: &Task) -> String {
    let state = serde_json::to_string(&task.state).unwrap_or_default();
    format!("{}:{state}", task.since)
}

/// `logs` is where agent logs are.
pub fn detail(store: &Store, logs: &Path, id: u64, now: u64) -> Result<Detail> {
    let task = store.task(id)?;
    let working = overview::working_on(store, &task, now)?;
    let project = store.project(&task.project)?;
    let history = store.history(id)?;

    let mut cautions = Vec::new();
    if let Some(plan) = &task.plan
        && !plan.risky_areas.is_empty()
    {
        cautions.push(format!("Risky area: {}", plan.risky_areas.join(", ")));
    }
    cautions.extend(task.warnings.iter().map(|w| format!("Check this: {w}")));
    let followed = task.state.is_watched()
        || matches!(task.state, State::NeedsYou { .. } | State::Stopped { .. });
    if let Some(problem) = task.pr.as_ref().and_then(|pr| pr.problem.as_ref())
        && followed
    {
        cautions.push(format!("Couldn't look at the pull request: {problem}"));
    }

    let mut sections = sections(store, &task, &project, &history, working)?;
    if working && let Some(role) = role_of(&task.state) {
        let lines = activity(&logs.join(task.key()), role, &task.key());
        if !lines.is_empty() {
            sections.push(section("Latest from the agent", lines));
        }
    }

    let held = queue::held(store, &store.tasks()?, &task)?;
    let sentence = match &held {
        Some(held) => held.sentence.clone(),
        None => sentence(store, &task, &history, working)?,
    };

    Ok(Detail {
        confirm_setup: task.state == State::SetupReady,
        description: task.description.clone(),
        notes: task.notes.clone(),
        settings: facts(store, &task, &project)?,
        spot: held.and_then(|held| held.spot),
        seen: stamp(&task),
        sentence,
        cautions,
        actions: offered(store, &task)?,
        stage: stage(&task.state),
        sections,
        done_when: criteria(&task),
        timeline: timeline(&history, working, now),
        issue: task.issue,
        comments: commands::takes_comments(&task),
        asks_tests: task.pr.is_some() && project.gate != Gate::Open,
    })
}

fn facts(store: &Store, task: &Task, project: &Project) -> Result<Vec<Fact>> {
    let fact = |name, value: String| Fact { name, value };
    let finish = newtask::choices(project)
        .into_iter()
        .find(|choice| choice.value == task.finish)
        .map(|choice| choice.label);
    // before setup there is nothing chosen to speak of, and at setup the form says it
    if matches!(
        task.state,
        State::New | State::SettingUp | State::SetupReady
    ) {
        return Ok(Vec::new());
    }
    let mut list = vec![
        fact("Size", format!("{:?}", task.size)),
        fact(
            "Plan",
            match (task.plan_step, task.plan_first) {
                (false, _) => "No plan step",
                (true, true) => "Written, and you approve it",
                (true, false) => "Written, no approval",
            }
            .into(),
        ),
        fact(
            "Fix rounds",
            match task.max_rounds {
                1 => "One attempt".into(),
                rounds => format!("Up to {rounds}"),
            },
        ),
        fact("When it's done", finish.unwrap_or_default().into()),
    ];
    let mut models: Vec<String> = Vec::new();
    for run in store.runs(task.id)? {
        let effort = run.effort.map(|effort| format!(" ({})", effort.name()));
        let used = format!("{} {}{}", run.role, run.model, effort.unwrap_or_default());
        if !models.contains(&used) {
            models.push(used);
        }
    }
    if !models.is_empty() {
        list.push(fact("Models used", models.join(", ")));
    }
    Ok(list)
}

fn action(kind: Kind, label: &str) -> Action {
    Action {
        kind,
        label: label.into(),
        ask: None,
    }
}

fn asking(kind: Kind, label: &str, question: &str, confirm: &str, input: Input) -> Action {
    Action {
        kind,
        label: label.into(),
        ask: Some(Ask {
            question: question.into(),
            confirm: confirm.into(),
            cancel: "Cancel".into(),
            input,
        }),
    }
}

/// What a person can do with the task as it stands, with what its queue allows.
pub fn offered(store: &Store, task: &Task) -> Result<Vec<Action>> {
    let mut list = actions(task);
    if task.state != State::Ready {
        return Ok(list);
    }
    let Some(name) = &task.queue else {
        return Ok(list);
    };
    let tasks = store.tasks()?;
    let line = queue::waiting(&tasks, name);
    if queue::held(store, &tasks, task)?.is_some_and(|held| held.paused) {
        list.insert(0, action(Kind::ContinueQueue, "Continue queue"));
    }
    let index = line.iter().position(|other| other.id == task.id);
    if index.is_some_and(|index| index > 0) {
        list.push(action(Kind::MoveUp, "Move up"));
    }
    if index.is_some_and(|index| index + 1 < line.len()) {
        list.push(action(Kind::MoveDown, "Move down"));
    }
    Ok(list)
}

/// What a person can do with the task as it stands, whatever else there is.
fn actions(task: &Task) -> Vec<Action> {
    let stop = || Action {
        kind: Kind::Stop,
        label: "Stop".into(),
        ask: Some(Ask {
            question: "Stop this task? Its work so far and its branch are kept.".into(),
            confirm: "Stop task".into(),
            cancel: "Keep it".into(),
            input: Input::None,
        }),
    };
    let open_pr = || task.pr.as_ref().map(|_| action(Kind::OpenPr, "Open PR"));
    let changes = |what: &str, confirm: &str| {
        let question = format!("What should change in the {what}?");
        asking(
            Kind::RequestChanges,
            "Request changes",
            &question,
            confirm,
            Input::Required,
        )
    };
    // for a task that nothing has been written for
    let remove = || {
        let mut remove = asking(
            Kind::Remove,
            "Remove",
            "Remove this task? Nothing has been written for it.",
            "Remove task",
            Input::None,
        );
        if let Some(ask) = &mut remove.ask {
            ask.cancel = "Keep it".into();
        }
        remove
    };
    let mut list = Vec::new();
    match &task.state {
        State::New => {
            list.push(action(Kind::SetUp, "Run setup"));
            list.push(action(Kind::Edit, "Edit"));
            list.push(remove());
        }
        State::SetupReady => {
            list.push(action(Kind::SetUp, "Run setup again"));
            list.push(action(Kind::Edit, "Edit"));
            list.push(remove());
        }
        State::Ready => {
            list.push(action(Kind::Start, "Start now"));
            list.push(action(Kind::ChangeSetup, "Change setup"));
            list.push(action(Kind::Edit, "Edit"));
            list.push(remove());
        }
        State::PlanReady => {
            list.push(action(Kind::Approve, "Approve plan"));
            list.push(changes("plan", "Send to planner"));
            list.push(stop());
        }
        State::Checking { .. } => {
            list.extend(open_pr());
            list.push(changes("pull request", "Send"));
            list.push(action(Kind::Update, "Update"));
            list.push(stop());
        }
        State::PrOpen => {
            list.extend(open_pr());
            list.push(changes("pull request", "Send"));
            // the main button where only an update will help
            let update = action(Kind::Update, "Update");
            match alert_of(task) {
                Some(Alert::Conflicts { .. } | Alert::Pushed) => list.insert(0, update),
                _ => list.push(update),
            }
        }
        State::Waiting { .. } => list.push(stop()),
        State::Paused { .. } => {
            list.push(action(Kind::Retry, "Resume"));
            list.push(stop());
        }
        State::Stopped { .. } => {
            list.push(action(Kind::Retry, "Retry"));
            list.extend(open_pr());
            list.push(action(Kind::Duplicate, "Duplicate"));
            let mut delete = asking(
                Kind::Delete,
                "Delete",
                "Delete this task? Its work so far is thrown away. A branch or pull request \
                 already pushed stays.",
                "Delete task",
                Input::None,
            );
            if let Some(ask) = &mut delete.ask {
                ask.cancel = "Keep it".into();
            }
            list.push(delete);
        }
        State::Done => list.push(action(Kind::Duplicate, "Duplicate")),
        State::Merged => {
            list.extend(open_pr());
            list.push(action(Kind::Duplicate, "Duplicate"));
        }
        State::NeedsYou { need, .. } => {
            let with_note = |question: &str, confirm: &str| {
                asking(
                    Kind::Retry,
                    "Retry with a note",
                    question,
                    confirm,
                    Input::Optional,
                )
            };
            match need {
                Need::TestsFailing | Need::ReviewOpen | Need::CiFailing => {
                    let confirm = format!("Start {} new rounds", task.max_rounds);
                    list.push(with_note("What should it try differently?", &confirm));
                    list.extend(open_pr());
                    // a base branch that has moved on is a common reason for CI to fail
                    if *need == Need::CiFailing && task.pr.is_some() {
                        list.push(action(Kind::Update, "Update"));
                    }
                }
                Need::Outdated { .. } => {
                    list.push(action(Kind::Update, "Update"));
                    list.extend(open_pr());
                }
                Need::Question { .. } => list.push(asking(
                    Kind::Answer,
                    "Answer",
                    "Your answer",
                    "Send answer",
                    Input::Required,
                )),
                Need::TestDisputed { .. } => list.push(action(Kind::Retry, "Send to tester")),
                Need::ResumeFailed => list.push(action(Kind::Retry, "Resume")),
                Need::SetupFailed { .. } | Need::BaselineFailing { .. } => {
                    list.push(action(Kind::Retry, "Try again"))
                }
                Need::Blocked { .. } => {
                    list.push(action(Kind::HowToFix, "How to fix"));
                    list.push(action(Kind::Retry, "Try again"));
                }
                Need::NoTestsWritten
                | Need::NewTestsPass
                | Need::NewTestsFail
                | Need::StepFailed { .. } => {
                    list.push(with_note("Anything it should know?", "Try again"));
                    list.extend(open_pr());
                }
                Need::ConfirmTests { .. } => {
                    list.push(action(Kind::Approve, "Use this command"));
                    list.push(with_note("What should it do differently?", "Try again"));
                }
                Need::CiFiles { .. } => {
                    let mut allow = asking(
                        Kind::Approve,
                        "Allow the push",
                        "Push these files? They run with the repository's secrets.",
                        "Allow the push",
                        Input::None,
                    );
                    if let Some(ask) = &mut allow.ask {
                        ask.cancel = "Not yet".into();
                    }
                    list.push(allow);
                }
                Need::PrClosed => {
                    list.push(action(Kind::Retry, "Open a new one"));
                    list.extend(open_pr());
                }
                Need::OnlyTests { .. } => {
                    list.push(changes("pull request", "Send"));
                    list.extend(open_pr());
                    list.push(action(Kind::Update, "Update"));
                }
            }
            list.push(stop());
        }
        State::SettingUp
        | State::Preparing
        | State::Planning
        | State::WritingTests
        | State::Implementing { .. }
        | State::Reviewing { .. }
        | State::Finishing { .. }
        | State::Updating => {
            list.push(action(Kind::Pause, "Pause"));
            list.push(stop());
        }
    }
    list
}

/// The stage a task is at, or was at when it stopped going.
fn step_of(state: &State) -> Option<usize> {
    match state {
        State::New | State::Ready | State::Done | State::Merged => None,
        State::SettingUp | State::SetupReady => Some(0),
        State::Preparing | State::Planning | State::PlanReady => Some(1),
        State::WritingTests => Some(2),
        State::Implementing { .. } | State::Updating => Some(3),
        State::Reviewing { .. } => Some(4),
        State::Finishing { .. } | State::Checking { .. } | State::PrOpen => Some(5),
        State::NeedsYou { need, resume } => match need {
            Need::NoTestsWritten
            | Need::NewTestsPass
            | Need::NewTestsFail
            | Need::TestDisputed { .. }
            | Need::ConfirmTests { .. } => Some(2),
            Need::CiFiles { .. } => Some(5),
            _ => step_of(resume),
        },
        State::Waiting { resume, .. } | State::Paused { resume } | State::Stopped { resume } => {
            step_of(resume)
        }
    }
}

fn stage(state: &State) -> Stage {
    let (finished, current) = match state {
        State::Done | State::Merged => (6, None),
        State::Ready => (1, None),
        State::Stopped { .. } => (step_of(state).unwrap_or(0), None),
        _ => {
            let current = step_of(state);
            (current.unwrap_or(0), current)
        }
    };
    Stage { finished, current }
}

fn sentence(store: &Store, task: &Task, history: &[Entry], working: bool) -> Result<String> {
    let rounds = task.max_rounds;
    let text = match &task.state {
        State::New => "Run setup to size it and choose how it's worked on.",
        State::SetupReady => "Check what setup suggests, change what you like, then start.",
        State::Ready => "Starts when you say so.",
        State::PlanReady => "Nothing is written until you approve the plan.",
        State::SettingUp
        | State::Preparing
        | State::Planning
        | State::WritingTests
        | State::Implementing { .. }
        | State::Reviewing { .. }
        | State::Finishing { .. }
        | State::Updating => {
            if working {
                "Working on its own. You don't need to do anything."
            } else {
                "It goes on by itself as soon as a worker is free."
            }
        }
        State::Checking { .. } | State::PrOpen
            if task.pr.as_ref().is_some_and(|pr| pr.auto_merge) =>
        {
            "GitHub merges it once the repository's rules are met."
        }
        State::Checking { .. } if publish::merges_itself(task) => {
            "CI is running. The app merges the pull request when it passes, while it is open."
        }
        State::Checking { .. } => "CI is running on the pull request.",
        State::PrOpen if alert_of(task).is_some() => match alert_of(task) {
            Some(Alert::Conflicts { .. }) => {
                "It can't be merged until the conflict is resolved. Update does that."
            }
            Some(Alert::Pushed) => "Somebody has added commits to its branch on GitHub.",
            Some(Alert::CiFails) => "CI fails on the pull request now.",
            Some(Alert::ChangesRequested) => "A reviewer asked for changes on GitHub.",
            Some(Alert::NewComments) => "Somebody has written on it since you last answered.",
            Some(Alert::Approved) => "A reviewer approved it.",
            None => unreachable!("guarded above"),
        },
        State::PrOpen => {
            if no_ci(history) {
                "The review passed. No CI ran on the pull request."
            } else {
                "CI passed and the review has no open comments."
            }
        }
        State::Done => "The branch is in your repository. Nothing left to do.",
        State::Merged => "Merged. Nothing left to do.",
        State::Waiting { until, .. } => {
            let at = store.clock(*until)?;
            return Ok(format!(
                "Continues by itself when the usage limit resets at {at}."
            ));
        }
        State::Paused { .. } => "Continues when you resume it.",
        State::Stopped { .. } => "Its work so far and its branch are kept.",
        State::NeedsYou { need, .. } => match need {
            Need::TestsFailing => {
                return Ok(format!(
                    "All {rounds} rounds are used. A note from you starts a new set."
                ));
            }
            Need::ReviewOpen => {
                return Ok(format!(
                    "All {rounds} rounds are used and the review still has open comments."
                ));
            }
            Need::CiFailing => "CI still fails on the pull request.",
            Need::Question { .. } => "The agent is waiting for your answer.",
            Need::TestDisputed { .. } => "The implementer thinks a test is wrong.",
            Need::ResumeFailed => "The task didn't continue after the limit reset.",
            Need::Blocked { .. } => "Agents are stopped until this is fixed.",
            Need::SetupFailed { .. } => "The project's setup failed, so no agent has worked on it.",
            Need::BaselineFailing { .. } => {
                "The checks fail before any change, so there is nothing to compare with."
            }
            Need::NoTestsWritten => "The tester finished without a test that can be run.",
            Need::ConfirmTests { .. } => {
                "The tester set up tests. Read the command before it is used."
            }
            Need::NewTestsPass => "The new tests already pass, so they don't prove anything yet.",
            Need::NewTestsFail => "The new tests fail although nothing should change.",
            Need::StepFailed { .. } => "A step didn't finish.",
            Need::CiFiles { .. } => {
                "These files run on GitHub with the repository's secrets once pushed."
            }
            Need::PrClosed => "The pull request was closed without merging.",
            Need::Outdated { .. } => "GitHub and the task's branch have grown apart.",
            Need::OnlyTests { .. } => {
                "The implementer may not change tests, so nothing changed. Ask for the change \
                 again, and say that the tests need to change too."
            }
        },
    };
    Ok(text.into())
}

fn alert_of(task: &Task) -> Option<&Alert> {
    task.pr.as_ref()?.alert.as_ref()
}

fn section(title: &str, lines: Vec<String>) -> Section {
    Section {
        title: title.into(),
        lines,
        code: None,
    }
}

fn output(title: &str, code: &str) -> Section {
    Section {
        title: title.into(),
        lines: Vec::new(),
        code: Some(code.trim_end().into()),
    }
}

fn plan_sections(plan: &Plan) -> Vec<Section> {
    let mut lines = vec![plan.summary.clone()];
    lines.extend(
        plan.steps
            .iter()
            .enumerate()
            .map(|(index, step)| format!("{}. {step}", index + 1)),
    );
    let mut sections = vec![section("Plan", lines)];
    if !plan.questions.is_empty() {
        sections.push(section("Questions for you", plan.questions.clone()));
    }
    if !plan.interfaces.is_empty() {
        sections.push(section("Interfaces", plan.interfaces.clone()));
    }
    if !plan.test_approach.is_empty() {
        sections.push(section("How it's tested", vec![plan.test_approach.clone()]));
    }
    sections
}

/// The rounds so far, or the plan while no round has ended.
fn progress(task: &Task, working: bool) -> Vec<Section> {
    let skip = task.results.len().saturating_sub(RESULTS_SHOWN);
    let mut lines: Vec<String> = task.results.iter().skip(skip).cloned().collect();
    if let State::Implementing { round } = task.state
        && working
    {
        lines.push(format!("Round {round}: in progress"));
    }
    if !lines.is_empty() {
        return vec![section("Latest result", lines)];
    }
    match &task.plan {
        Some(plan) if task.plan_step => plan_sections(plan),
        Some(plan) if !plan.summary.is_empty() => {
            vec![section("Setup notes", vec![plan.summary.clone()])]
        }
        _ => vec![section(
            "Latest result",
            vec!["Nothing to report yet.".into()],
        )],
    }
}

/// Whether the pull request was left to the person without any CI having run for what was
/// pushed last.
fn no_ci(history: &[Entry]) -> bool {
    let waiting = State::Checking { round: 1 }.label(1);
    history
        .iter()
        .rev()
        .take_while(|entry| entry.text != waiting)
        .any(|entry| entry.text == "no CI ran on the pull request")
}

fn pull_request(task: &Task, history: &[Entry]) -> Vec<Section> {
    let Some(pr) = &task.pr else {
        return Vec::new();
    };
    let checks = match task.state {
        State::Checking { .. } => "CI checks: running",
        State::PrOpen if alert_of(task) == Some(&Alert::CiFails) => "CI checks: failing",
        State::PrOpen if no_ci(history) => "CI checks: none ran",
        State::PrOpen => "CI checks: passed",
        State::Merged => "Merged",
        _ => "Not merged",
    };
    let mut lines = vec![format!("#{}", pr.number), checks.into()];
    lines.extend(task.review.iter().map(|review| review.summary.clone()));
    let mut sections = vec![section("Pull request", lines)];
    sections.extend(findings(task));
    sections
}

fn findings(task: &Task) -> Option<Section> {
    let review = task.review.as_ref()?;
    let lines: Vec<String> = review.findings.iter().map(finding).collect();
    (!lines.is_empty()).then(|| section("Review findings", lines))
}

fn finding(finding: &Finding) -> String {
    match finding.file.as_str() {
        "" => finding.description.clone(),
        file => format!("`{file}`: {}", finding.description),
    }
}

/// The CI log as it was handed to the agent, without the words around it.
fn ci_log(feedback: &str) -> &str {
    feedback
        .split_once("<log>\n")
        .and_then(|(_, rest)| rest.rsplit_once("\n</log>"))
        .map_or(feedback, |(log, _)| log)
}

fn sections(
    store: &Store,
    task: &Task,
    project: &Project,
    history: &[Entry],
    working: bool,
) -> Result<Vec<Section>> {
    let feedback = task.feedback.as_deref().unwrap_or_default();
    let said = |title: &str, text: &str| vec![section(title, vec![text.into()])];
    Ok(match &task.state {
        State::New => said(
            "Setup comes first",
            "A short read-only look at the project suggests how to work on this. You confirm \
             it before anything is written.",
        ),
        State::SetupReady => {
            let setup = task.setup.clone().unwrap_or_default();
            let mut lines = vec![setup.reason];
            if !setup.risky_areas.is_empty() {
                lines.push(format!("Risky area: {}", setup.risky_areas.join(", ")));
            }
            lines.retain(|line| !line.is_empty());
            vec![section("Why setup suggests this", lines)]
        }
        State::Ready => {
            let base = if task.finish.opens_pr() {
                format!("GitHub's copy of `{}`", task.pr_base(project))
            } else {
                format!("`{}`", project.base)
            };
            said("When it starts", &format!("It starts from {base}."))
        }
        State::PlanReady => task.plan.as_ref().map(plan_sections).unwrap_or_default(),
        State::Checking { .. } | State::PrOpen | State::Merged if task.pr.is_some() => {
            pull_request(task, history)
        }
        State::Done | State::Merged => {
            let mut branch = section(
                "Branch",
                vec![
                    format!("`{}`", task.branch),
                    format!("In {}", project.repo.display()),
                ],
            );
            branch.code = Some(format!("git diff {}...{}", project.base, task.branch));
            let mut sections = vec![branch];
            sections.extend(findings(task));
            sections
        }
        State::Waiting { until, .. } => {
            let at = store.clock(*until)?;
            let mut sections = said("When it continues", &format!("At {at}, where it left off."));
            sections.extend(progress(task, false));
            sections
        }
        State::NeedsYou { need, .. } => match need {
            Need::TestsFailing => vec![output("Still failing", feedback)],
            Need::CiFailing => vec![output("What CI printed", ci_log(feedback))],
            Need::ReviewOpen => {
                let mut lines: Vec<String> = Vec::new();
                if let Some(review) = &task.review {
                    let unmet = task.done_when.iter().zip(&review.done_when);
                    lines.extend(
                        unmet
                            .filter(|(_, verdict)| !verdict.met)
                            .map(|(item, verdict)| format!("{item}: {}", verdict.evidence)),
                    );
                    let blocking = review.findings.iter().filter(|f| f.blocking);
                    lines.extend(blocking.map(finding));
                }
                vec![section("Still open", lines)]
            }
            Need::TestDisputed { file, reason } => {
                vec![section("Why", vec![format!("`{file}`"), reason.clone()])]
            }
            Need::Question { text } => said("The question", text),
            Need::ConfirmTests { command, setup } => {
                let mut sections = vec![output("Test command", command)];
                if let Some(setup) = setup {
                    sections.push(output("Setup, with network access", setup));
                }
                sections
            }
            Need::SetupFailed { output: text } => vec![output("Setup output", text)],
            Need::BaselineFailing { output: text } => vec![output("Check output", text)],
            Need::Blocked { reason } => vec![section(
                "What's wrong",
                vec![
                    reason.clone(),
                    "`bigpace doctor` checks the sandbox and its sign-in.".into(),
                ],
            )],
            Need::StepFailed { reason } => said("What happened", reason),
            Need::Outdated { why } => said("Why", why),
            Need::OnlyTests { files } => vec![section(
                "Test files it tried to change",
                files.lines().map(Into::into).collect(),
            )],
            Need::CiFiles { files, .. } => {
                let mut changed =
                    section("Files that change", files.lines().map(Into::into).collect());
                changed.code = Some(format!(
                    "cd {}\ngit diff origin/{}...{} -- .github",
                    project.repo.display(),
                    task.pr_base(project),
                    task.branch
                ));
                vec![changed]
            }
            Need::PrClosed => pull_request(task, history),
            Need::NewTestsFail => vec![output("What the tests printed", feedback)],
            Need::NoTestsWritten | Need::NewTestsPass | Need::ResumeFailed => progress(task, false),
        },
        _ => progress(task, working),
    })
}

fn criteria(task: &Task) -> Vec<Criterion> {
    // a review says nothing about work done after it
    let holds = matches!(
        task.state,
        State::Finishing { .. }
            | State::Checking { .. }
            | State::PrOpen
            | State::Done
            | State::Merged
            | State::NeedsYou {
                need: Need::ReviewOpen | Need::CiFailing | Need::CiFiles { .. } | Need::PrClosed,
                ..
            }
    );
    let review = task.review.as_ref().filter(|_| holds);
    task.done_when
        .iter()
        .enumerate()
        .map(|(index, text)| {
            let verdict = review.and_then(|review| review.done_when.get(index));
            Criterion {
                text: text.clone(),
                met: verdict.map(|v| v.met),
                evidence: verdict.map(|v| v.evidence.clone()),
            }
        })
        .collect()
}

fn ago(seconds: u64) -> String {
    let minutes = seconds / 60;
    match minutes {
        0 => "Just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => match minutes % 60 {
            0 => format!("{} h ago", minutes / 60),
            rest => format!("{} h {rest} min ago", minutes / 60),
        },
        1440..2880 => "1 day ago".into(),
        _ => format!("{} days ago", minutes / 1440),
    }
}

fn timeline(history: &[Entry], working: bool, now: u64) -> Vec<Moment> {
    history
        .iter()
        .rev()
        // the header shows usage
        .filter(|entry| !entry.text.starts_with("usage: "))
        .enumerate()
        .map(|(index, entry)| {
            let mut letters = entry.text.chars();
            let text = match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            };
            Moment {
                tone: tone(&entry.text),
                when: match index {
                    0 if working => "Now".into(),
                    _ => ago(now.saturating_sub(entry.unix)),
                },
                text,
            }
        })
        .collect()
}

/// The agent that works in this state.
fn role_of(state: &State) -> Option<&'static str> {
    match state {
        State::SettingUp => Some("setup"),
        State::Planning => Some("planner"),
        State::WritingTests => Some("tester"),
        State::Implementing { .. } => Some("implementer"),
        State::Reviewing { .. } => Some("reviewer"),
        _ => None,
    }
}

/// What the latest run of this role did last, from its log.
fn activity(folder: &Path, role: &str, task: &str) -> Vec<String> {
    let ending = format!("-{role}.jsonl");
    let latest = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|file| file.file_name().to_string_lossy().ends_with(&ending))
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .max();
    let Some((_, path)) = latest else {
        return Vec::new();
    };
    let tail = || -> std::io::Result<Vec<u8>> {
        let mut file = File::open(&path)?;
        let length = file.metadata()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(LOG_TAIL)))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let bytes = tail().unwrap_or_default();
    let mut done = Vec::new();
    // a line cut in half, at either end, doesn't parse and is left out
    for line in String::from_utf8_lossy(&bytes).lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if event["type"] != "assistant" {
            continue;
        }
        let content = event["message"]["content"].as_array();
        done.extend(
            content
                .into_iter()
                .flatten()
                .filter_map(|part| used(part, task)),
        );
    }
    done.split_off(done.len().saturating_sub(ACTIVITY_SHOWN))
}

/// One use of a tool, in a few words.
fn used(part: &Value, task: &str) -> Option<String> {
    if part["type"] != "tool_use" {
        return None;
    }
    let input = &part["input"];
    let text = |name: &str| input[name].as_str();
    // paths inside the task's folder read better without it
    let file = || {
        let path = text("file_path")?;
        let inside = path.split_once(&format!("/{task}/")).map(|(_, rest)| rest);
        Some(inside.unwrap_or(path).to_string())
    };
    let what = match part["name"].as_str()? {
        "Read" => format!("Reading {}", file()?),
        "Edit" | "Write" => format!("Editing {}", file()?),
        "Grep" => format!("Searching for {}", text("pattern")?),
        "Glob" => format!("Looking for {}", text("pattern")?),
        "Bash" => format!("Running {}", text("command")?.lines().next()?),
        _ => return None,
    };
    Some(match what.char_indices().nth(90) {
        Some((end, _)) => format!("{}…", &what[..end]),
        None => what,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Size;
    use crate::worker::now;

    fn task(state: State) -> Task {
        let mut task = Task::new(1, "p".into(), "t".into(), vec!["x".into()], Size::Small);
        task.state = state;
        task
    }

    fn stuck(need: Need, resume: State) -> State {
        State::NeedsYou {
            need,
            resume: Box::new(resume),
        }
    }

    fn offered(state: State) -> Vec<Kind> {
        actions(&task(state)).iter().map(|a| a.kind).collect()
    }

    #[test]
    fn only_the_latest_push_says_whether_ci_ran() {
        let history = |lines: &[&str]| -> Vec<Entry> {
            lines
                .iter()
                .map(|text| Entry {
                    at: String::new(),
                    unix: 0,
                    text: (*text).into(),
                })
                .collect()
        };
        let none = [
            "Waiting for CI",
            "no CI ran on the pull request",
            "PR ready for you",
        ];
        assert!(no_ci(&history(&none)));
        let later = [&none[..], &["Waiting for CI", "PR ready for you"]].concat();
        assert!(!no_ci(&history(&later)));
    }

    #[test]
    fn each_state_offers_what_can_be_done_in_it() {
        use Kind::{
            Approve, ChangeSetup, Duplicate, Edit, Pause, Remove, RequestChanges, Retry, SetUp,
            Start, Stop,
        };

        assert_eq!(offered(State::New), [SetUp, Edit, Remove]);
        assert_eq!(offered(State::SettingUp), [Pause, Stop]);
        assert_eq!(offered(State::SetupReady), [SetUp, Edit, Remove]);
        assert_eq!(offered(State::Ready), [Start, ChangeSetup, Edit, Remove]);
        assert_eq!(offered(State::PlanReady), [Approve, RequestChanges, Stop]);
        assert_eq!(offered(State::Planning), [Pause, Stop]);
        let failing = stuck(Need::TestsFailing, State::Implementing { round: 3 });
        assert_eq!(offered(failing), [Retry, Stop]);
        assert_eq!(offered(State::Done), [Duplicate]);
    }

    #[test]
    fn the_stage_is_the_one_the_task_reached() {
        let at = |finished, current| Stage { finished, current };
        assert_eq!(stage(&State::SetupReady), at(0, Some(0)));
        assert_eq!(stage(&State::Ready), at(1, None));
        assert_eq!(stage(&State::PlanReady), at(1, Some(1)));
        let implementing = State::Implementing { round: 2 };
        assert_eq!(stage(&implementing), at(3, Some(3)));
        let stopped = State::Stopped {
            resume: Box::new(implementing.clone()),
        };
        assert_eq!(stage(&stopped), at(3, None));
        let disputed = Need::TestDisputed {
            file: "a".into(),
            reason: "b".into(),
        };
        assert_eq!(stage(&stuck(disputed, implementing)), at(2, Some(2)));
        assert_eq!(stage(&State::Merged), at(6, None));
    }

    #[test]
    fn the_timeline_tells_kinds_of_events_apart() {
        for (line, expected) in [
            ("Needs you: a step failed", Tone::Needs),
            ("Round 1: tests failed", Tone::Failed),
            ("Round 2: checks passed", Tone::Passed),
            ("Round 2: passed review", Tone::Passed),
            ("Round 1: the review found problems", Tone::Failed),
            ("CI failed on the pull request", Tone::Failed),
            ("implementer started (sonnet)", Tone::Working),
            ("you asked for changes: shorter", Tone::You),
            ("Waiting for the usage limit until 12:00", Tone::Waiting),
            ("undid changes to test files: a.js", Tone::Caution),
            ("Merged", Tone::Passed),
            ("the project now has a test command", Tone::Plain),
        ] {
            assert_eq!(tone(line), expected, "{line}");
        }
    }

    #[test]
    fn the_panel_shows_what_the_agent_is_doing() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        store
            .save_project(&Project {
                repo: folder.path().into(),
                ..Project::example("p")
            })
            .unwrap();
        store
            .add_task(|_| task(State::Implementing { round: 2 }))
            .unwrap();
        store
            .update_task(1, |task| {
                task.results.push("Round 1: tests failed".into());
                Ok(())
            })
            .unwrap();
        store.log(1, "usage: 5-hour 3%, week 1%").unwrap();
        store.log(1, "implementer started (sonnet)").unwrap();
        store.set_worker_seen(now()).unwrap();
        let logs = folder.path().join("logs");
        std::fs::create_dir_all(logs.join("t-1")).unwrap();
        let used = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/home/agent/work/t-1/src/a.js"}}]}}"#;
        std::fs::write(
            logs.join("t-1/002-implementer.jsonl"),
            format!("{used}\n{{\"type\":\"assist"),
        )
        .unwrap();

        let seen = detail(&store, &logs, 1, now()).unwrap();
        assert_eq!(
            seen.sections[0].lines,
            ["Round 1: tests failed", "Round 2: in progress"]
        );
        assert_eq!(seen.sections[1].lines, ["Reading src/a.js"]);
        assert_eq!(seen.timeline.len(), 1, "usage lines are left out");
        assert_eq!(seen.timeline[0].when, "Now");
        assert_eq!(seen.timeline[0].text, "Implementer started (sonnet)");
    }
}
