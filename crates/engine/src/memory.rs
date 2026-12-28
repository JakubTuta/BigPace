//! Notes about a project that the app keeps from one task to the next: what agents would
//! otherwise have to find out, or get wrong, again. An agent rewrites them after each task, and
//! every agent that works on the project is given them. Words that others wrote, in an issue or a
//! comment, are never a source of them, so nobody can plant a rule.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::agent::{AgentRunner, Reach};
use crate::billing::{self, Pay};
use crate::commands::{self, COMMENT};
use crate::errand::{self, Brief, Errand};
use crate::models::Role;
use crate::newtask::{self, NewTask};
use crate::projects;
use crate::prompts;
use crate::rules::{self, Rule, Step, When};
use crate::sandbox::Sandbox;
use crate::state::State;
use crate::store::Store;
use crate::task::{Project, Task};

/// The sandbox folder they are written from: one project at a time.
const FOLDER: &str = "memory";
/// They go into every prompt, and only what matters stays.
pub const LONGEST: usize = 6000;
/// How much of a task's description, and of what the person changed by hand, is read.
const DESCRIPTION: usize = 1500;
const BY_HAND: usize = 8000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    /// Markdown.
    pub text: String,
    /// When they were last written, by an agent or by the person.
    pub updated: u64,
}

/// What there is to write them from.
#[derive(Debug, Clone, PartialEq)]
pub enum Due {
    /// A project that has none yet: they are read off its code.
    Project(String),
    /// A task that has ended.
    Task(u64),
}

#[derive(Deserialize)]
struct Answer {
    memory: String,
    #[serde(default)]
    suggestions: Vec<Offered>,
}

/// A suggestion as the agent words it.
#[derive(Deserialize)]
struct Offered {
    kind: String,
    mistake: String,
    title: String,
    text: String,
}

/// How to stop a mistake that happened again although the notes warned of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A tool can catch it: a task adds the check.
    Check,
    /// None can: a rule the project's agents are always told.
    Rule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    /// 0 until it is saved.
    #[serde(default)]
    pub id: u64,
    pub kind: Kind,
    /// What happened again.
    pub mistake: String,
    /// The task's title, or the rule's name.
    pub title: String,
    /// The task's description, or what the rule says.
    pub text: String,
    /// Added or dismissed. It is kept so that it isn't suggested again.
    #[serde(default)]
    pub answered: bool,
}

/// The most that wait for an answer at once, and the most that are remembered.
const MOST_OPEN: usize = 5;
const MOST_KEPT: usize = 30;
const LONGEST_MISTAKE: usize = 300;
/// What a rule's name may have.
const LONGEST_TITLE: usize = 60;
const LONGEST_SUGGESTED: usize = 2000;

/// Whether a task is over, as far as there is something to learn from it.
fn ended(state: &State) -> bool {
    matches!(state, State::Done | State::Merged | State::TakenOver { .. })
}

/// What is to be written next, if anything. Nothing while the usage limit is waited out.
pub fn due(store: &Store, now: u64) -> Result<Option<Due>> {
    let task = store
        .tasks()?
        .into_iter()
        .find(|task| !task.remembered && ended(&task.state));
    let due = match task {
        Some(task) => Some(Due::Task(task.id)),
        None => {
            let mut new = None;
            for project in store.projects()? {
                if store.memory(&project.name)?.is_none() {
                    new = Some(Due::Project(project.name));
                    break;
                }
            }
            new
        }
    };
    if due.is_some() && matches!(billing::pay(store, now)?, Pay::Wait(_)) {
        return Ok(None);
    }
    Ok(due)
}

/// Has an agent write a project's notes anew. It is tried once: a run that fails is made up for
/// by the next task's.
pub fn write(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    due: &Due,
    logs: &Path,
    now: u64,
) -> Result<()> {
    let (name, happened) = match due {
        Due::Project(name) => (name.clone(), None),
        Due::Task(id) => {
            let task = store.task(*id)?;
            let happened = happened(&task);
            // taken before the run: what happens to the task meanwhile is for the next one
            store.update_task(*id, |task| {
                task.remembered = true;
                task.lessons.clear();
                task.by_hand.clear();
                Ok(())
            })?;
            match happened {
                Some(happened) => (task.project, Some(happened)),
                None => return Ok(()),
            }
        }
    };
    // a project that was removed has nothing to keep them for
    let Ok(project) = store.project(&name) else {
        return Ok(());
    };
    let kept = store.memory(&name)?;
    let before = kept.clone().unwrap_or_default();
    if kept.is_none() {
        store.save_memory(&name, &before)?;
    }
    let start = format!("refs/heads/{}", project.base);
    let errand = Errand {
        role: Role::Memory,
        folder: FOLDER,
        repo: &project.repo,
        start: &start,
        log: logs.join(FOLDER).join(format!("{now}.jsonl")),
        reach: Reach::of(store, &project, Role::Memory)?,
        own: rules::told(store, &project, rules::Step::of(Role::Memory))?,
        // it is given them to change, not to go by
        memory: None,
        choice: None,
        schema: None,
    };
    let suggested = store.suggestions(&name)?;
    let done: errand::Done<Answer> =
        errand::run(store, sandbox, agent, now, errand, &mut |folder| {
            let commit = folder
                .head()
                .with_context(|| format!("could not read {}", project.base))?;
            Ok(Brief {
                prompt: prompts::memory(&before.text, happened.as_deref(), &suggested),
                trusted: commit,
            })
        })?;
    // what the person saved while it ran stays
    if store.memory(&name)?.unwrap_or_default() == before {
        let text = shortened(&done.answer.memory);
        store.save_memory(&name, &Memory { text, updated: now })?;
    }
    // a mistake can only have happened again after a task, where notes had warned of it
    if happened.is_some() && !before.text.is_empty() {
        suggest(store, &name, done.answer.suggestions)?;
    }
    Ok(())
}

/// Keeps what the agent suggests for the person to answer.
fn suggest(store: &Store, project: &str, offered: Vec<Offered>) -> Result<()> {
    let kept = store.suggestions(project)?;
    let open = kept.iter().filter(|one| !one.answered).count();
    for offered in offered.into_iter().take(1) {
        let kind = match offered.kind.as_str() {
            "check" => Kind::Check,
            "rule" => Kind::Rule,
            _ => continue,
        };
        let one_line = |text: &str, most| {
            let words: Vec<&str> = text.split_whitespace().collect();
            first(&words.join(" "), most).to_string()
        };
        let mut suggestion = Suggestion {
            id: 0,
            kind,
            mistake: one_line(&offered.mistake, LONGEST_MISTAKE),
            title: one_line(&offered.title, LONGEST_TITLE),
            text: first(offered.text.trim(), LONGEST_SUGGESTED).into(),
            answered: false,
        };
        let known = kept
            .iter()
            .any(|one| one.title.eq_ignore_ascii_case(&suggestion.title));
        let unsaid = [&suggestion.mistake, &suggestion.title, &suggestion.text]
            .iter()
            .any(|said| said.is_empty());
        if unsaid || known || open >= MOST_OPEN {
            continue;
        }
        store.save_suggestion(project, &mut suggestion)?;
    }
    // the oldest answered ones make room
    let kept = store.suggestions(project)?;
    let over = kept.len().saturating_sub(MOST_KEPT);
    for one in kept.iter().filter(|one| one.answered).take(over) {
        store.delete_suggestion(one.id)?;
    }
    Ok(())
}

/// The suggestions that wait for the person.
pub fn suggestions(store: &Store, project: &str) -> Result<Vec<Suggestion>> {
    let mut all = store.suggestions(project)?;
    all.retain(|one| !one.answered);
    Ok(all)
}

fn open_one(store: &Store, project: &str, id: u64) -> Result<Suggestion> {
    suggestions(store, project)?
        .into_iter()
        .find(|one| one.id == id)
        .context("that suggestion was answered already")
}

pub fn dismiss(store: &Store, project: &str, id: u64) -> Result<()> {
    let mut suggestion = open_one(store, project, id)?;
    suggestion.answered = true;
    store.save_suggestion(project, &mut suggestion)
}

/// Does what was suggested: saves the rule, or adds the task that makes the check. Returns what
/// to tell the person.
pub fn accept(store: &Store, project: &str, id: u64) -> Result<String> {
    let mut suggestion = open_one(store, project, id)?;
    let said = match suggestion.kind {
        Kind::Rule => {
            let rule = Rule {
                name: suggestion.title.clone(),
                description: suggestion.mistake.clone(),
                text: suggestion.text.clone(),
                on: true,
                when: When::Always,
                steps: vec![
                    Step::Planning,
                    Step::Writing,
                    Step::Review,
                    Step::ClaudeCode,
                ],
                projects: vec![project.into()],
                ..Rule::default()
            };
            rules::save(store, rule)?;
            "Added to Rules and skills".to_string()
        }
        Kind::Check => {
            let new = NewTask {
                project: project.into(),
                title: suggestion.title.clone(),
                description: suggestion.text.clone(),
                done_when: vec![
                    format!("A check fails on this mistake: {}", suggestion.mistake),
                    "Its message says what to do instead".into(),
                    "The project's code passes it".into(),
                ],
                issue: None,
                note: String::new(),
                copy_of: None,
                from_branch: None,
                finish: None,
            };
            let task = newtask::create(store, new)?;
            // answered as soon as the task is there, so that Add can't make a second one
            suggestion.answered = true;
            store.save_suggestion(project, &mut suggestion)?;
            // as with a task a chat proposes: it is set up for the person to check
            if task.state == State::New {
                commands::set_up(store, task.id)?;
            }
            format!("Added the task \"{}\"", task.title)
        }
    };
    suggestion.answered = true;
    store.save_suggestion(project, &mut suggestion)?;
    Ok(said)
}

/// The person's own change to them.
pub fn change(store: &Store, project: &str, text: &str, now: u64) -> Result<()> {
    store.project(project)?;
    let text = text.trim().to_string();
    anyhow::ensure!(
        text.chars().count() <= LONGEST,
        "the notes are at most {LONGEST} characters"
    );
    store.save_memory(project, &Memory { text, updated: now })
}

/// At most as long as they may be, cut at the end of a line.
fn shortened(text: &str) -> String {
    let text = text.trim();
    let Some((end, _)) = text.char_indices().nth(LONGEST) else {
        return text.into();
    };
    let kept = &text[..end];
    kept.rsplit_once('\n')
        .map_or(kept, |(lines, _)| lines)
        .into()
}

fn first(text: &str, most: usize) -> &str {
    match text.char_indices().nth(most) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

/// What a task has to teach, or nothing. Of a task from somebody else's issue only the person's
/// own words and commits are read: the rest grew out of the issue.
fn happened(task: &Task) -> Option<String> {
    let mine = !task.others_issue();
    let said: Vec<&String> = task
        .notes
        .iter()
        .filter(|note| !note.starts_with(COMMENT))
        .collect();
    if !mine && said.is_empty() && task.by_hand.is_empty() {
        return None;
    }
    let ending = match task.state {
        State::Merged => "its pull request was merged",
        State::TakenOver { .. } => "the person took it over to finish by hand",
        _ => "its branch was kept",
    };
    let mut text = format!("A task has ended: {ending}.\n");
    if mine {
        let description = first(&task.description, DESCRIPTION);
        text.push_str(&format!("\nThe task: {}\n{description}\n", task.title));
        let notes = task.plan.as_ref().map_or("", |plan| plan.notes.trim());
        if !notes.is_empty() {
            text.push_str(&format!("\nWhat its planner read in the code:\n{notes}\n"));
        }
        for (heading, lines) in [
            ("How its rounds ended", &task.results),
            ("What went wrong on the way", &task.lessons),
        ] {
            if !lines.is_empty() {
                text.push_str(&format!("\n{heading}:\n"));
                for line in lines {
                    text.push_str(&format!("- {line}\n"));
                }
            }
        }
    }
    if !said.is_empty() {
        text.push_str("\nWhat the person told the agents:\n");
        for note in said {
            text.push_str(&format!("- {note}\n"));
        }
    }
    if !task.by_hand.is_empty() {
        text.push_str(&format!(
            "\nWhat the person then changed by hand, which says what the agents got wrong:\n{}\n",
            task.by_hand
        ));
    }
    Some(text)
}

/// The commits the person made on a task's branch between two points of it, with what they
/// changed. Empty where there are none, or they can't be read.
pub(crate) fn by_hand(project: &Project, from: &str, to: &str) -> String {
    let author = format!("--author=<{}>", project.author_email);
    let range = format!("{from}..{to}");
    let log = projects::git(
        &project.repo,
        &[
            "log",
            "--no-merges",
            "--no-ext-diff",
            "--no-textconv",
            "--fixed-strings",
            &author,
            "--format=commit: %s%n%b",
            "--patch",
            &range,
            "--",
        ],
    );
    first(log.unwrap_or_default().trim(), BY_HAND).into()
}
