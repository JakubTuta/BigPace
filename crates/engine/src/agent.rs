//! What the pipeline needs from an agent. `ClaudeCli` is the real one; tests use a fake.

use std::path::PathBuf;

use anyhow::Result;
use serde_json::Value;

use crate::models::Role;

pub struct AgentRequest {
    pub task: String,
    pub role: Role,
    pub model: &'static str,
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
}

/// How much of the plan's limits is used, as fractions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usage {
    pub five_hour: f64,
    pub seven_day: f64,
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
    Failed(String),
}

pub struct AgentReport {
    pub end: AgentEnd,
    pub usage: Option<Usage>,
}

pub trait AgentRunner {
    /// `started` gets the session's id as soon as there is one, so that a run that is cut off
    /// can be continued.
    fn run(&self, request: &AgentRequest, started: &mut dyn FnMut(&str)) -> Result<AgentReport>;
}
