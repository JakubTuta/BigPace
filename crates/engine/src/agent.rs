//! What the pipeline needs from an agent. `ClaudeCli` is the real one; tests use a fake.

use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::billing::Billing;
use crate::mcp::Tools;
use crate::models::Role;
use crate::settings::McpServer;
use crate::skills::Skill;
use crate::store::Store;
use crate::task::{Effort, Project, Screen};

pub struct AgentRequest<'a> {
    pub task: String,
    pub role: Role,
    pub model: &'static str,
    pub effort: Effort,
    /// Sent on stdin.
    pub prompt: String,
    /// The role prompt and the project's instructions.
    pub instructions: String,
    /// The answer must match this JSON schema.
    pub schema: Value,
    /// Where the raw event stream is written.
    pub log: PathBuf,
    /// The session of an interrupted run, to continue it.
    pub resume: Option<String>,
    pub billing: Billing,
    pub reach: Reach,
    /// The tool that installs dependencies, for a run that may add some.
    pub install: Option<&'a dyn Tools>,
}

/// What a run may reach outside the sandbox. The app serves all of it.
#[derive(Debug, Clone, Default)]
pub struct Reach {
    /// The sites it may read pages from, where it may look things up.
    pub lookup: Option<Vec<String>>,
    /// The connected servers whose tools it may use.
    pub servers: Vec<McpServer>,
    /// The project's skills, which it may open. Read from a commit once there is one.
    pub skills: Vec<Skill>,
    /// Its commands may reach the sites they name, each checked by auto mode: a run that has
    /// commands, in a project the person trusts.
    pub open_network: bool,
    /// How to use the project's app on screen, for the runs that try a change.
    pub screen: Option<Screen>,
}

impl Reach {
    /// What an agent of this role may reach in this project.
    pub fn of(store: &Store, project: &Project, role: Role) -> Result<Self> {
        let settings = store.settings()?;
        let lookup = (role.looks_things_up() && project.lookup).then_some(settings.doc_sites);
        // not for a teammate's pull request: what is written in it mustn't get at your servers
        let connects = role.looks_things_up() && role != Role::Review;
        let servers = settings
            .mcp_servers
            .into_iter()
            .filter(|server| connects && project.servers.contains(&server.name))
            .filter(|server| !server.tools.is_empty())
            .collect();
        Ok(Self {
            lookup,
            servers,
            skills: Vec::new(),
            open_network: project.trusted && role.runs_commands(),
            screen: project
                .screen
                .clone()
                .filter(|_| matches!(role, Role::Implementer | Role::Reviewer)),
        })
    }
}

/// How much of the plan's limits is used, as fractions.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    /// The first reading of the run, to tell what it used.
    pub five_hour_start: f64,
    pub five_hour: f64,
    pub seven_day: f64,
    /// Which 5-hour window the readings are of: when it resets.
    pub resets_at: u64,
}

/// What one run took.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spent {
    pub seconds: f64,
    pub turns: u64,
    /// New input, cache writes included.
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// Claude's estimate at API rates. A run on API credits costs about this; a plan isn't
    /// charged it, and it only helps compare runs.
    pub cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEnd {
    /// The structured answer.
    Ok(Value),
    UsageLimit {
        resets_at: u64,
    },
    /// A safety rule was broken: nothing more runs until the user looks.
    Blocked(String),
    /// API credits can't pay: no key, a refused one, or nothing left to spend.
    Unpaid(String),
    Failed(String),
}

pub struct AgentReport {
    pub end: AgentEnd,
    pub usage: Option<Usage>,
    /// Missing for a run that was cut off.
    pub spent: Option<Spent>,
    /// What it searched, asked and read outside the sandbox, a line each.
    pub looked_up: Vec<String>,
    /// Connected servers it had to do without, and why.
    pub unreached: Vec<String>,
}

pub trait AgentRunner {
    /// `started` gets the session's id as soon as there is one, so that a run that is cut off
    /// can be continued.
    fn run(&self, request: &AgentRequest, started: &mut dyn FnMut(&str)) -> Result<AgentReport>;
}
