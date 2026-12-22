//! What the desktop app shows: where each task stands, in the words and groups of the design.
//! The screens only draw it.

use anyhow::Result;
use serde::Serialize;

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
    /// How long it has been like this.
    pub time: String,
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
}

#[derive(Debug, Serialize)]
pub struct Overview {
    /// In the order the list shows them.
    pub tasks: Vec<Row>,
    pub projects: Vec<ProjectCount>,
    pub counts: Counts,
    pub usage: PlanUsage,
}

pub fn overview(store: &Store, now: u64) -> Result<Overview> {
    let working = now.saturating_sub(store.worker_seen()?) < WORKER_SILENT;
    let mut rows = Vec::new();
    for task in store.tasks()? {
        // tasks from before this was recorded go by the last line of their history
        let since = match task.since {
            0 => store.last_event(task.id)?,
            since => since,
        };
        let (group, icon, short) = place(&task, working, store)?;
        if group == Group::Done && now.saturating_sub(since) > DONE_KEPT {
            continue;
        }
        let row = Row {
            id: task.id,
            title: task.title,
            project: task.project,
            group,
            icon,
            short,
            label: task.state.label(task.max_rounds),
            time: match group {
                // a queued task has nothing to time yet
                Group::Queued => String::new(),
                Group::Done => day(now.saturating_sub(since)),
                _ => duration(now.saturating_sub(since)),
            },
        };
        rows.push((row, since));
    }
    // What changed last is what you're looking for. Running and queued tasks keep their places,
    // so that rows don't jump as steps go by.
    rows.sort_by_key(|(row, since)| match row.group {
        Group::Running | Group::Queued => (row.group, row.id),
        _ => (row.group, u64::MAX - since),
    });
    let tasks: Vec<Row> = rows.into_iter().map(|(row, _)| row).collect();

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
        counts: Counts {
            needs: count(Group::Needs),
            running: count(Group::Running),
            waiting: count(Group::Waiting),
        },
        usage: usage(store, now)?,
        tasks,
    })
}

fn place(task: &Task, working: bool, store: &Store) -> Result<(Group, Icon, String)> {
    use Group::{Done, Needs, Queued, Running, Waiting};

    // a step only happens while a worker is there to run it
    if task.state.is_running() && !working {
        return Ok((Queued, Icon::Queued, "Waiting for a worker".into()));
    }
    let running = |text: &str| (Running, Icon::Running, text.to_string());
    Ok(match &task.state {
        State::New => (Queued, Icon::Queued, "Not started".into()),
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

fn usage(store: &Store, now: u64) -> Result<PlanUsage> {
    let Some((usage, at)) = store.last_usage()? else {
        return Ok(PlanUsage::default());
    };
    // a figure from a window that has since reset says nothing about this one
    let current = usage.resets_at > now;
    Ok(PlanUsage {
        five_hour: current.then_some(usage.five_hour),
        resets: match current {
            true => Some(store.clock(usage.resets_at)?),
            false => None,
        },
        weekly: (now.saturating_sub(at) < DONE_KEPT).then_some(usage.seven_day),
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
    fn old_done_tasks_leave_the_list() {
        let (_folder, store) = store();
        add(&store, State::Done);
        assert_eq!(overview(&store, now()).unwrap().tasks.len(), 1);
        let later = now() + DONE_KEPT + 60;
        assert!(overview(&store, later).unwrap().tasks.is_empty());
    }

    #[test]
    fn times_are_said_the_way_the_design_says_them() {
        let said = [30, 8 * 60, 70 * 60, 2 * 3600, 3 * 86400].map(duration);
        assert_eq!(said, ["just now", "8 min", "1 h 10 min", "2 h", "3 days"]);
    }
}
