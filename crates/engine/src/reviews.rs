//! Reviews you owe teammates. An agent reads a pull request and drafts a review for you to read.
//! None of the pull request's code is run, and nothing is posted to GitHub.

use std::path::Path;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::agent::{AgentRunner, Reach};
use crate::diff;
use crate::errand::{self, Brief, Errand};
use crate::github::{Forge, Requested, quiet};
use crate::inbox;
use crate::models::Role;
use crate::prompts;
use crate::rules;
use crate::sandbox::Sandbox;
use crate::store::Store;

/// The sandbox folder a pull request is read in: one at a time.
const FOLDER: &str = "review";

pub struct Outside<'a> {
    pub sandbox: &'a dyn Sandbox,
    pub agent: &'a dyn AgentRunner,
    pub forge: &'a dyn Forge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    /// Worth holding the pull request back for.
    pub blocking: bool,
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub line: Option<u64>,
    pub description: String,
}

#[derive(Deserialize)]
struct Answer {
    summary: String,
    findings: Vec<Finding>,
    questions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Draft {
    pub project: String,
    pub number: u64,
    pub title: String,
    pub author: String,
    pub url: String,
    /// The commit it was read at.
    pub head: String,
    pub at: u64,
    pub summary: String,
    pub findings: Vec<Finding>,
    pub questions: Vec<String>,
    /// The diff was too long to be given whole.
    pub cut: bool,
}

impl Draft {
    /// To paste into GitHub: nothing in it can notify anyone or close an issue.
    pub fn text(&self) -> String {
        let mut text = self.summary.clone();
        for (heading, blocking) in [("Should change", true), ("Worth a look", false)] {
            let found: Vec<&Finding> = self
                .findings
                .iter()
                .filter(|finding| finding.blocking == blocking)
                .collect();
            if found.is_empty() {
                continue;
            }
            text.push_str(&format!("\n\n## {heading}\n"));
            for finding in found {
                let place = match (&finding.file, finding.line) {
                    (Some(file), Some(line)) => format!("`{file}:{line}` "),
                    (Some(file), None) => format!("`{file}` "),
                    _ => String::new(),
                };
                text.push_str(&format!("\n- {place}{}", finding.description));
            }
        }
        if !self.questions.is_empty() {
            text.push_str("\n\n## Questions\n");
            for question in &self.questions {
                text.push_str(&format!("\n- {question}"));
            }
        }
        quiet(&text)
    }
}

/// A pull request that waits for your review.
#[derive(Debug, Serialize)]
pub struct Waiting {
    pub project: String,
    pub number: u64,
    pub title: String,
    pub author: String,
    /// There is a draft of its review.
    pub drafted: bool,
    /// The pull request has changed since the draft was made.
    pub stale: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Waitings {
    pub waiting: Vec<Waiting>,
    /// One line per project whose pull requests couldn't be read.
    pub problems: Vec<String>,
}

/// Every project's pull requests that ask for your review.
pub fn list(store: &Store, ask: &dyn Fn(&str) -> Result<Vec<Requested>>) -> Result<Waitings> {
    let mut found = Waitings::default();
    for project in store.projects()? {
        let Some(repo) = &project.github else {
            continue;
        };
        match ask(repo) {
            Ok(requested) => {
                for one in requested {
                    let draft = store.review(&project.name, one.number)?;
                    found.waiting.push(Waiting {
                        project: project.name.clone(),
                        number: one.number,
                        title: one.title,
                        author: one.author,
                        drafted: draft.is_some(),
                        stale: draft.is_some_and(|draft| draft.head != one.head),
                    });
                }
            }
            Err(error) => found.problems.push(inbox::problem(&project.name, &error)),
        }
    }
    Ok(found)
}

/// Has an agent read a pull request and keeps the review it drafts.
pub fn draft(
    store: &Store,
    outside: &Outside,
    project: &str,
    number: u64,
    logs: &Path,
    now: u64,
) -> Result<Draft> {
    let project = store.project(project)?;
    let github = project.on_github()?;
    let pull = outside.forge.pull_text(github, number)?;
    ensure!(pull.state == "OPEN", "pull request {number} is not open");
    let head = outside.forge.fetch_pull(&project.repo, number)?;
    let base = outside.forge.fetch(&project.repo, &pull.base)?;
    let mut reach = Reach::of(store, &project, Role::Review)?;
    reach.skills = rules::fitting(store, &project, rules::Step::of(Role::Review))?;
    let errand = Errand {
        role: Role::Review,
        folder: FOLDER,
        repo: &project.repo,
        start: &head,
        log: logs.join(FOLDER).join(format!("{number}.jsonl")),
        reach,
        own: rules::told(store, &project, rules::Step::of(Role::Review))?,
        memory: store.notes_of(&project.name)?,
        choice: None,
        schema: None,
    };
    let mut read_at = String::new();
    let mut cut = false;
    let done: errand::Done<Answer> = errand::run(
        store,
        outside.sandbox,
        outside.agent,
        now,
        errand,
        &mut |folder| {
            outside
                .sandbox
                .receive(FOLDER, &project.repo, &[(&base, "base")])?;
            read_at = folder.resolve("HEAD")?;
            // where it left the base branch: what it changes is what differs from there, and
            // the project's instructions are read from there too, never from the pull request
            let from = folder.merge_base("refs/bigpace/base", "HEAD")?;
            // no command for what is left out: nothing of this folder is run
            let diff = diff::shown(&folder.diff(&from)?, None);
            cut = diff.cut;
            Ok(Brief {
                prompt: prompts::review(&pull.title, &pull.author, &pull.body, &diff),
                trusted: from,
            })
        },
    )?;
    let answer = done.answer;
    let draft = Draft {
        project: project.name.clone(),
        number,
        title: pull.title,
        author: pull.author,
        url: pull.url,
        head: read_at,
        at: now,
        summary: answer.summary,
        findings: answer.findings,
        questions: answer.questions,
        cut,
    };
    store.save_review(&draft)?;
    Ok(draft)
}
