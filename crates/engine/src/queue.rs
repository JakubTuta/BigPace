//! Queues and scheduled starts: which held task may start, and what the others wait for. A held
//! task stays `Ready`; only the worker releases it.

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::state::State;
use crate::store::Store;
use crate::task::Task;

/// A queue's name is a label in a list, not a sentence.
pub const LONGEST_NAME: usize = 40;

/// When the task after one in a queue may start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Advance {
    /// Once the one before is merged, or its branch is kept.
    #[default]
    AfterMerge,
    /// Once the one before has a pull request.
    AfterPr,
}

/// Tasks in one queue are worked on one at a time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queue {
    pub name: String,
    pub advance: Advance,
}

/// Whether the person has ended the agents' work on a task before it was finished.
pub fn given_up(state: &State) -> bool {
    matches!(state, State::Stopped { .. } | State::TakenOver { .. })
}

/// Whether a started member still holds its queue back.
fn holds(task: &Task, advance: Advance, pause_on_stop: bool) -> bool {
    match task.state {
        // not started, or not yet let into the queue
        State::New | State::SettingUp | State::SetupReady | State::Ready => false,
        State::Done | State::Merged => false,
        State::Stopped { .. } | State::TakenOver { .. } => pause_on_stop,
        _ => !(advance == Advance::AfterPr && task.pr.is_some()),
    }
}

/// The members that haven't started, the next one first.
pub fn waiting<'a>(tasks: &'a [Task], queue: &str) -> Vec<&'a Task> {
    let mut list: Vec<&Task> = tasks
        .iter()
        .filter(|task| task.state == State::Ready && task.queue.as_deref() == Some(queue))
        .collect();
    list.sort_by_key(|task| (task.place, task.id));
    list
}

/// The started member that keeps the next one from starting. A stopped or taken over one comes
/// first: it is what the person has to act on.
pub fn blocker<'a>(tasks: &'a [Task], queue: &Queue, pause_on_stop: bool) -> Option<&'a Task> {
    let next = waiting(tasks, &queue.name)
        .first()
        .map(|task| (task.place, task.id));
    let members = tasks.iter().filter(|task| {
        // one made to go first, whose setup isn't confirmed yet, is still first
        let ahead = matches!(
            task.state,
            State::New | State::SettingUp | State::SetupReady
        ) && next.is_some_and(|next| (task.place, task.id) < next);
        task.queue.as_deref() == Some(queue.name.as_str())
            && (ahead || holds(task, queue.advance, pause_on_stop))
    });
    members.min_by_key(|task| (!given_up(&task.state), task.place))
}

/// Starts that can happen now: each due schedule, and the next task of each free queue.
pub fn due(store: &Store, now: u64) -> Result<Vec<u64>> {
    let tasks = store.tasks()?;
    let pause_on_stop = store.settings()?.pause_queue;
    let mut due: Vec<u64> = tasks
        .iter()
        .filter(|task| task.state == State::Ready && task.queue.is_none())
        .filter(|task| task.start_at.is_some_and(|at| at <= now))
        .map(|task| task.id)
        .collect();
    for queue in store.queues()? {
        if blocker(&tasks, &queue, pause_on_stop).is_none()
            && let Some(next) = waiting(&tasks, &queue.name).first()
        {
            due.push(next.id);
        }
    }
    Ok(due)
}

/// How a held task is shown.
#[derive(Debug)]
pub struct Held {
    /// The row's second line.
    pub short: String,
    /// The state in full.
    pub label: String,
    /// What has to happen before it starts.
    pub sentence: String,
    /// Such as `Queued, 2nd in “ui”`, for the task's own page.
    pub titled: Option<String>,
    /// Where it sorts among the held tasks.
    pub order: (u8, String, u64),
    /// Its queue stands still until a stopped task is taken out of it.
    pub paused: bool,
}

fn ordinal(number: usize) -> String {
    let ending = match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{number}{ending}")
}

/// What `task` is waiting for, or none if it isn't held.
pub fn held(store: &Store, tasks: &[Task], task: &Task) -> Result<Option<Held>> {
    if task.state != State::Ready {
        return Ok(None);
    }
    let Some(name) = &task.queue else {
        let Some(at) = task.start_at else {
            return Ok(None);
        };
        let when = store.when(at)?;
        let (short, label, sentence) = if task.after_reset {
            (
                format!("After the reset, {when}"),
                format!("Starts after reset at {when}"),
                format!("Starts by itself after the limit resets at {when}."),
            )
        } else {
            (
                format!("At {when}"),
                format!("Starts at {when}"),
                format!("Starts by itself at {when}."),
            )
        };
        return Ok(Some(Held {
            short,
            label,
            sentence,
            titled: None,
            order: (2, String::new(), at),
            paused: false,
        }));
    };

    let queue = store.queue(name)?.unwrap_or(Queue {
        name: name.clone(),
        advance: Advance::default(),
    });
    let line = waiting(tasks, name);
    let index = line
        .iter()
        .position(|other| other.id == task.id)
        .unwrap_or(0);
    let blocker = blocker(tasks, &queue, store.settings()?.pause_queue);
    let place = usize::from(blocker.is_some()) + index + 1;
    let before = match index {
        0 => blocker,
        _ => Some(line[index - 1]),
    };
    let paused = blocker.is_some_and(|b| given_up(&b.state));

    let (short, label, sentence) = match (blocker, before) {
        (Some(stopped), _) if paused => (
            "Queue paused".into(),
            format!("Queue “{name}” is paused"),
            match stopped.state {
                State::TakenOver { .. } => format!(
                    "You took “{}” over. Continue the queue when the next one may start.",
                    stopped.title
                ),
                _ => format!(
                    "“{}” was stopped. Retry it, or continue the queue without it.",
                    stopped.title
                ),
            },
        ),
        (_, Some(before)) => {
            let sentence = match (queue.advance, &before.state) {
                (Advance::AfterMerge, State::PrOpen) => {
                    format!("Waiting for you to merge “{}”.", before.title)
                }
                (Advance::AfterMerge, _) if before.finish.opens_pr() => {
                    format!("Starts when “{}” is merged.", before.title)
                }
                (Advance::AfterMerge, _) => format!("Starts when “{}” is done.", before.title),
                (Advance::AfterPr, _) => {
                    format!("Starts when “{}” has a pull request.", before.title)
                }
            };
            (
                format!("After “{}”", before.title),
                format!("Queued after “{}”", before.title),
                sentence,
            )
        }
        _ => (
            "Next in the queue".into(),
            "Queued".into(),
            "Starts as soon as a worker picks it up.".into(),
        ),
    };
    Ok(Some(Held {
        short,
        label,
        sentence,
        titled: (!paused).then(|| format!("Queued, {} in “{name}”", ordinal(place))),
        order: (1, name.clone(), place as u64),
        paused,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;
    use crate::task::{Finish, PullRequest, Size};
    use crate::worker::now;

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        (folder, store)
    }

    fn add(store: &Store, title: &str, queue: Option<&str>) -> u64 {
        store
            .add_task(|id| {
                let mut task = Task::new(id, "p".into(), title.into(), vec![], Size::Small);
                task.queue = queue.map(Into::into);
                task.place = id;
                task.finish = Finish::PullRequest;
                task.state = State::Ready;
                task
            })
            .unwrap()
            .id
    }

    fn set(store: &Store, id: u64, change: impl FnOnce(&mut Task)) {
        store
            .update_task(id, |task| {
                change(task);
                Ok(())
            })
            .unwrap();
    }

    fn queue(store: &Store, advance: Advance) {
        store
            .save_queue(&Queue {
                name: "ui".into(),
                advance,
            })
            .unwrap();
    }

    fn started(store: &Store, id: u64) -> bool {
        store.task(id).unwrap().state != State::Ready
    }

    fn pr() -> PullRequest {
        PullRequest {
            number: 1,
            url: "https://github.com/me/p/pull/1".into(),
            head: String::new(),
            pushed_at: 0,
            auto_merge: false,
            reviewed: String::new(),
            said: Default::default(),
            failed_head: None,
            problem: None,
            alert: None,
            answered_at: 0,
        }
    }

    #[test]
    fn a_queue_works_on_one_task_at_a_time() {
        let (_folder, store) = store();
        queue(&store, Advance::AfterMerge);
        let first = add(&store, "first", Some("ui"));
        let second = add(&store, "second", Some("ui"));
        commands::release(&store, now()).unwrap();
        assert!(started(&store, first) && !started(&store, second));

        // an open pull request isn't merged yet
        set(&store, first, |task| {
            task.pr = Some(pr());
            task.state = State::PrOpen;
        });
        commands::release(&store, now()).unwrap();
        assert!(!started(&store, second));
        let tasks = store.tasks().unwrap();
        let shown = held(&store, &tasks, &tasks[1]).unwrap().unwrap();
        assert_eq!(shown.sentence, "Waiting for you to merge “first”.");
        assert_eq!(shown.titled.as_deref(), Some("Queued, 2nd in “ui”"));

        set(&store, first, |task| task.state = State::Merged);
        commands::release(&store, now()).unwrap();
        assert!(started(&store, second));
    }

    #[test]
    fn a_queue_of_unrelated_tasks_moves_on_at_the_pull_request() {
        let (_folder, store) = store();
        queue(&store, Advance::AfterPr);
        let first = add(&store, "first", Some("ui"));
        let second = add(&store, "second", Some("ui"));
        commands::release(&store, now()).unwrap();
        set(&store, first, |task| {
            task.pr = Some(pr());
            task.state = State::Checking { round: 1 };
        });
        commands::release(&store, now()).unwrap();
        assert!(started(&store, second));
    }

    #[test]
    fn a_stopped_task_pauses_its_queue_until_it_is_taken_out() {
        let (_folder, store) = store();
        queue(&store, Advance::AfterMerge);
        let first = add(&store, "first", Some("ui"));
        let second = add(&store, "second", Some("ui"));
        set(&store, first, |task| {
            task.state = State::Stopped {
                resume: Box::new(State::Planning),
            };
        });
        commands::release(&store, now()).unwrap();
        assert!(!started(&store, second));
        let tasks = store.tasks().unwrap();
        assert!(held(&store, &tasks, &tasks[1]).unwrap().unwrap().paused);

        commands::continue_queue(&store, "ui").unwrap();
        commands::release(&store, now()).unwrap();
        assert!(started(&store, second));
        assert_eq!(store.task(first).unwrap().queue, None);
    }

    #[test]
    fn the_person_orders_a_queue_and_may_start_one_out_of_turn() {
        let (_folder, store) = store();
        queue(&store, Advance::AfterMerge);
        let ids: Vec<u64> = ["a", "b", "c"]
            .map(|title| add(&store, title, Some("ui")))
            .to_vec();
        let order = || {
            let tasks = store.tasks().unwrap();
            waiting(&tasks, "ui")
                .iter()
                .map(|task| task.title.clone())
                .collect::<String>()
        };
        commands::move_in_queue(&store, ids[2], true).unwrap();
        assert_eq!(order(), "acb");
        commands::reorder(&store, "ui", &[ids[1], ids[2], ids[0]]).unwrap();
        assert_eq!(order(), "bca");
        assert!(commands::move_in_queue(&store, ids[1], true).is_err());

        commands::start(&store, ids[0], None).unwrap();
        assert_eq!(order(), "bc");
        // it left the queue, so it doesn't hold the others back
        assert_eq!(store.task(ids[0]).unwrap().queue, None);
    }

    #[test]
    fn a_scheduled_task_starts_when_its_time_has_come() {
        let (_folder, store) = store();
        let id = add(&store, "later", None);
        set(&store, id, |task| task.start_at = Some(1000));
        commands::release(&store, 999).unwrap();
        assert!(!started(&store, id));
        commands::release(&store, 1000).unwrap();
        assert!(started(&store, id));
    }

    #[test]
    fn places_are_said_in_words() {
        let said = [1, 2, 3, 4, 11, 22].map(ordinal);
        assert_eq!(said, ["1st", "2nd", "3rd", "4th", "11th", "22nd"]);
    }
}
