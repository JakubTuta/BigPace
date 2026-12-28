//! The card at the top of a task's page: what needs saying, and where to read more.

use serde::Serialize;

use super::alert_of;
use crate::marks::{PartId, TabId};
use crate::state::{Need, State};
use crate::tabs;
use crate::task::{Alert, Project, Task};

/// One piece of the card.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Card {
    /// What the agent did last, newest last.
    Agent {
        lines: Vec<String>,
    },
    Text {
        heading: String,
        text: String,
    },
    /// Asked by the agent, with the answer box under it.
    Question {
        text: String,
    },
    Files {
        heading: String,
        files: Vec<String>,
    },
    Command {
        heading: String,
        command: String,
    },
    Links {
        links: Vec<Link>,
    },
}

/// A row that goes to a box in one of the tabs.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    pub title: String,
    pub note: String,
    pub tab: TabId,
    pub part: PartId,
}

fn link(title: impl Into<String>, note: impl Into<String>, tab: TabId, part: PartId) -> Link {
    Link {
        title: title.into(),
        note: note.into(),
        tab,
        part,
    }
}

pub(super) fn text(heading: &str, text: impl Into<String>) -> Card {
    Card::Text {
        heading: heading.into(),
        text: text.into(),
    }
}

pub(super) fn command(heading: &str, command: impl Into<String>) -> Card {
    Card::Command {
        heading: heading.into(),
        command: command.into(),
    }
}

/// How the "Done when" list came out, as a row that goes to it.
fn checked(task: &Task) -> Option<Link> {
    let criteria = tabs::criteria(task);
    let unmet: Vec<_> = criteria.iter().filter(|c| c.met == Some(false)).collect();
    let all = criteria.len();
    let (title, note) = match unmet.first() {
        Some(first) if unmet.len() == 1 => {
            (format!("1 of {all} checks isn't met"), first.text.clone())
        }
        Some(first) => (
            format!("{} of {all} checks aren't met", unmet.len()),
            first.text.clone(),
        ),
        None if criteria.iter().all(|c| c.met == Some(true)) => match all {
            1 => ("The check is met".to_string(), String::new()),
            _ => (format!("All {all} checks are met"), String::new()),
        },
        None => return None,
    };
    let title = title.replace("1 of 1 checks isn't", "The check isn't");
    Some(link(title, note, TabId::Task, PartId::DoneWhen))
}

fn see_pull_request(task: &Task) -> Option<Link> {
    let number = task.pr.as_ref()?.number;
    let note = format!("#{number}");
    Some(link(
        "See the pull request",
        note,
        TabId::PullRequest,
        PartId::PullRequest,
    ))
}

fn new_comments(task: &Task) -> Option<Link> {
    let said = &task.pr.as_ref()?.said;
    if said.fresh == 0 {
        return None;
    }
    let title = format!("Read {}", tabs::count(said.fresh as usize, "new comment"));
    let note = format!("from {}", tabs::names(&said.authors));
    Some(link(title, note, TabId::PullRequest, PartId::Comments))
}

/// The rows of a pull request that waits for the person.
fn pull_request_links(task: &Task) -> Vec<Link> {
    let links = match alert_of(task) {
        None => [see_pull_request(task), checked(task)],
        Some(Alert::ChangesRequested) => {
            let unmet = checked(task).filter(|link| !link.note.is_empty());
            [new_comments(task), unmet]
        }
        Some(Alert::NewComments) => [new_comments(task), None],
        Some(Alert::Approved) => [checked(task), None],
        Some(Alert::CiFails | Alert::Conflicts { .. } | Alert::Pushed) => {
            [see_pull_request(task), None]
        }
    };
    let links: Vec<Link> = links.into_iter().flatten().collect();
    match links.is_empty() {
        true => see_pull_request(task).into_iter().collect(),
        false => links,
    }
}

/// A link to the output of what failed, saying how much of it there is.
fn see_output(title: &str, task: &Task) -> Option<Link> {
    let (_, output) = tabs::output(task)?;
    let note = tabs::count(output.lines().count(), "line");
    Some(link(title, note, TabId::Results, PartId::Results))
}

fn links(links: impl IntoIterator<Item = Link>) -> Vec<Card> {
    let links: Vec<Link> = links.into_iter().collect();
    match links.is_empty() {
        true => Vec::new(),
        false => vec![Card::Links { links }],
    }
}

pub(super) fn card(task: &Task, project: &Project) -> Vec<Card> {
    let diff = |from: &str| format!("git diff {from}...{}", task.branch);
    match &task.state {
        State::PlanReady => {
            let Some(plan) = &task.plan else {
                return Vec::new();
            };
            let mut card = Vec::new();
            if !plan.questions.is_empty() {
                card.push(text("The planner asks", plan.questions.join("\n")));
            }
            let steps = tabs::count(plan.steps.len(), "step");
            card.extend(links([link(
                "Read the plan",
                steps,
                TabId::Plan,
                PartId::Plan,
            )]));
            card
        }
        State::PrOpen => links(pull_request_links(task)),
        State::Done => vec![
            command("Branch", task.branch.clone()),
            command("See the changes", diff(&project.base)),
        ],
        State::TakenOver { .. } => vec![
            command("Go on with it", format!("git switch {}", task.branch)),
            command("See the changes", diff(&project.base)),
        ],
        State::NeedsYou { need, .. } => match need {
            Need::TestsFailing => links(see_output("See what fails", task)),
            Need::CiFailing => links(see_output("See what CI printed", task)),
            Need::SetupFailed { .. } => links(see_output("See the setup output", task)),
            Need::BaselineFailing { .. } => links(see_output("See the check output", task)),
            Need::NewTestsFail => links(see_output("See what the tests printed", task)),
            Need::NewTestsPass => links(see_output("See the new tests", task)),
            Need::ReviewOpen { .. } => {
                let open = format!("{} open", tabs::still_open(task).len());
                links([link(
                    "See what's still open",
                    open,
                    TabId::Results,
                    PartId::Results,
                )])
            }
            Need::PrClosed => links(see_pull_request(task)),
            Need::Question { text } => vec![Card::Question { text: text.clone() }],
            Need::TestDisputed { file, reason } => {
                vec![text("Why", format!("`{file}` {reason}"))]
            }
            Need::ConfirmTests {
                command: test,
                setup,
            } => {
                let mut card = vec![command("Test command", test.clone())];
                if let Some(setup) = setup {
                    card.push(command("Setup, with network access", setup.clone()));
                }
                card
            }
            Need::Blocked { reason } => vec![text("What's wrong", reason.clone())],
            Need::StepFailed { reason } => vec![text("What happened", reason.clone())],
            Need::Outdated { why } => vec![text("Why", why.clone())],
            Need::OnlyTests { files } => vec![Card::Files {
                heading: "Test files it tried to change".into(),
                files: files.lines().map(Into::into).collect(),
            }],
            Need::CiFiles { files, .. } => {
                let into = task.pr_base(project);
                let see = format!(
                    "cd {}\n{} -- .github",
                    project.repo.display(),
                    diff(&format!("origin/{into}"))
                );
                vec![
                    Card::Files {
                        heading: "Files that change".into(),
                        files: files.lines().map(Into::into).collect(),
                    },
                    command("See the difference", see),
                ]
            }
            Need::NoTestsWritten { reason, .. } if !reason.is_empty() => {
                vec![text("What the tester said", reason.clone())]
            }
            Need::NoTestsWritten { .. } | Need::ResumeFailed => Vec::new(),
        },
        _ => Vec::new(),
    }
}
