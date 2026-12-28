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

/// What a person can do with the task as it stands, whatever else there is.
pub(super) fn actions(task: &Task) -> Vec<Action> {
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
    let take_over = || {
        task.state.can_be_taken_over().then(|| {
            asking(
                Kind::TakeOver,
                "Take over",
                "Put the work so far on a branch in your repository, for you to finish? The \
                 agents won't work on this task again.",
                "Take over",
                Input::None,
            )
        })
    };
    let hand_off = || {
        let mut hand_off = action(Kind::HandOff, "Copy for Claude Code");
        // copying ends the agents' work on it, which is asked about
        if task.state.can_be_taken_over() {
            hand_off.ask = Some(Ask {
                question: "The work so far goes on a branch in your repository, and the agents \
                           stop working on this task. Then the message is copied."
                    .into(),
                confirm: "Copy".into(),
                cancel: "Keep it".into(),
                input: Input::None,
            });
        }
        hand_off
    };
    let open_in_editor = || action(Kind::OpenInEditor, "Open in VS Code");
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
            list.push(open_in_editor());
            list.push(changes("pull request", "Send"));
            // the main button where only an update will help
            let update = action(Kind::Update, "Update");
            match alert_of(task) {
                Some(Alert::Conflicts { .. } | Alert::Pushed) => list.insert(0, update),
                _ => list.push(update),
            }
        }
        State::Waiting { .. } => {
            list.push(hand_off());
            list.extend(take_over());
            list.push(stop());
        }
        State::Paused { .. } => {
            list.push(action(Kind::Retry, "Resume"));
            list.push(hand_off());
            list.extend(take_over());
            list.push(stop());
        }
        State::Stopped { .. } => {
            list.push(action(Kind::Retry, "Retry"));
            list.push(hand_off());
            list.extend(take_over());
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
        State::Done => {
            list.push(open_in_editor());
            list.push(asking(
                Kind::RequestChanges,
                "Request changes",
                "What should change in the branch? Agents start from what is committed on it.",
                "Send",
                Input::Required,
            ));
            list.push(action(Kind::Duplicate, "Duplicate"));
        }
        State::Merged => {
            list.extend(open_pr());
            list.push(action(Kind::Duplicate, "Duplicate"));
        }
        State::TakenOver { .. } => {
            list.push(action(Kind::CheckBack, "Check and review"));
            list.push(hand_off());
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
                Need::TestsFailing | Need::ReviewOpen { .. } | Need::CiFailing => {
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
                Need::NewTestsPass | Need::NewTestsFail | Need::StepFailed { .. } => {
                    list.push(with_note("Anything it should know?", "Try again"));
                    list.extend(open_pr());
                }
                Need::NoTestsWritten { expected, .. } => {
                    list.push(with_note("Anything it should know?", "Try again"));
                    // the main button where the tester says there is nothing to test
                    let skip = action(Kind::SkipTests, "Skip tests");
                    match expected {
                        true => list.insert(0, skip),
                        false => list.push(skip),
                    }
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
            list.push(hand_off());
            list.extend(take_over());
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
