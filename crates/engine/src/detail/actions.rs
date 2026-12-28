//! The buttons of a task's page: which are offered in each state, and what they ask.

use anyhow::Result;
use serde::Serialize;

use super::alert_of;
use crate::lookover;
use crate::queue;
use crate::state::{Need, State};
use crate::store::Store;
use crate::task::{Alert, Task};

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
    /// Goes on without the tests a tester didn't write.
    SkipTests,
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
    /// Puts the unfinished work on a branch of the person's repository, and ends the task.
    TakeOver,
    /// The app copies the task as one message, taking its unfinished work over first.
    HandOff,
    /// Checks and reviews what the person finished on a task they took over.
    CheckBack,
    /// The app opens a copy of the change in VS Code.
    OpenInEditor,
    /// Gives the agents what the person edited in that copy.
    SendEdits,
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

const PR_CHANGES: &str = "What should change in the pull request?";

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
    // there is something to send only once a copy has been made
    let copied = store
        .folder()
        .is_some_and(|data| lookover::has_copy(data, task.id));
    if let Some(at) = list.iter().position(|a| a.kind == Kind::OpenInEditor)
        && copied
    {
        list.insert(at + 1, action(Kind::SendEdits, "Send my edits"));
    }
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

/// With another word on the button that leaves things as they are.
fn declined(mut action: Action, cancel: &str) -> Action {
    if let Some(ask) = &mut action.ask {
        ask.cancel = cancel.into();
    }
    action
}

fn stop() -> Action {
    let question = "Stop this task? Its work so far and its branch are kept.";
    let stop = asking(Kind::Stop, "Stop", question, "Stop task", Input::None);
    declined(stop, "Keep it")
}

/// For a task that nothing has been written for.
fn remove() -> Action {
    let question = "Remove this task? Nothing has been written for it.";
    let remove = asking(Kind::Remove, "Remove", question, "Remove task", Input::None);
    declined(remove, "Keep it")
}

fn delete() -> Action {
    let question = "Delete this task? Its work so far is thrown away. A branch or pull request \
                    already pushed stays.";
    let delete = asking(Kind::Delete, "Delete", question, "Delete task", Input::None);
    declined(delete, "Keep it")
}

fn open_pr(task: &Task) -> Option<Action> {
    task.pr.as_ref().map(|_| action(Kind::OpenPr, "Open PR"))
}

fn open_in_editor() -> Action {
    action(Kind::OpenInEditor, "Open in VS Code")
}

fn request_changes(question: &str, confirm: &str) -> Action {
    let kind = Kind::RequestChanges;
    asking(kind, "Request changes", question, confirm, Input::Required)
}

fn retry_with_note(question: &str, confirm: &str) -> Action {
    let kind = Kind::Retry;
    asking(
        kind,
        "Retry with a note",
        question,
        confirm,
        Input::Optional,
    )
}

fn take_over(task: &Task) -> Option<Action> {
    task.state.can_be_taken_over().then(|| {
        asking(
            Kind::TakeOver,
            "Take over",
            "Put the work so far on a branch in your repository, for you to finish? The agents \
             won't work on this task again.",
            "Take over",
            Input::None,
        )
    })
}

fn hand_off(task: &Task) -> Action {
    let kind = Kind::HandOff;
    let label = "Copy for Claude Code";
    if !task.state.can_be_taken_over() {
        return action(kind, label);
    }
    // copying ends the agents' work on it, which is asked about
    let question = "The work so far goes on a branch in your repository, and the agents stop \
                    working on this task. Then the message is copied.";
    let hand_off = asking(kind, label, question, "Copy", Input::None);
    declined(hand_off, "Keep it")
}

/// What a person can do with the task as it stands, whatever else there is.
pub(super) fn actions(task: &Task) -> Vec<Action> {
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
            list.push(request_changes(
                "What should change in the plan?",
                "Send to planner",
            ));
            list.push(stop());
        }
        State::Checking { .. } => {
            list.extend(open_pr(task));
            list.push(request_changes(PR_CHANGES, "Send"));
            list.push(action(Kind::Update, "Update"));
            list.push(stop());
        }
        State::PrOpen => {
            list.extend(open_pr(task));
            list.push(open_in_editor());
            list.push(request_changes(PR_CHANGES, "Send"));
            // the main button where only an update will help
            let update = action(Kind::Update, "Update");
            match alert_of(task) {
                Some(Alert::Conflicts { .. } | Alert::Pushed) => list.insert(0, update),
                _ => list.push(update),
            }
        }
        State::Waiting { .. } => {
            list.push(hand_off(task));
            list.extend(take_over(task));
            list.push(stop());
        }
        State::Paused { .. } => {
            list.push(action(Kind::Retry, "Resume"));
            list.push(hand_off(task));
            list.extend(take_over(task));
            list.push(stop());
        }
        State::Stopped { .. } => {
            list.push(action(Kind::Retry, "Retry"));
            list.push(hand_off(task));
            list.extend(take_over(task));
            list.extend(open_pr(task));
            list.push(action(Kind::Duplicate, "Duplicate"));
            list.push(delete());
        }
        State::Done => {
            list.push(open_in_editor());
            let question =
                "What should change in the branch? Agents start from what is committed on it.";
            list.push(request_changes(question, "Send"));
            list.push(action(Kind::Duplicate, "Duplicate"));
        }
        State::Merged => {
            list.extend(open_pr(task));
            list.push(action(Kind::Duplicate, "Duplicate"));
        }
        State::TakenOver { .. } => {
            list.push(action(Kind::CheckBack, "Check and review"));
            list.push(hand_off(task));
            list.extend(open_pr(task));
            list.push(action(Kind::Duplicate, "Duplicate"));
        }
        State::NeedsYou { need, .. } => {
            offer_for_need(&mut list, task, need);
            list.push(hand_off(task));
            list.extend(take_over(task));
            list.push(stop());
        }
        State::SettingUp
        | State::Preparing
        | State::Planning
        | State::WritingTests { .. }
        | State::Implementing { .. }
        | State::Reviewing { .. }
        | State::Finishing { .. }
        | State::Updating
        | State::CheckingBack => {
            list.push(action(Kind::Pause, "Pause"));
            list.push(stop());
        }
    }
    list
}

/// What gets a task that needs you going again.
fn offer_for_need(list: &mut Vec<Action>, task: &Task, need: &Need) {
    match need {
        Need::TestsFailing | Need::ReviewOpen { .. } | Need::CiFailing => {
            let confirm = format!("Start {} new rounds", task.max_rounds);
            list.push(retry_with_note("What should it try differently?", &confirm));
            list.extend(open_pr(task));
            // a base branch that has moved on is a common reason for CI to fail
            if *need == Need::CiFailing && task.pr.is_some() {
                list.push(action(Kind::Update, "Update"));
            }
        }
        Need::Outdated { .. } => {
            list.push(action(Kind::Update, "Update"));
            list.extend(open_pr(task));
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
        Need::NewTestsPass | Need::NewTestsFail | Need::StepFailed { .. } => {
            list.push(retry_with_note("Anything it should know?", "Try again"));
            list.extend(open_pr(task));
        }
        Need::NoTestsWritten { expected, .. } => {
            list.push(retry_with_note("Anything it should know?", "Try again"));
            // the main button where the tester says there is nothing to test
            let skip = action(Kind::SkipTests, "Skip tests");
            match expected {
                true => list.insert(0, skip),
                false => list.push(skip),
            }
            list.extend(open_pr(task));
        }
        Need::ConfirmTests { .. } => {
            list.push(action(Kind::Approve, "Use this command"));
            list.push(retry_with_note(
                "What should it do differently?",
                "Try again",
            ));
        }
        Need::CiFiles { .. } => {
            let question = "Push these files? They run with the repository's secrets.";
            let allow = "Allow the push";
            let push = asking(Kind::Approve, allow, question, allow, Input::None);
            list.push(declined(push, "Not yet"));
        }
        Need::PrClosed => {
            list.push(action(Kind::Retry, "Open a new one"));
            list.extend(open_pr(task));
        }
        Need::OnlyTests { .. } => {
            list.push(request_changes(PR_CHANGES, "Send"));
            list.extend(open_pr(task));
            list.push(action(Kind::Update, "Update"));
        }
    }
}
