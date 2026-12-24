//! What the task page calls new: when each part of a task last changed, and when each of its
//! tabs was last looked at.

use serde::{Deserialize, Serialize};

use crate::state::{Need, State};
use crate::task::{Alert, Task};

/// The tabs of the task page, in the order they are shown: the order a task goes through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabId {
    Task,
    Setup,
    Plan,
    Results,
    PullRequest,
    Timeline,
}

pub const TABS: [TabId; 6] = [
    TabId::Task,
    TabId::Setup,
    TabId::Plan,
    TabId::Results,
    TabId::PullRequest,
    TabId::Timeline,
];

impl TabId {
    pub fn name(self) -> &'static str {
        match self {
            TabId::Setup => "setup",
            TabId::Plan => "plan",
            TabId::Results => "results",
            TabId::PullRequest => "pull_request",
            TabId::Task => "task",
            TabId::Timeline => "timeline",
        }
    }
}

/// The boxes in those tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartId {
    Plan,
    Results,
    PullRequest,
    Comments,
    DoneWhen,
    Description,
    Notes,
    Settings,
    Timeline,
}

impl PartId {
    pub fn name(self) -> &'static str {
        match self {
            PartId::Plan => "plan",
            PartId::Results => "results",
            PartId::PullRequest => "pull_request",
            PartId::Comments => "comments",
            PartId::DoneWhen => "done_when",
            PartId::Description => "description",
            PartId::Notes => "notes",
            PartId::Settings => "settings",
            PartId::Timeline => "timeline",
        }
    }

    /// The tab that says "New" when this part changes. The timeline changes with everything.
    pub fn tells(self) -> Option<TabId> {
        match self {
            PartId::Plan => Some(TabId::Plan),
            PartId::Results => Some(TabId::Results),
            PartId::PullRequest | PartId::Comments => Some(TabId::PullRequest),
            PartId::DoneWhen => Some(TabId::Task),
            PartId::Settings => Some(TabId::Setup),
            PartId::Description | PartId::Notes | PartId::Timeline => None,
        }
    }
}

/// Whether the work was taken over just as a failed review left it, so that what the review
/// has open is still to be done.
pub fn left_by_a_review(task: &Task) -> bool {
    matches!(&task.state, State::TakenOver { at } if matches!(**at, State::Reviewing { .. }))
        && task
            .results
            .last()
            .is_some_and(|line| line.contains("review found"))
}

/// Whether the reviewer's verdicts still speak of the work as it is.
pub fn verdicts_hold(task: &Task) -> bool {
    if let State::TakenOver { at } = &task.state {
        let passed = matches!(
            **at,
            State::Finishing { .. } | State::Checking { .. } | State::PrOpen
        );
        return passed || left_by_a_review(task);
    }
    matches!(
        task.state,
        State::Finishing { .. }
            | State::Checking { .. }
            | State::PrOpen
            | State::Done
            | State::Merged
            | State::NeedsYou {
                need: Need::ReviewOpen { .. }
                    | Need::CiFailing
                    | Need::CiFiles { .. }
                    | Need::PrClosed,
                ..
            }
    )
}

/// Each part that has something in it, with what it holds now in one number. A part is new
/// when its number changes, so what only counts time or follows the agent is left out.
pub fn prints(task: &Task) -> Vec<(PartId, u64)> {
    let mut parts = Vec::new();
    let mut add = |part, held: Vec<String>| {
        if held.iter().any(|text| !text.is_empty()) {
            parts.push((part, print(&held)));
        }
    };

    if let Some(plan) = &task.plan {
        let mut held = vec![plan.summary.clone()];
        if task.plan_step {
            held.extend(plan.steps.clone());
            held.extend(plan.interfaces.clone());
            held.extend(plan.questions.clone());
            held.push(plan.test_approach.clone());
        }
        add(PartId::Plan, held);
    }

    let mut results = task.results.clone();
    if let State::NeedsYou {
        need: Need::SetupFailed { output } | Need::BaselineFailing { output },
        ..
    } = &task.state
    {
        results.push(output.clone());
    }
    add(PartId::Results, results);

    if let Some(pr) = &task.pr {
        let stands = match &task.state {
            State::Checking { .. } => "checking".to_string(),
            State::PrOpen => match &pr.alert {
                Some(Alert::ChangesRequested | Alert::NewComments) | None => "open".to_string(),
                Some(alert) => alert.title(),
            },
            State::Merged => "merged".to_string(),
            State::NeedsYou {
                need: Need::PrClosed,
                ..
            } => "closed".to_string(),
            State::NeedsYou {
                need: Need::Outdated { .. },
                ..
            } => "outdated".to_string(),
            _ => String::new(),
        };
        let mut held = vec![pr.number.to_string(), stands];
        if let Some(review) = &task.review {
            held.push(review.summary.clone());
            for finding in &review.findings {
                held.push(format!("{} {}", finding.file, finding.description));
            }
        }
        add(PartId::PullRequest, held);
        add(PartId::Comments, vec![pr.said.latest.clone()]);
    }

    if let Some(review) = task.review.as_ref().filter(|_| verdicts_hold(task)) {
        let held = review
            .done_when
            .iter()
            .map(|verdict| format!("{} {}", verdict.met, verdict.evidence))
            .collect();
        add(PartId::DoneWhen, held);
    }

    // what setup suggests, and then what was chosen of it
    if !matches!(task.state, State::New | State::SettingUp) {
        let reason = task.setup.as_ref().map(|setup| setup.reason.clone());
        add(
            PartId::Settings,
            vec![
                format!(
                    "{:?} {} {} {} {:?}",
                    task.size, task.plan_step, task.plan_first, task.max_rounds, task.finish
                ),
                reason.unwrap_or_default(),
                task.done_when.join("\n"),
            ],
        );
    }
    parts
}

/// FNV-1a: the same from one build of the app to the next, which the standard hasher doesn't
/// promise.
fn print(held: &[String]) -> u64 {
    let bytes = held.iter().flat_map(|text| text.bytes().chain([0]));
    bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
