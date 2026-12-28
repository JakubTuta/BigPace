//! The six tabs of the task page: what the task has to show, sorted by where it is looked for.
//! They stay put whatever state the task is in.

use anyhow::Result;
use serde::Serialize;

use crate::commands;
use crate::detail::{self, Criterion, Fact, Moment};
use crate::marks::{self, PartId, TABS, TabId};
use crate::state::{Need, State};
use crate::store::{Entry, Store};
use crate::task::{Alert, Finding, Plan, Task};

#[derive(Debug, Serialize)]
pub struct Tab {
    pub id: TabId,
    pub title: &'static str,
    /// Something in it has changed since the person last looked.
    pub new: bool,
    pub parts: Vec<Part>,
    /// What to say instead, where there are none.
    pub empty: Option<Empty>,
}

#[derive(Debug, Serialize)]
pub struct Empty {
    pub title: &'static str,
    pub text: &'static str,
}

/// A box in a tab, which opens and closes.
#[derive(Debug, Serialize)]
pub struct Part {
    pub id: PartId,
    pub title: &'static str,
    /// Says the result, so that a closed box is still of use.
    pub summary: String,
    pub time: Option<String>,
    /// When it last changed, so that a screen can tell a change from the one it has shown.
    pub changed: u64,
    pub new: bool,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Block {
    Text {
        text: String,
    },
    /// What setup suggests, for the person to confirm or change. The screens read the choices.
    Setup {
        reason: String,
    },
    Heading {
        text: String,
    },
    /// Numbered.
    Steps {
        steps: Vec<String>,
    },
    Code {
        text: String,
    },
    Rounds {
        rounds: Vec<Round>,
    },
    /// What a command printed, under its length. Read from the end.
    Log {
        caption: String,
        text: String,
    },
    Findings {
        findings: Vec<Note>,
    },
    Criteria {
        criteria: Vec<Criterion>,
    },
    /// What people wrote on the pull request. The screens read it from GitHub.
    Comments,
    /// The task's own text, shown short until asked for.
    Description {
        text: String,
    },
    Notes {
        notes: Vec<String>,
    },
    Facts {
        facts: Vec<Fact>,
    },
    Timeline {
        moments: Vec<Moment>,
    },
}

#[derive(Debug, Serialize)]
pub struct Round {
    pub result: Outcome,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
    Running,
    /// Started, and not being worked on.
    Held,
    Stopped,
}

/// A review finding, with the file it is about where it names one.
#[derive(Debug, Serialize)]
pub struct Note {
    pub file: Option<String>,
    pub text: String,
}

impl From<&Finding> for Note {
    fn from(finding: &Finding) -> Self {
        Self {
            file: (!finding.file.is_empty()).then(|| finding.file.clone()),
            text: finding.description.clone(),
        }
    }
}

/// What the tabs are built from.
pub struct Seen<'a> {
    pub store: &'a Store,
    pub task: &'a Task,
    pub history: &'a [Entry],
    pub working: bool,
    pub now: u64,
}

pub fn tabs(seen: &Seen) -> Result<Vec<Tab>> {
    let mut parts = Vec::new();
    parts.extend(plan(seen.task));
    parts.extend(results(seen.task, seen.working));
    parts.extend(pull_request(seen.task, seen.history));
    parts.extend(comments(seen.task));
    parts.extend(done_when(seen.task));
    parts.extend(description(seen.task));
    parts.extend(notes(seen.task));
    parts.extend(settings(seen.store, seen.task)?);
    parts.extend(timeline(seen.history, seen.working, seen.now));

    for part in &mut parts {
        if let Some(changed) = seen.store.changed_at(seen.task.id, part.id)? {
            part.changed = changed;
            if part.id != PartId::Timeline {
                part.time = Some(detail::ago(seen.now.saturating_sub(changed / 1000)));
            }
        }
    }

    TABS.iter()
        .map(|&id| {
            let seen_at = seen.store.seen_at(seen.task.id, id)?;
            let mut held: Vec<Part> = Vec::new();
            for part in parts.extract_if(.., |part| tab_of(part.id) == id) {
                let new = part.id.tells() == Some(id) && part.changed > seen_at;
                held.push(Part { new, ..part });
            }
            Ok(Tab {
                id,
                title: title(id),
                new: held.iter().any(|part| part.new),
                empty: held.is_empty().then(|| empty(id, seen.task)).flatten(),
                parts: held,
            })
        })
        .collect()
}

fn tab_of(part: PartId) -> TabId {
    match part {
        PartId::Settings => TabId::Setup,
        PartId::Plan => TabId::Plan,
        PartId::Results => TabId::Results,
        PartId::PullRequest | PartId::Comments => TabId::PullRequest,
        PartId::DoneWhen | PartId::Description | PartId::Notes => TabId::Task,
        PartId::Timeline => TabId::Timeline,
    }
}

fn title(tab: TabId) -> &'static str {
    match tab {
        TabId::Setup => "Setup",
        TabId::Plan => "Plan",
        TabId::Results => "Results",
        TabId::PullRequest => "Pull request",
        TabId::Task => "Task",
        TabId::Timeline => "Timeline",
    }
}

fn empty(tab: TabId, task: &Task) -> Option<Empty> {
    let (title, text) = match tab {
        TabId::Setup if task.state == State::New => (
            "No setup yet",
            "Run setup, and what it suggests shows up here.",
        ),
        TabId::Setup => ("No setup yet", "It shows up here once setup is done."),
        TabId::Plan if !task.plan_step => ("This task has no plan", ""),
        TabId::Plan => ("No plan yet", "The plan shows up here once it's written."),
        TabId::Results => (
            "No results yet",
            "Results show up here after the first round.",
        ),
        TabId::PullRequest => ("No pull request yet", "It shows up here once it's opened."),
        TabId::Task | TabId::Timeline => return None,
    };
    Some(Empty { title, text })
}

fn part(id: PartId, title: &'static str, summary: String, blocks: Vec<Block>) -> Part {
    Part {
        id,
        title,
        summary,
        time: None,
        changed: 0,
        new: false,
        blocks,
    }
}

pub fn count(number: usize, one: &str) -> String {
    match number {
        1 => format!("1 {one}"),
        _ => format!("{number} {one}s"),
    }
}

fn plan(task: &Task) -> Option<Part> {
    let plan = task.plan.as_ref()?;
    if !task.plan_step {
        // what setup saw stands where the plan would
        if plan.summary.is_empty() {
            return None;
        }
        let blocks = vec![Block::Text {
            text: plan.summary.clone(),
        }];
        let summary = "From setup".into();
        return Some(part(PartId::Plan, "Setup notes", summary, blocks));
    }
    Some(part(
        PartId::Plan,
        "Plan",
        plan_summary(task, plan),
        plan_blocks(plan),
    ))
}

fn plan_summary(task: &Task, plan: &Plan) -> String {
    let steps = count(plan.steps.len(), "step");
    let approved = task.plan_first && !matches!(task.state, State::PlanReady | State::Planning);
    if approved {
        format!("{steps} · approved by you")
    } else if !plan.questions.is_empty() && task.state == State::PlanReady {
        let questions = count(plan.questions.len(), "question");
        format!("{steps} · {questions} for you")
    } else {
        steps
    }
}

fn plan_blocks(plan: &Plan) -> Vec<Block> {
    let mut blocks = Vec::new();
    if !plan.summary.is_empty() {
        blocks.push(Block::Text {
            text: plan.summary.clone(),
        });
    }
    if !plan.steps.is_empty() {
        blocks.push(Block::Steps {
            steps: plan.steps.clone(),
        });
    }
    if !plan.interfaces.is_empty() {
        blocks.push(Block::Heading {
            text: "Interfaces".into(),
        });
        blocks.push(Block::Code {
            text: plan.interfaces.join("\n"),
        });
    }
    if !plan.test_approach.is_empty() {
        blocks.push(Block::Heading {
            text: "How it's tested".into(),
        });
        blocks.push(Block::Text {
            text: plan.test_approach.clone(),
        });
    }
    blocks
}

/// The round a task is in the middle of, going by the step it is at or stopped at.
fn round_of(state: &State) -> Option<u32> {
    match state {
        State::Implementing { round } => Some(*round),
        State::NeedsYou { resume, .. }
        | State::Waiting { resume, .. }
        | State::Paused { resume }
        | State::Stopped { resume }
        | State::TakenOver { at: resume } => round_of(resume),
        _ => None,
    }
}

/// How each round ended, newest first, with the one in hand on top.
fn rounds(task: &Task, working: bool) -> Vec<Round> {
    let mut rounds: Vec<Round> = task
        .results
        .iter()
        .rev()
        .map(|line| Round {
            result: match line.ends_with("passed") || line.ends_with("passed review") {
                true => Outcome::Passed,
                false => Outcome::Failed,
            },
            text: line.clone(),
        })
        .collect();
    let Some(round) = round_of(&task.state) else {
        return rounds;
    };
    let named = format!("Round {round}: ");
    if task.results.iter().any(|line| line.starts_with(&named)) {
        return rounds;
    }
    let (result, word) = match &task.state {
        State::Implementing { .. } if working => (Outcome::Running, "in progress"),
        State::Stopped { .. } => (Outcome::Stopped, "stopped"),
        State::TakenOver { .. } => (Outcome::Stopped, "taken over"),
        _ => (Outcome::Held, "on hold"),
    };
    let text = format!("{named}{word}");
    rounds.insert(0, Round { result, text });
    rounds
}

/// The CI log as it was handed to the agent, without the words around it.
fn ci_log(feedback: &str) -> &str {
    feedback
        .split_once("<log>\n")
        .and_then(|(_, rest)| rest.rsplit_once("\n</log>"))
        .map_or(feedback, |(log, _)| log)
}

/// The output that says what is wrong now, with the heading it goes under.
pub fn output(task: &Task) -> Option<(&'static str, &str)> {
    let feedback = task.feedback.as_deref().unwrap_or_default();
    let failing = task
        .results
        .last()
        .is_some_and(|line| line.ends_with("failed"));
    let found = match &task.state {
        State::NeedsYou { need, .. } => match need {
            Need::SetupFailed { output } => ("Setup output", output.as_str()),
            Need::BaselineFailing { output } => ("Check output", output.as_str()),
            Need::CiFailing => ("What CI printed", ci_log(feedback)),
            Need::NewTestsPass | Need::NewTestsFail => ("What the tests printed", feedback),
            Need::TestsFailing => ("Still failing", feedback),
            _ if failing => ("Still failing", feedback),
            _ => return None,
        },
        State::Implementing { .. }
        | State::Paused { .. }
        | State::Waiting { .. }
        | State::Stopped { .. }
        | State::TakenOver { .. }
            if failing =>
        {
            ("Still failing", feedback)
        }
        _ => return None,
    };
    let text = found.1.trim_end();
    (!text.is_empty()).then_some((found.0, text))
}

/// What the review and its "Done when" still have against the change.
pub fn still_open(task: &Task) -> Vec<Note> {
    let Some(review) = &task.review else {
        return Vec::new();
    };
    let unmet = task.done_when.iter().zip(&review.done_when);
    let mut open: Vec<Note> = unmet
        .filter(|(_, verdict)| !verdict.met)
        .map(|(item, verdict)| Note {
            file: None,
            text: format!("{item}: {}", verdict.evidence),
        })
        .collect();
    open.extend(
        review
            .findings
            .iter()
            .filter(|f| f.blocking)
            .map(Note::from),
    );
    open
}

fn results(task: &Task, working: bool) -> Option<Part> {
    let rounds = rounds(task, working);
    let output = output(task);
    let needs =
        |wanted: &Need| matches!(&task.state, State::NeedsYou { need, .. } if need == wanted);
    let out_of_rounds = matches!(
        &task.state,
        State::NeedsYou {
            need: Need::ReviewOpen { .. },
            ..
        }
    );
    let open = match out_of_rounds || marks::left_by_a_review(task) {
        true => still_open(task),
        false => Vec::new(),
    };
    if rounds.is_empty() && output.is_none() && open.is_empty() {
        return None;
    }

    let summary = if needs(&Need::TestsFailing) {
        let failed = rounds
            .iter()
            .filter(|r| r.result == Outcome::Failed)
            .count();
        format!("{failed} of {} rounds failed", task.max_rounds)
    } else {
        // the last one that ended: the one in hand has nothing to say yet
        let ended = task.results.last().cloned();
        ended
            .or_else(|| rounds.first().map(|round| round.text.clone()))
            .or_else(|| output.map(|(heading, _)| heading.to_string()))
            .unwrap_or_default()
    };

    let mut blocks = Vec::new();
    if !rounds.is_empty() {
        blocks.push(Block::Rounds { rounds });
    }
    if !open.is_empty() {
        blocks.push(Block::Heading {
            text: "Still open".into(),
        });
        blocks.push(Block::Findings { findings: open });
    }
    if let Some((heading, text)) = output {
        blocks.push(Block::Heading {
            text: heading.into(),
        });
        let what = match heading {
            "Still failing" | "What the tests printed" => "Test output",
            _ => "Output",
        };
        blocks.push(Block::Log {
            caption: format!("{what}, {}", count(text.lines().count(), "line")),
            text: text.into(),
        });
    }
    Some(part(PartId::Results, "Results", summary, blocks))
}

/// Where the pull request stands, in a few words.
fn standing(task: &Task, history: &[Entry]) -> &'static str {
    let alert = task.pr.as_ref().and_then(|pr| pr.alert.as_ref());
    match &task.state {
        State::Checking { .. } => "CI running",
        State::PrOpen if alert == Some(&Alert::CiFails) => "CI failing",
        State::PrOpen if matches!(alert, Some(Alert::Conflicts { .. })) => "conflicts",
        State::PrOpen if detail::no_ci(history) => "no CI ran",
        State::PrOpen => "CI passed",
        State::Merged => "merged",
        State::NeedsYou { need, .. } => match need {
            Need::CiFailing => "CI failing",
            Need::Outdated { .. } => "needs updating",
            Need::PrClosed => "closed",
            _ => "not merged",
        },
        _ => "not merged",
    }
}

fn pull_request(task: &Task, history: &[Entry]) -> Option<Part> {
    let pr = task.pr.as_ref()?;
    let findings: Vec<Note> = task
        .review
        .iter()
        .flat_map(|review| &review.findings)
        .map(Note::from)
        .collect();
    let found = match findings.len() {
        0 => "no open findings".to_string(),
        number => count(number, "finding"),
    };
    let standing = standing(task, history);
    let mut summary = format!("#{} · {standing}", pr.number);
    if !matches!(standing, "needs updating" | "closed" | "merged") {
        summary = format!("{summary} · {found}");
    }
    let mut blocks = Vec::new();
    if let Some(review) = &task.review {
        blocks.push(Block::Text {
            text: review.summary.clone(),
        });
    }
    if !findings.is_empty() {
        blocks.push(Block::Heading {
            text: "Review findings".into(),
        });
        blocks.push(Block::Findings { findings });
    }
    Some(part(PartId::PullRequest, "Pull request", summary, blocks))
}

/// Names in a row: "kim", "kim and sam", "kim, lee and sam".
pub fn names(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn comments(task: &Task) -> Option<Part> {
    if !commands::takes_comments(task) {
        return None;
    }
    let pr = task.pr.as_ref()?;
    let summary = match pr.said.total {
        0 => String::new(),
        total => {
            let from = names(&pr.said.authors);
            format!("{} from {from}", count(total as usize, "comment"))
        }
    };
    let blocks = vec![Block::Comments];
    Some(part(PartId::Comments, "Comments", summary, blocks))
}

fn done_when(task: &Task) -> Option<Part> {
    // while setup waits, the list is in the card, to be changed there
    if task.state == State::SetupReady || task.done_when.is_empty() {
        return None;
    }
    let criteria = criteria(task);
    let met = criteria.iter().filter(|c| c.met == Some(true)).count();
    let summary = match criteria.iter().any(|c| c.met.is_some()) {
        true => format!("{met} of {} met", criteria.len()),
        false => format!("{} to meet", criteria.len()),
    };
    let blocks = vec![Block::Criteria { criteria }];
    Some(part(PartId::DoneWhen, "Done when", summary, blocks))
}

pub fn criteria(task: &Task) -> Vec<Criterion> {
    // a review says nothing about work done after it
    let holds = marks::verdicts_hold(task);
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
                pictures: verdict.map(|v| v.pictures.clone()).unwrap_or_default(),
            }
        })
        .collect()
}

fn description(task: &Task) -> Option<Part> {
    let text = task.description.trim();
    if text.is_empty() {
        return None;
    }
    let summary = task
        .issue
        .map(|number| format!("From issue #{number}"))
        .unwrap_or_default();
    let blocks = vec![Block::Description { text: text.into() }];
    Some(part(PartId::Description, "Description", summary, blocks))
}

fn notes(task: &Task) -> Option<Part> {
    if task.notes.is_empty() {
        return None;
    }
    let summary = count(task.notes.len(), "note");
    let blocks = vec![Block::Notes {
        notes: task.notes.clone(),
    }];
    Some(part(PartId::Notes, "You also said", summary, blocks))
}

fn settings(store: &Store, task: &Task) -> Result<Option<Part>> {
    // before setup there is nothing to speak of
    if matches!(task.state, State::New | State::SettingUp) {
        return Ok(None);
    }
    if task.state == State::SetupReady {
        let reason = task.setup.clone().unwrap_or_default().reason;
        let blocks = vec![Block::Setup { reason }];
        return Ok(Some(part(
            PartId::Settings,
            "Setup suggests",
            String::new(),
            blocks,
        )));
    }
    let project = store.project(&task.project)?;
    let blocks = vec![Block::Facts {
        facts: detail::facts(store, task, &project)?,
    }];
    Ok(Some(part(PartId::Settings, "Setup", String::new(), blocks)))
}

fn timeline(history: &[Entry], working: bool, now: u64) -> Option<Part> {
    let moments = detail::timeline(history, working, now);
    let last = moments.first()?;
    let summary = format!("{} · last: {}", count(moments.len(), "event"), last.text);
    let blocks = vec![Block::Timeline { moments }];
    Some(part(PartId::Timeline, "Timeline", summary, blocks))
}
