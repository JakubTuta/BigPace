//! The buttons of the main panel: checks that the task is still as the person saw it, and then
//! does what the command line would.

use anyhow::{Context, Result, bail, ensure};

use crate::commands;
use crate::detail::{self, Kind};
use crate::github::Forge;
use crate::lookover;
use crate::projects;
use crate::publish;
use crate::sandbox::Sandbox;
use crate::state::{Need, State};
use crate::store::{Request, Store};
use crate::takeover;

/// What a button may need beyond the database.
pub struct Outside<'a> {
    pub forge: &'a dyn Forge,
    pub sandbox: &'a dyn Sandbox,
    /// Whether any process is working on tasks.
    pub worker_running: bool,
}

/// A button, and what was typed and ticked with it.
pub struct Press<'a> {
    pub kind: Kind,
    pub text: &'a str,
    /// "Tests need to change too", with a change that is asked for.
    pub tests: bool,
    /// "Remember this for the project": what was typed is told to its later tasks too.
    pub remember: bool,
    /// The stamp of the state the person was looking at.
    pub seen: &'a str,
}

/// Does what was pressed to task `id` and says what happened.
pub fn perform(store: &Store, outside: &Outside, id: u64, press: &Press) -> Result<String> {
    store.by_you(|| {
        let lesson = asked_to_keep(store, id, press)?;
        let done = carry_out(store, outside, id, press)?;
        let Some((project, said)) = lesson else {
            return Ok(done);
        };
        // what was pressed has been done, whether or not this works
        Ok(match projects::remember(store, &project, &said) {
            Ok(()) => format!("{done} Remembered for {project}."),
            Err(error) => format!("{done} Not remembered: {error:#}."),
        })
    })
}

/// The line to keep for the project, and which one, where the person asked for that.
fn asked_to_keep(store: &Store, id: u64, press: &Press) -> Result<Option<(String, String)>> {
    let takes_one = matches!(
        press.kind,
        Kind::RequestChanges | Kind::Answer | Kind::Retry
    );
    if !press.remember || !takes_one || press.text.trim().is_empty() {
        return Ok(None);
    }
    lesson(store, id, press.text).map(Some)
}

/// What there is to remember of `text`, said about task `id`, and for which project. To be
/// asked before the text is acted on: an answer takes the question off the task.
pub fn lesson(store: &Store, id: u64, text: &str) -> Result<(String, String)> {
    let text = text.trim();
    let task = store.task(id)?;
    // an answer means little without what was asked
    let said = match &task.state {
        State::NeedsYou {
            need: Need::Question { text: question },
            ..
        } => format!("When asked \"{question}\": {text}"),
        _ => text.to_string(),
    };
    Ok((task.project, said))
}

fn carry_out(store: &Store, outside: &Outside, id: u64, press: &Press) -> Result<String> {
    let &Press {
        kind,
        text,
        tests,
        remember: _,
        seen,
    } = press;
    let &Outside {
        forge,
        sandbox,
        worker_running,
    } = outside;
    let task = store.task(id)?;
    ensure!(
        detail::stamp(&task) == seen,
        "The task changed while you were looking at it. Check it and try again."
    );
    ensure!(
        detail::offered(store, &task)?
            .iter()
            .any(|a| a.kind == kind),
        "that can't be done to this task now"
    );
    let text = text.trim();
    let needs_text = matches!(kind, Kind::RequestChanges | Kind::Answer);
    ensure!(!needs_text || !text.is_empty(), "write something first");

    Ok(match kind {
        Kind::SetUp => {
            commands::set_up(store, id)?;
            "Setting up.".into()
        }
        Kind::ChangeSetup => {
            commands::change_setup(store, id)?;
            String::new()
        }
        Kind::Start => {
            commands::start(store, id, None)?;
            "Started.".into()
        }
        Kind::Approve => {
            let task = commands::approve(store, id)?;
            match task.state {
                State::WritingTests { .. } => "Plan approved. Tests are being written.",
                State::Finishing { .. } => "Pushing the change.",
                _ => "Plan approved. The change is being written.",
            }
            .into()
        }
        Kind::RequestChanges => {
            let planning = task.state == State::PlanReady;
            commands::request_changes(store, id, text, tests)?;
            publish::disarm(store, forge, id)?;
            if planning {
                "Sent to the planner.".into()
            } else {
                "Sent. The change is being worked on.".into()
            }
        }
        Kind::Answer => {
            commands::answer(store, id, text)?;
            "Answer sent.".into()
        }
        Kind::Retry => {
            let note = (!text.is_empty()).then(|| text.to_string());
            commands::start(store, id, note)?;
            match &task.state {
                State::Paused { .. }
                | State::NeedsYou {
                    need: Need::ResumeFailed,
                    ..
                } => "Resumed.".into(),
                State::NeedsYou {
                    need: Need::TestsFailing | Need::ReviewOpen { .. } | Need::CiFailing,
                    ..
                } => format!("{} new rounds started.", task.max_rounds),
                _ => "Trying again.".into(),
            }
        }
        Kind::SkipTests => {
            commands::skip_tests(store, id)?;
            "Going on without new tests.".into()
        }
        Kind::Pause => {
            if commands::interrupt(store, id, Request::Pause, worker_running)? {
                "Pausing. The current step is ending.".into()
            } else {
                "Paused.".into()
            }
        }
        Kind::Stop => {
            let waiting = commands::interrupt(store, id, Request::Stop, worker_running)?;
            publish::disarm(store, forge, id)?;
            if waiting {
                "Stopping. The current step is ending.".into()
            } else {
                "Stopped. The work so far is kept.".into()
            }
        }
        Kind::TakeOver => takeover::take_over(store, sandbox, forge, id)?,
        Kind::Update => {
            commands::update(store, id)?;
            publish::disarm(store, forge, id)?;
            "Updating the pull request.".into()
        }
        Kind::Remove => {
            commands::remove(store, id)?;
            "Removed.".into()
        }
        Kind::MoveUp | Kind::MoveDown => {
            commands::move_in_queue(store, id, kind == Kind::MoveUp)?;
            String::new()
        }
        Kind::ContinueQueue => {
            let name = task.queue.as_deref().context("the task isn't in a queue")?;
            commands::continue_queue(store, name)?;
            "The queue goes on.".into()
        }
        Kind::Delete => {
            commands::delete(store, sandbox, id)?;
            "Deleted.".into()
        }
        Kind::CheckBack => {
            commands::check_back(store, id)?;
            "Checking your work.".into()
        }
        Kind::SendEdits => {
            let data = store.folder().context("there is no data folder")?;
            lookover::send(data, store, id, text)?;
            publish::disarm(store, forge, id)?;
            "Sent your edits.".into()
        }
        Kind::OpenPr
        | Kind::Edit
        | Kind::Duplicate
        | Kind::HowToFix
        | Kind::HandOff
        | Kind::OpenInEditor => bail!("that is the app's to do"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::Gh;
    use crate::pipeline::tests::LocalSandbox;
    use crate::task::{Size, Task};

    #[test]
    fn an_action_is_refused_once_the_task_has_moved_on() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        store
            .add_task(|id| Task::new(id, "p".into(), "t".into(), vec![], Size::Small))
            .unwrap();
        // no pull request, so GitHub is never asked
        let sandbox = LocalSandbox::new(folder.path().join("sandbox"));
        let outside = Outside {
            forge: &Gh,
            sandbox: &sandbox,
            worker_running: false,
        };
        let act = |kind, seen: &str| {
            let press = Press {
                kind,
                text: "",
                tests: false,
                remember: false,
                seen,
            };
            perform(&store, &outside, 1, &press)
        };

        let seen = detail::stamp(&store.task(1).unwrap());
        assert!(act(Kind::Approve, &seen).is_err(), "not offered");
        assert_eq!(act(Kind::SetUp, &seen).unwrap(), "Setting up.");
        assert!(act(Kind::SetUp, &seen).is_err(), "seen before it started");
        let seen = detail::stamp(&store.task(1).unwrap());
        assert_eq!(
            act(Kind::Stop, &seen).unwrap(),
            "Stopped. The work so far is kept."
        );
        let seen = detail::stamp(&store.task(1).unwrap());
        assert_eq!(act(Kind::Delete, &seen).unwrap(), "Deleted.");
        assert_eq!(sandbox.removed(), ["t-1"]);
        assert!(store.task(1).is_err());
    }
}
