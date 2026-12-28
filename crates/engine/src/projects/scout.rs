//! The scout, which suggests a project's check commands.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::top;
use crate::agent::{AgentRunner, Reach};
use crate::errand::{self, Brief, Errand};
use crate::models::Role;
use crate::pipeline::one_command;
use crate::sandbox::Sandbox;
use crate::screen;
use crate::store::Store;
use crate::task::{Check, Checks, Screen};
use crate::worker::now;

/// The sandbox folder the scout reads; apart from the one commands are tried in.
const SCOUT: &str = "scout";

/// What the scout suggests. The person confirms the commands before anything uses them.
#[derive(Debug, Serialize)]
pub struct Scouted {
    pub checks: Checks,
    /// What it went by, in its words.
    pub why: String,
    /// How to use the app on screen, if it is one that shows.
    pub screen: Option<Screen>,
}

#[derive(Deserialize)]
struct ScoutAnswer {
    setup: Option<String>,
    test: Option<String>,
    lint: Option<String>,
    typecheck: Option<String>,
    build: Option<String>,
    start: Option<String>,
    address: Option<String>,
    #[serde(default)]
    why: String,
}

/// Has an agent read a fresh copy of the base branch and suggest the check commands.
pub fn scout(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    repo: &Path,
    base: &str,
    logs: &Path,
) -> Result<Scouted> {
    let repo = top(repo)?;
    let errand = Errand {
        role: Role::Scout,
        folder: SCOUT,
        repo: &repo,
        start: &format!("refs/heads/{base}"),
        log: logs.join(SCOUT).join("scout.jsonl"),
        reach: Reach::default(),
        own: None,
        memory: None,
        choice: None,
        schema: None,
    };
    let asked = "Find the commands that set up, test, lint, type-check and build this project.";
    let done: errand::Done<ScoutAnswer> =
        errand::run(store, sandbox, agent, now(), errand, &mut |_| {
            Ok(Brief {
                prompt: asked.into(),
                trusted: "HEAD".into(),
            })
        })?;
    let answer = done.answer;
    let others = [
        ("lint", answer.lint),
        ("typecheck", answer.typecheck),
        ("build", answer.build),
    ];
    Ok(Scouted {
        checks: Checks {
            setup: one_command(answer.setup),
            test: one_command(answer.test).unwrap_or_default(),
            others: others
                .into_iter()
                .filter_map(|(name, command)| {
                    Some(Check {
                        name: name.into(),
                        command: one_command(command)?,
                    })
                })
                .collect(),
        },
        why: answer.why.chars().take(400).collect(),
        // a suggestion that wouldn't be accepted is none
        screen: screen::cleaned(
            &answer.start.unwrap_or_default(),
            &answer.address.unwrap_or_default(),
        )
        .ok()
        .flatten(),
    })
}
