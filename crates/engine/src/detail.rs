//! What the main panel says about one task: what its state means, what can be done, and what has
//! happened. Like the list, the screens only draw it.

mod actions;
mod card;
mod timeline;

use std::path::Path;

use anyhow::Result;
use serde::Serialize;

use crate::commands;
use crate::marks::TabId;
use crate::newtask;
use crate::overview;
use crate::pipeline::effective;
use crate::publish;
use crate::queue;
use crate::state::{Need, State};
use crate::store::{Entry, Store};
use crate::tabs::{self, Tab};
use crate::task::{Alert, Project, Task};

pub use self::actions::Action;
pub use self::actions::Ask;
pub use self::actions::Input;
pub use self::actions::Kind;
pub use self::actions::offered;
pub use self::card::Card;
pub use self::card::Link;
use self::card::card;
pub use self::timeline::Moment;
pub use self::timeline::Tone;
pub(crate) use self::timeline::ago;
use self::timeline::role_of;
pub(crate) use self::timeline::timeline;
use self::timeline::working_lines;

#[derive(Debug, Serialize)]
pub struct Detail {
    /// Setup has a suggestion for the person to confirm: the card shows it.
    pub confirm_setup: bool,
    /// Which state of the task this shows. An action is refused if the task has moved on.
    pub seen: String,
    /// The state in full, where the page says more than the list does.
    pub label: Option<String>,
    /// How long it has been in this state.
    pub since: String,
    /// Empty where it would only repeat the label.
    pub sentence: String,
    /// Risky areas and other things to look at before going on.
    pub cautions: Vec<String>,
    /// What the card shows for this state, between the sentence and the buttons.
    pub card: Vec<Card>,
    /// The main one first.
    pub actions: Vec<Action>,
    pub stage: Stage,
    /// Always all five, in the same order.
    pub tabs: Vec<Tab>,
    /// The tab to open the task on.
    pub opens_on: TabId,
    /// The GitHub issue the task came from.
    pub issue: Option<u64>,
    /// Comments on its pull request can be sent to the agents.
    pub comments: bool,
    /// A change asked of its pull request can say that the tests have to change too.
    pub asks_tests: bool,
}

/// Of Setup, Plan, Tests, Implement, Review and Merge: how many are behind, and which is in
/// hand.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Stage {
    pub finished: usize,
    pub current: Option<usize>,
}

#[derive(Debug, Serialize)]
pub struct Criterion {
    pub text: String,
    /// The reviewer's verdict, once there is one that still holds.
    pub met: Option<bool>,
    pub evidence: Option<String>,
    /// The reviewer's pictures of it, by name.
    pub pictures: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Fact {
    pub name: &'static str,
    pub value: String,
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
    let project = effective(&store.project(&task.project)?, &task);
    let history = store.history(id)?;

    let mut cautions = Vec::new();
    let risky = task.risky_areas();
    if !risky.is_empty() {
        cautions.push(format!("Risky area: {}", risky.join(", ")));
    }
    cautions.extend(task.warnings.iter().map(|w| format!("Check this: {w}")));
    let followed = task.state.is_watched()
        || matches!(
            task.state,
            State::NeedsYou { .. } | State::Stopped { .. } | State::TakenOver { .. }
        );
    if let Some(problem) = task.pr.as_ref().and_then(|pr| pr.problem.as_ref())
        && followed
    {
        cautions.push(format!("Couldn't look at the pull request: {problem}"));
    }

    let mut card = card(&task, &project);
    if working && let Some(role) = role_of(&task.state) {
        let lines = working_lines(&logs.join(task.key()), role, &task.key());
        if !lines.is_empty() {
            card.insert(0, Card::Agent { lines });
        }
    }

    let held = queue::held(store, &store.tasks()?, &task)?;
    let sentence = match &held {
        Some(held) => held.sentence.clone(),
        None => sentence(store, &task, &history, working)?,
    };
    let tabs = tabs::tabs(&tabs::Seen {
        store,
        task: &task,
        history: &history,
        working,
        now,
    })?;

    Ok(Detail {
        confirm_setup: task.state == State::SetupReady,
        seen: stamp(&task),
        label: held.and_then(|held| held.titled),
        since: ago(now.saturating_sub(task.since)),
        sentence,
        cautions,
        card,
        actions: offered(store, &task)?,
        stage: stage(&task.state),
        tabs,
        opens_on: opens_on(&task.state),
        issue: task.issue,
        comments: commands::takes_comments(&task),
        asks_tests: (task.pr.is_some() || task.state == State::Done)
            && project.tester_writes(task.size),
    })
}

/// The tab with the most to say about the state.
fn opens_on(state: &State) -> TabId {
    match state {
        State::SettingUp | State::SetupReady | State::Ready => TabId::Setup,
        State::New | State::Preparing | State::Planning => TabId::Task,
        State::PlanReady | State::WritingTests { .. } => TabId::Plan,
        State::Updating | State::Checking { .. } | State::PrOpen | State::Merged => {
            TabId::PullRequest
        }
        State::NeedsYou { need, .. } => match need {
            Need::Question { .. } => TabId::Task,
            Need::ConfirmTests { .. } => TabId::Plan,
            Need::Outdated { .. } | Need::PrClosed => TabId::PullRequest,
            _ => TabId::Results,
        },
        _ => TabId::Results,
    }
}

pub(crate) fn facts(store: &Store, task: &Task, project: &Project) -> Result<Vec<Fact>> {
    let fact = |name, value: String| Fact { name, value };
    let finish = newtask::choices(project)
        .into_iter()
        .find(|choice| choice.value == task.finish)
        .map(|choice| choice.label);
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
    if let Some(branch) = &task.from_branch
        && *branch != project.base
    {
        list.push(fact("Starts from", branch.clone()));
    }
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

/// The stage a task is at, or was at when it stopped going.
fn step_of(state: &State) -> Option<usize> {
    match state {
        State::New | State::Ready | State::Done | State::Merged => None,
        State::SettingUp | State::SetupReady => Some(0),
        State::Preparing | State::Planning | State::PlanReady => Some(1),
        State::WritingTests { .. } => Some(2),
        State::Implementing { .. } | State::Updating | State::CheckingBack => Some(3),
        State::Reviewing { .. } => Some(4),
        State::Finishing { .. } | State::Checking { .. } | State::PrOpen => Some(5),
        State::NeedsYou { need, resume } => match need {
            Need::NoTestsWritten { .. }
            | Need::NewTestsPass
            | Need::NewTestsFail
            | Need::ConfirmTests { .. } => Some(2),
            // about the pull request, whatever the agents would do next
            Need::CiFiles { .. } | Need::CiFailing | Need::PrClosed | Need::Outdated { .. } => {
                Some(5)
            }
            _ => step_of(resume),
        },
        State::Waiting { resume, .. }
        | State::Paused { resume }
        | State::Stopped { resume }
        | State::TakenOver { at: resume } => step_of(resume),
    }
}

fn stage(state: &State) -> Stage {
    let (finished, current) = match state {
        State::Done | State::Merged => (6, None),
        State::Ready => (1, None),
        State::Stopped { .. } | State::TakenOver { .. } => (step_of(state).unwrap_or(0), None),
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
        | State::WritingTests { .. }
        | State::Implementing { .. }
        | State::Reviewing { .. }
        | State::Finishing { .. }
        | State::Updating
        | State::CheckingBack => {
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
        State::Checking { .. } => "CI is running on the pull request. You merge it when it passes.",
        State::PrOpen if alert_of(task).is_some() => match alert_of(task) {
            Some(Alert::Conflicts { .. }) => {
                "It can't be merged until the conflict is resolved. Update does that."
            }
            Some(Alert::Pushed) => "Somebody has added commits to its branch on GitHub.",
            Some(Alert::CiFails) => "CI fails on the pull request.",
            Some(Alert::ChangesRequested) => "A reviewer asked for changes on GitHub.",
            Some(Alert::NewComments) => "Somebody commented on the pull request.",
            Some(Alert::Approved) => "The pull request is approved on GitHub.",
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
        State::Waiting { until, resume } => {
            let at = store.clock(*until)?;
            let label = resume.label(rounds);
            let mut back = label.chars();
            let back = back.next().map_or_else(String::new, |first| {
                first.to_lowercase().chain(back).collect()
            });
            return Ok(format!(
                "Continues by itself when the usage limit resets at {at}. It goes back to {back}."
            ));
        }
        State::Paused { .. } => "Continues when you resume it.",
        State::Stopped { .. } => "Its work so far and its branch are kept.",
        State::TakenOver { .. } => {
            "The work so far is on a branch in your repository, yours to finish."
        }
        State::NeedsYou { need, .. } => match need {
            Need::TestsFailing => {
                return Ok(format!(
                    "All {rounds} rounds are used. A note from you starts a new set."
                ));
            }
            Need::ReviewOpen { .. } => {
                return Ok(format!(
                    "All {rounds} rounds are used and the review still has open comments."
                ));
            }
            Need::CiFailing => "CI still fails on the pull request.",
            // the question itself, and the label, say all there is
            Need::Question { .. } | Need::NewTestsFail => "",
            Need::TestDisputed { .. } => "The implementer thinks a test is wrong.",
            Need::ResumeFailed => "The task didn't continue after the limit reset.",
            Need::Blocked { .. } => "Agents are stopped until this is fixed.",
            Need::SetupFailed { .. } => "The project's setup failed, so no agent has worked on it.",
            Need::BaselineFailing { .. } => {
                "The checks fail before any change, so there is nothing to compare with."
            }
            Need::NoTestsWritten { expected: true, .. } => {
                "The tester says this change needs no new test."
            }
            Need::NoTestsWritten { .. } => "The tester finished without a test that can be run.",
            Need::ConfirmTests { .. } => {
                "The tester set up tests. Read the command before it is used."
            }
            Need::NewTestsPass => "The new tests already pass, so they don't prove anything yet.",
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

/// Whether the pull request was left to the person without any CI having run for what was
/// pushed last.
pub(crate) fn no_ci(history: &[Entry]) -> bool {
    let waiting = State::Checking { round: 1 }.label(1);
    history
        .iter()
        .rev()
        .take_while(|entry| entry.text != waiting)
        .any(|entry| entry.text == "no CI ran on the pull request")
}

#[cfg(test)]
mod tests {
    use super::actions::actions;
    use super::timeline::tone;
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
            Approve, ChangeSetup, CheckBack, Duplicate, Edit, HandOff, OpenInEditor, Pause, Remove,
            RequestChanges, Retry, SetUp, Start, Stop, TakeOver,
        };

        assert_eq!(offered(State::New), [SetUp, Edit, Remove]);
        assert_eq!(offered(State::SettingUp), [Pause, Stop]);
        assert_eq!(offered(State::SetupReady), [SetUp, Edit, Remove]);
        assert_eq!(offered(State::Ready), [Start, ChangeSetup, Edit, Remove]);
        assert_eq!(offered(State::PlanReady), [Approve, RequestChanges, Stop]);
        assert_eq!(offered(State::Planning), [Pause, Stop]);
        let failing = stuck(Need::TestsFailing, State::Implementing { round: 3 });
        assert_eq!(offered(failing.clone()), [Retry, HandOff, TakeOver, Stop]);
        assert_eq!(
            offered(State::Done),
            [OpenInEditor, RequestChanges, Duplicate]
        );
        let taken = State::TakenOver {
            at: Box::new(State::Implementing { round: 3 }),
        };
        assert_eq!(offered(taken), [CheckBack, HandOff, Duplicate]);
        // nothing has been written while the plan is being made
        let asked = Need::Question { text: "?".into() };
        let planning = stuck(asked, State::Planning);
        assert!(!offered(planning).contains(&TakeOver));
    }

    #[test]
    fn skipping_tests_stands_out_only_where_the_tester_sees_nothing_to_test() {
        let none = |expected| {
            let need = Need::NoTestsWritten {
                reason: "why".into(),
                expected,
            };
            offered(stuck(need, State::WritingTests { round: 1 }))
        };
        use Kind::{HandOff, Retry, SkipTests, Stop, TakeOver};
        assert_eq!(none(true), [SkipTests, Retry, HandOff, TakeOver, Stop]);
        assert_eq!(none(false), [Retry, SkipTests, HandOff, TakeOver, Stop]);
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
        assert_eq!(stage(&stuck(disputed, implementing)), at(3, Some(3)));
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
            seen.card,
            [Card::Agent {
                lines: vec!["Reading src/a.js".into()]
            }]
        );
        assert_eq!(seen.opens_on, TabId::Results);
        let results = &part_in(&seen, TabId::Results);
        assert_eq!(results.summary, "Round 1: tests failed");
        let crate::tabs::Block::Rounds { rounds } = &results.blocks[0] else {
            panic!("the rounds come first");
        };
        let texts: Vec<&str> = rounds.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["Round 2: in progress", "Round 1: tests failed"]);
        let timeline = part_in(&seen, TabId::Timeline).blocks.first();
        let Some(crate::tabs::Block::Timeline { moments }) = timeline else {
            panic!("the last tab holds the timeline");
        };
        assert_eq!(moments.len(), 1, "usage lines are left out");
        assert_eq!(moments[0].when, "Now");
        assert_eq!(moments[0].text, "Implementer started (sonnet)");
    }

    /// The first box of a tab.
    fn part_in(seen: &Detail, tab: TabId) -> &crate::tabs::Part {
        let found = seen.tabs.iter().find(|held| held.id == tab);
        &found.expect("every tab is there").parts[0]
    }

    /// The tabs that say they hold something new.
    fn new_tabs(store: &Store, logs: &Path) -> Vec<TabId> {
        let seen = detail(store, logs, 1, now()).unwrap();
        let new = seen.tabs.iter().filter(|tab| tab.new);
        new.map(|tab| tab.id).collect()
    }

    #[test]
    fn what_arrives_is_new_until_you_look_and_your_own_doing_never_is() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        store
            .save_project(&Project {
                repo: folder.path().into(),
                ..Project::example("p")
            })
            .unwrap();
        store
            .add_task(|_| task(State::Implementing { round: 1 }))
            .unwrap();
        let logs = folder.path();
        assert_eq!(new_tabs(&store, logs), []);

        // the clock has to move for a change to be later than a look
        let later = || std::thread::sleep(std::time::Duration::from_millis(5));
        later();
        store
            .update_task(1, |task| {
                task.results.push("Round 1: tests failed".into());
                Ok(())
            })
            .unwrap();
        assert_eq!(new_tabs(&store, logs), [TabId::Results]);
        assert!(part_in(&detail(&store, logs, 1, now()).unwrap(), TabId::Results).new);

        later();
        store.see(1, TabId::Results).unwrap();
        assert_eq!(new_tabs(&store, logs), []);

        // the same again is not a change, and nor is a line in the timeline
        later();
        store.update_task(1, |_| Ok(())).unwrap();
        store.log(1, "implementer started (sonnet)").unwrap();
        assert_eq!(new_tabs(&store, logs), []);

        later();
        store
            .by_you(|| {
                store.update_task(1, |task| {
                    task.results.push("Round 2: tests passed".into());
                    Ok(())
                })
            })
            .unwrap();
        assert_eq!(new_tabs(&store, logs), []);
    }

    #[test]
    fn what_setup_suggests_has_its_own_tab_and_is_new_when_it_arrives() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        store
            .save_project(&Project {
                repo: folder.path().into(),
                ..Project::example("p")
            })
            .unwrap();
        store.add_task(|_| task(State::SettingUp)).unwrap();
        let logs = folder.path();
        let seen = detail(&store, logs, 1, now()).unwrap();
        assert_eq!(seen.opens_on, TabId::Setup);
        let setup = seen.tabs.iter().find(|tab| tab.id == TabId::Setup);
        assert!(setup.is_some_and(|tab| tab.parts.is_empty()));

        std::thread::sleep(std::time::Duration::from_millis(5));
        store
            .update_task(1, |task| {
                task.state = State::SetupReady;
                Ok(())
            })
            .unwrap();
        assert_eq!(new_tabs(&store, logs), [TabId::Setup]);
        let seen = detail(&store, logs, 1, now()).unwrap();
        let blocks = &part_in(&seen, TabId::Setup).blocks;
        assert!(matches!(blocks[..], [crate::tabs::Block::Setup { .. }]));
        assert!(seen.card.is_empty(), "the card only holds the buttons");
    }

    #[test]
    fn a_tab_added_later_shows_nothing_old_as_new() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("test.db");
        let store = Store::open(&path).unwrap();
        store
            .save_project(&Project {
                repo: folder.path().into(),
                ..Project::example("p")
            })
            .unwrap();
        store.add_task(|_| task(State::SettingUp)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        store
            .update_task(1, |task| {
                task.state = State::Merged;
                Ok(())
            })
            .unwrap();
        drop(store);
        let db = rusqlite::Connection::open(&path).unwrap();
        // as an earlier build left it: no look at the tab, and the settings made of less
        db.execute_batch(
            "DELETE FROM seen WHERE tab = 'setup';
             UPDATE marks SET print = 0 WHERE part = 'settings';",
        )
        .unwrap();
        drop(db);

        let store = Store::open(&path).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        store.update_task(1, |_| Ok(())).unwrap();
        assert_eq!(new_tabs(&store, folder.path()), []);
    }

    #[test]
    fn tasks_from_before_the_marks_count_as_looked_at() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("test.db");
        let store = Store::open(&path).unwrap();
        store
            .save_project(&Project {
                repo: folder.path().into(),
                ..Project::example("p")
            })
            .unwrap();
        store
            .add_task(|_| {
                let mut task = task(State::Merged);
                task.results.push("Round 1: tests passed".into());
                task
            })
            .unwrap();
        drop(store);
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("DROP TABLE marks; DROP TABLE seen;")
            .unwrap();
        drop(db);

        let store = Store::open(&path).unwrap();
        assert_eq!(new_tabs(&store, folder.path()), []);
    }
}
