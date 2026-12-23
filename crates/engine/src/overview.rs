//! What the desktop app shows: where each task stands, in the words and groups of the design.
//! The screens only draw it.

use std::collections::HashSet;

use anyhow::Result;
use serde::Serialize;

use crate::billing::{self, Billing, Pay};
use crate::queue::{self, Advance};
use crate::state::{Need, State};
use crate::store::Store;
use crate::task::Task;

/// Done tasks stay in the list this long.
const DONE_KEPT: u64 = 7 * 24 * 60 * 60;
/// A worker that hasn't been heard from for this long is gone.
const WORKER_SILENT: u64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Needs,
    /// Added, and waiting for the person to run its setup.
    New,
    Running,
    Waiting,
    Queued,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Icon {
    Needs,
    Running,
    Waiting,
    Paused,
    Queued,
    Done,
    Stopped,
}

#[derive(Debug, Serialize)]
pub struct Row {
    pub id: u64,
    pub title: String,
    pub project: String,
    pub group: Group,
    pub icon: Icon,
    /// The row's second line, before the project.
    pub short: String,
    /// The state in full, for the main panel.
    pub label: String,
    /// The queue it waits in, while it hasn't started.
    pub queue: Option<String>,
    /// How long it has been like this.
    pub time: String,
}

/// Figures older than this are shown with their time.
const OLD: u64 = 10 * 60;

/// A queue with tasks waiting in it.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct QueueRow {
    pub name: String,
    /// When its next task starts, in a few words.
    pub rule: &'static str,
    /// It stands still until a stopped task is taken out of it.
    pub paused: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct ProjectCount {
    pub name: String,
    /// Tasks that aren't done.
    pub open: usize,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub needs: usize,
    pub running: usize,
    pub waiting: usize,
}

/// How much of the plan is used, from the last agent run. Missing means unknown, never zero.
#[derive(Debug, Default, Serialize)]
pub struct PlanUsage {
    pub five_hour: Option<f64>,
    /// When the 5-hour window resets, as hours and minutes.
    pub resets: Option<String>,
    pub weekly: Option<f64>,
    /// When the figures were read, as hours and minutes, if that was a while ago.
    pub as_of: Option<String>,
}

/// API credits, while they are what an agent run would be paid with.
#[derive(Debug, Serialize)]
pub struct Credits {
    /// The person chose them. Otherwise they stand in until the plan's limit resets.
    pub chosen: bool,
    /// When the plan takes over again, as hours and minutes, if they are standing in.
    pub until: Option<String>,
    /// Spent, in dollars, as Claude estimates it.
    pub today: f64,
    pub month: f64,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    /// In the order the list shows them.
    pub tasks: Vec<Row>,
    pub projects: Vec<ProjectCount>,
    pub queues: Vec<QueueRow>,
    pub counts: Counts,
    pub usage: PlanUsage,
    pub credits: Option<Credits>,
    /// Why agents are blocked, while a task is waiting for that to be fixed.
    pub blocked: Option<String>,
    /// When the first task waiting for the usage limit continues, as hours and minutes.
    pub waiting_until: Option<String>,
}

pub fn overview(store: &Store, now: u64) -> Result<Overview> {
    let working = now.saturating_sub(store.worker_seen()?) < WORKER_SILENT;
    let busy = store.busy()?;
    let mut rows = Vec::new();
    let all = store.tasks()?;
    let mut paused = HashSet::new();
    for task in all.clone() {
        // tasks from before this was recorded go by the last line of their history
        let since = match task.since {
            0 => store.last_event(task.id)?,
            since => since,
        };
        let held = queue::held(store, &all, &task)?;
        let (group, icon, mut short) = place(&task, working, &busy, store)?;
        if group == Group::Done && now.saturating_sub(since) > DONE_KEPT {
            continue;
        }
        let mut label = match group {
            // not started on yet, whatever step it is at
            Group::Queued if task.state.is_running() => short.clone(),
            _ => label(&task, store)?,
        };
        // where among its group: what waits for a worker, then queues, then schedules
        let mut order = (0, String::new(), task.id);
        if let Some(held) = held {
            short = held.short;
            label = held.label;
            order = held.order;
            if held.paused {
                paused.extend(task.queue.clone());
            }
        } else if task.state == State::Ready {
            order.0 = 3;
        }
        let row = Row {
            queue: task.queue.filter(|_| task.state == State::Ready),
            id: task.id,
            title: task.title,
            project: task.project,
            group,
            icon,
            short,
            label,
            time: match group {
                // a queued task has nothing to time yet
                Group::New | Group::Queued => String::new(),
                Group::Done => day(now.saturating_sub(since)),
                _ => duration(now.saturating_sub(since)),
            },
        };
        if !matches!(row.group, Group::Running | Group::Queued) {
            order = (0, String::new(), u64::MAX - since);
        }
        rows.push((row, order));
    }
    // What changed last is what you're looking for. Running and queued tasks keep their places,
    // so that rows don't jump as steps go by.
    rows.sort_by(|(a, first), (b, second)| (a.group, first).cmp(&(b.group, second)));
    let tasks: Vec<Row> = rows.into_iter().map(|(row, _)| row).collect();
    let waiting_until = store
        .tasks()?
        .iter()
        .filter_map(|task| match task.state {
            State::Waiting { until, .. } => Some(until),
            _ => None,
        })
        .min()
        .map(|until| store.clock(until))
        .transpose()?;

    let queues = store.queues()?.into_iter().filter_map(|queue| {
        let waits = tasks
            .iter()
            .any(|row| row.queue.as_ref() == Some(&queue.name));
        waits.then(|| QueueRow {
            rule: match queue.advance {
                Advance::AfterMerge => "next after merge",
                Advance::AfterPr => "next after the PR",
            },
            paused: paused.contains(&queue.name),
            name: queue.name,
        })
    });
    let count = |group| tasks.iter().filter(|row| row.group == group).count();
    let projects = store.projects()?.into_iter().map(|project| {
        let open = |row: &&Row| row.project == project.name && row.group != Group::Done;
        ProjectCount {
            open: tasks.iter().filter(open).count(),
            name: project.name,
        }
    });
    Ok(Overview {
        projects: projects.collect(),
        queues: queues.collect(),
        counts: Counts {
            needs: count(Group::Needs),
            running: count(Group::Running),
            waiting: count(Group::Waiting),
        },
        usage: usage(store, now)?,
        credits: credits(store, now)?,
        blocked: all.iter().find_map(|task| match &task.state {
            State::NeedsYou {
                need: Need::Blocked { reason },
                ..
            } => reason.lines().next().map(str::to_string),
            _ => None,
        }),
        waiting_until,
        tasks,
    })
}

/// Whether an agent step or a check of this task is in hand right now.
pub(crate) fn working_on(store: &Store, task: &Task, now: u64) -> Result<bool> {
    let working = now.saturating_sub(store.worker_seen()?) < WORKER_SILENT;
    let busy = store.busy()?;
    Ok(task.state.is_running() && place(task, working, &busy, store)?.0 == Group::Running)
}

/// The state in full, in the design's words.
fn label(task: &Task, store: &Store) -> Result<String> {
    let rounds = task.max_rounds;
    Ok(match &task.state {
        State::Ready => "Ready to start".into(),
        State::PrOpen => "Ready to merge".into(),
        State::Checking { .. } => "PR open: CI running".into(),
        State::Waiting { until, .. } => {
            format!("Waiting for limit reset until {}", store.clock(*until)?)
        }
        State::NeedsYou { need, .. } => match need {
            Need::SetupFailed { .. } => "Project setup failed".into(),
            Need::BaselineFailing { .. } => "Checks fail before any change".into(),
            Need::NoTestsWritten => "The tester wrote no tests".into(),
            Need::ConfirmTests { .. } => "Check the test command".into(),
            Need::NewTestsPass => "New tests pass before any change".into(),
            Need::NewTestsFail => "New tests fail although nothing should change".into(),
            Need::TestDisputed { .. } => "Implementer says a test is wrong".into(),
            Need::TestsFailing => format!("Tests still fail after {rounds} rounds"),
            Need::ReviewOpen => "Review changes open, no rounds left".into(),
            Need::Question { .. } => "Agent has a question".into(),
            Need::ResumeFailed => "Didn't resume after the limit".into(),
            Need::Blocked { .. } => "Blocked".into(),
            Need::StepFailed { .. } => "A step failed".into(),
            Need::CiFailing => "CI still fails".into(),
            Need::CiFiles { .. } => "The change edits CI files".into(),
            Need::PrClosed => "Pull request closed without merging".into(),
            Need::OnlyTests { .. } => "Only tests would have changed".into(),
        },
        state => state.label(rounds),
    })
}

fn place(task: &Task, working: bool, busy: &[u64], store: &Store) -> Result<(Group, Icon, String)> {
    use Group::{Done, Needs, Queued, Running, Waiting};

    // a step only happens while a worker is there to run it
    if task.state.is_running() && !working {
        return Ok((Queued, Icon::Queued, "Waiting for a worker".into()));
    }
    if task.state.is_running() && !busy.is_empty() && !busy.contains(&task.id) {
        return Ok((Queued, Icon::Queued, "Waiting for its turn".into()));
    }
    let running = |text: &str| (Running, Icon::Running, text.to_string());
    Ok(match &task.state {
        State::New => (Group::New, Icon::Queued, "Not set up".into()),
        State::Ready => (Queued, Icon::Queued, "Ready to start".into()),
        State::SettingUp => running("Setting up"),
        State::SetupReady => (Needs, Icon::Needs, "Setup ready".into()),
        State::Preparing => running("Preparing"),
        State::Planning => running("Planning"),
        State::WritingTests => running("Writing tests"),
        State::Implementing { round } => running(&format!("Round {round} of {}", task.max_rounds)),
        State::Reviewing { .. } => running("In review"),
        State::Finishing { .. } => running("Finishing"),
        State::Checking { .. } => running("Waiting for CI"),
        State::PlanReady => (Needs, Icon::Needs, "Plan ready".into()),
        State::PrOpen => (Needs, Icon::Needs, "Ready to merge".into()),
        State::NeedsYou { need, .. } => (Needs, Icon::Needs, short(need).into()),
        State::Waiting { until, .. } => (
            Waiting,
            Icon::Waiting,
            format!("Until {}", store.clock(*until)?),
        ),
        State::Paused { .. } => (Waiting, Icon::Paused, "Paused".into()),
        State::Stopped { .. } => (Done, Icon::Stopped, "Stopped".into()),
        State::Done => (Done, Icon::Done, "Branch kept".into()),
        State::Merged => (Done, Icon::Done, "Merged".into()),
    })
}

fn short(need: &Need) -> &'static str {
    match need {
        Need::SetupFailed { .. } => "Setup failed",
        Need::BaselineFailing { .. } => "Checks already fail",
        Need::NoTestsWritten => "No tests written",
        Need::ConfirmTests { .. } => "Confirm test command",
        Need::NewTestsPass => "New tests already pass",
        Need::NewTestsFail => "New tests fail",
        Need::TestDisputed { .. } => "Test disputed",
        Need::TestsFailing => "Tests still fail",
        Need::ReviewOpen => "Review still open",
        Need::Question { .. } => "Has a question",
        Need::ResumeFailed => "Didn't resume",
        Need::Blocked { .. } => "Blocked",
        Need::StepFailed { .. } => "A step failed",
        Need::CiFailing => "CI still fails",
        Need::CiFiles { .. } => "CI files changed",
        Need::PrClosed => "Pull request closed",
        Need::OnlyTests { .. } => "Only tests to change",
    }
}

fn duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    match minutes {
        0 => "just now".into(),
        1..60 => format!("{minutes} min"),
        60..1440 => match minutes % 60 {
            0 => format!("{} h", minutes / 60),
            rest => format!("{} h {rest} min", minutes / 60),
        },
        1440..2880 => "1 day".into(),
        _ => format!("{} days", minutes / 1440),
    }
}

fn day(seconds: u64) -> String {
    match seconds / 86400 {
        0 => "today".into(),
        1 => "yesterday".into(),
        days => format!("{days} days ago"),
    }
}

fn credits(store: &Store, now: u64) -> Result<Option<Credits>> {
    if billing::pay(store, now)? != Pay::With(Billing::Credits) {
        return Ok(None);
    }
    let chosen = store.settings()?.billing == Billing::Credits;
    let spent = store.spent(now)?;
    Ok(Some(Credits {
        chosen,
        until: match chosen {
            true => None,
            false => Some(store.clock(store.limit_until()?)?),
        },
        today: spent.today,
        month: spent.month,
    }))
}

fn usage(store: &Store, now: u64) -> Result<PlanUsage> {
    let Some((usage, at)) = store.last_usage()? else {
        return Ok(PlanUsage::default());
    };
    // a figure from a window that has since reset says nothing about this one
    let current = usage.resets_at > now;
    // no window was open when it was read, and that was a moment ago
    let idle = usage.resets_at == 0 && now.saturating_sub(at) <= OLD;
    Ok(PlanUsage {
        five_hour: (current || idle).then_some(usage.five_hour),
        resets: match current {
            true => Some(store.clock(usage.resets_at)?),
            false => None,
        },
        weekly: (now.saturating_sub(at) < DONE_KEPT).then_some(usage.seven_day),
        as_of: match now.saturating_sub(at) > OLD {
            true => Some(store.when(at)?),
            false => None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Size;
    use crate::worker::now;

    fn add(store: &Store, state: State) -> u64 {
        store
            .add_task(|id| {
                let mut task = Task::new(id, "p".into(), "t".into(), vec![], Size::Small);
                task.state = state;
                task
            })
            .unwrap()
            .id
    }

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        (folder, store)
    }

    #[test]
    fn tasks_are_grouped_by_what_they_are_waiting_for() {
        let (_folder, store) = store();
        add(&store, State::Planning);
        add(&store, State::PlanReady);
        add(&store, State::Done);
        add(
            &store,
            State::Paused {
                resume: Box::new(State::Planning),
            },
        );
        store.set_worker_seen(now()).unwrap();

        let seen = overview(&store, now()).unwrap();
        let groups: Vec<_> = seen.tasks.iter().map(|row| row.group).collect();
        assert_eq!(
            groups,
            [Group::Needs, Group::Running, Group::Waiting, Group::Done]
        );
        assert_eq!(
            seen.counts,
            Counts {
                needs: 1,
                running: 1,
                waiting: 1
            }
        );
        assert_eq!(seen.tasks[0].time, "just now");
    }

    #[test]
    fn nothing_is_shown_as_running_without_a_worker() {
        let (_folder, store) = store();
        add(&store, State::Planning);
        let row = &overview(&store, now()).unwrap().tasks[0];
        assert_eq!(
            (row.group, row.short.as_str()),
            (Group::Queued, "Waiting for a worker")
        );
    }

    #[test]
    fn a_task_with_no_free_slot_waits_its_turn() {
        let (_folder, store) = store();
        let first = add(&store, State::Planning);
        add(&store, State::Planning);
        store.set_worker_seen(now()).unwrap();
        store.set_busy(&[first]).unwrap();

        let seen = overview(&store, now()).unwrap();
        let shorts: Vec<_> = seen.tasks.iter().map(|row| row.short.as_str()).collect();
        assert_eq!(shorts, ["Planning", "Waiting for its turn"]);
    }

    #[test]
    fn old_done_tasks_leave_the_list() {
        let (_folder, store) = store();
        add(&store, State::Done);
        assert_eq!(overview(&store, now()).unwrap().tasks.len(), 1);
        let later = now() + DONE_KEPT + 60;
        assert!(overview(&store, later).unwrap().tasks.is_empty());
    }

    #[test]
    fn the_newest_reading_of_the_limits_is_shown() {
        use crate::claude::PlanReading;

        let (_folder, store) = store();
        let now = now();
        let read = |five_hour, resets: Option<&str>| PlanReading {
            five_hour,
            seven_day: 0.1,
            five_hour_resets: resets.map(String::from),
        };
        let shown = |at| overview(&store, at).unwrap().usage;
        store
            .save_plan_reading(&read(0.07, Some("2100-01-01T00:00:00+00:00")), now)
            .unwrap();
        assert_eq!(shown(now).five_hour, Some(0.07));
        assert_eq!(shown(now).weekly, Some(0.1));
        // no window open: nothing is used, for as long as that is news
        store.save_plan_reading(&read(0.0, None), now).unwrap();
        assert_eq!(shown(now).five_hour, Some(0.0));
        assert_eq!(shown(now + OLD + 1).five_hour, None);
    }

    #[test]
    fn times_are_said_the_way_the_design_says_them() {
        let said = [30, 8 * 60, 70 * 60, 2 * 3600, 3 * 86400].map(duration);
        assert_eq!(said, ["just now", "8 min", "1 h 10 min", "2 h", "3 days"]);
    }
}
