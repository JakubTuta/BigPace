//! What there is to tell, gathered by code.

use std::collections::HashSet;

use anyhow::Result;

use super::Fact;
use super::Gathered;
use super::Kind;
use super::Outside;
use super::Section;
use crate::github::plain;
use crate::projects::git;
use crate::state::{Need, State};
use crate::store::Store;
use crate::task::{Project, Task};

/// Of one project, the newest ones told of.
const MOST_COMMITS: usize = 100;

/// Where the period of a note starts: it always ends now.
pub(super) fn start(store: &Store, kind: Kind, now: u64) -> Result<u64> {
    let date = match kind {
        // the previous workday, so that Monday's covers Friday and the weekend
        Kind::Daily => {
            let mut back = 1;
            loop {
                let day = store.day(now, back)?;
                if day.weekday <= 5 {
                    break day.date;
                }
                back += 1;
            }
        }
        Kind::Weekly => store.day(now, 7)?.date,
        Kind::Monthly => store.month_before(&store.day(now, 0)?.date)?,
    };
    store.moment(&date, "00:00")
}

pub(super) fn cut(text: &str, at: usize) -> String {
    text.chars().take(at).collect()
}

fn first_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(cut(line, 300))
}

/// What a task is in a note, if it is in one.
fn task_fact(store: &Store, task: &Task, from: u64) -> Result<Option<Fact>> {
    let since = match task.since {
        0 => store.last_event(task.id)?,
        since => since,
    };
    let review = task.review.as_ref().and_then(|r| first_line(&r.summary));
    let (section, status, more) = match &task.state {
        State::Done | State::Merged | State::TakenOver { .. } if since < from => return Ok(None),
        State::Done => (Section::Done, "finished, its branch kept".into(), review),
        State::Merged => (Section::Done, "merged".into(), review),
        State::Stopped { .. } => return Ok(None),
        State::TakenOver { .. } => (Section::Left, "you took it over to finish".into(), None),
        State::New => (Section::Left, "not set up yet".into(), None),
        State::SetupReady => (Section::Left, "setup waits for your approval".into(), None),
        State::Ready => (Section::Left, "ready to start".into(), None),
        State::PlanReady => (
            Section::Left,
            "plan waits for your approval".into(),
            task.plan.as_ref().and_then(|p| first_line(&p.summary)),
        ),
        State::PrOpen => (Section::Left, "pull request ready to merge".into(), review),
        State::Checking { .. } => (
            Section::Left,
            "pull request open, checks running".into(),
            review,
        ),
        State::NeedsYou { need, .. } => {
            let why = match need {
                Need::Question { text } => first_line(text),
                Need::TestDisputed { reason, .. }
                | Need::Blocked { reason }
                | Need::StepFailed { reason } => first_line(reason),
                _ => None,
            };
            (
                Section::Held,
                format!("needs you: {}", need.in_a_line(task.max_rounds)),
                why,
            )
        }
        State::Paused { .. } => (Section::Held, "paused by you".into(), None),
        State::Waiting { .. } => (Section::Held, "waiting for the usage limit".into(), None),
        state => (
            Section::Left,
            state.label(task.max_rounds),
            task.results.last().cloned(),
        ),
    };
    Ok(Some(Fact {
        section,
        project: task.project.clone(),
        named: vec![format!("task {}", task.id)],
        what: task.title.clone(),
        status,
        more,
    }))
}

struct Commit {
    author_at: u64,
    subject: String,
}

/// The person's commits since `from`, newest first, without those on the branches of tasks.
fn commits(project: &Project, from: u64) -> Result<Vec<Commit>> {
    let since = format!("--since=@{from}");
    let author = format!("--author={}", project.author_email);
    let log = git(
        &project.repo,
        &[
            "log",
            "--exclude=agent/t-*",
            "--branches",
            "--exclude=*/agent/t-*",
            "--remotes",
            "--no-merges",
            "--fixed-strings",
            "--regexp-ignore-case",
            &author,
            &since,
            "--pretty=format:%ae%x00%at%x00%s",
        ],
    )?;
    Ok(log
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\0');
            let (email, author_at, subject) = (parts.next()?, parts.next()?, parts.next()?);
            // git only asked whether the address is in there somewhere
            email
                .eq_ignore_ascii_case(&project.author_email)
                .then(|| Commit {
                    author_at: author_at.parse().unwrap_or(0),
                    subject: subject.to_string(),
                })
        })
        // a commit rebased lately was still written when it was written
        .filter(|commit| commit.author_at >= from)
        .collect())
}

pub(super) fn gather(store: &Store, outside: &Outside, from: u64) -> Result<Gathered> {
    let mut gathered = Gathered::default();
    let tasks = store.tasks()?;
    let since = store.utc(from)?;
    for project in store.projects()? {
        let name = &project.name;
        let mut pulls = match &project.github {
            Some(repo) => (outside.pulls)(repo, &since).unwrap_or_else(|_| {
                gathered.missing.push(format!(
                    "pull requests of {name} (GitHub could not be read)"
                ));
                Vec::new()
            }),
            None => Vec::new(),
        };
        let own: Vec<&Task> = tasks.iter().filter(|task| &task.project == name).collect();
        // numbers a commit may carry that are told of elsewhere
        let numbers: HashSet<u64> = pulls
            .iter()
            .map(|pull| pull.number)
            .chain(
                own.iter()
                    .filter_map(|task| task.pr.as_ref().map(|pr| pr.number)),
            )
            .collect();
        for task in &own {
            let mut fact = task_fact(store, task, from)?;
            // a task and its pull request are one piece of work
            if let Some(pr) = &task.pr
                && !matches!(task.state, State::Stopped { .. })
            {
                let pull = pulls
                    .iter()
                    .position(|pull| pull.number == pr.number)
                    .map(|index| pulls.remove(index));
                if let Some(fact) = &mut fact {
                    fact.named.push(format!("PR #{}", pr.number));
                    match pull {
                        Some(pull) if pull.merged => {
                            fact.section = Section::Done;
                            fact.status = "merged".into();
                        }
                        Some(pull) if !pull.held.is_empty() => {
                            fact.section = Section::Held;
                            fact.status = format!("pull request: {}", pull.held.join(", "));
                        }
                        _ => {}
                    }
                }
            }
            gathered.facts.extend(fact);
        }
        for pull in pulls {
            let (section, status) = if pull.merged {
                (Section::Done, "pull request merged".into())
            } else if !pull.held.is_empty() {
                (
                    Section::Held,
                    format!("pull request: {}", pull.held.join(", ")),
                )
            } else if pull.draft {
                (Section::Left, "draft pull request".into())
            } else {
                (Section::Left, "pull request open".into())
            };
            gathered.facts.push(Fact {
                section,
                project: name.clone(),
                named: vec![format!("PR #{}", pull.number)],
                what: pull.title,
                status,
                more: None,
            });
        }
        // what the app committed for a task is told of as the task
        let written: HashSet<String> = own
            .iter()
            .flat_map(|task| {
                let title = plain(&task.title);
                [
                    format!("test: {title}"),
                    format!("{title}: fixes"),
                    format!("{title}: review fixes"),
                    title,
                ]
            })
            .collect();
        let told = |subject: &str| {
            written.contains(subject)
                || numbers
                    .iter()
                    .any(|number| subject.ends_with(&format!("(#{number})")))
        };
        let found = commits(&project, from).unwrap_or_else(|_| {
            gathered.missing.push(format!(
                "commits of {name} (its repository could not be read)"
            ));
            Vec::new()
        });
        let mut found: Vec<Commit> = found
            .into_iter()
            .filter(|commit| !told(&commit.subject))
            .collect();
        if found.len() > MOST_COMMITS {
            found.truncate(MOST_COMMITS);
            gathered.missing.push(format!(
                "older commits of {name} (only the newest {MOST_COMMITS} are told of)"
            ));
        }
        gathered.facts.extend(found.into_iter().map(|commit| Fact {
            section: Section::Done,
            project: name.clone(),
            named: Vec::new(),
            what: commit.subject,
            status: "committed".into(),
            more: None,
        }));
    }
    Ok(gathered)
}
