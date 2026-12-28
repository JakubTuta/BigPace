//! One run of an agent outside any task: the scout, a meeting note, a review draft. It reads a
//! folder made for it, which is removed afterwards.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::agent::{AgentEnd, AgentRequest, AgentRunner, Reach};
use crate::billing::{self, Pay, Ran};
use crate::git::Repo;
use crate::guidelines;
use crate::models::Role;
use crate::prompts;
use crate::sandbox::Sandbox;
use crate::skills;
use crate::store::Store;
use crate::task::{Effort, Model};

pub struct Errand<'a> {
    pub role: Role,
    /// The sandbox folder it reads, made for this.
    pub folder: &'a str,
    /// What the folder starts from: a ref of this repository.
    pub repo: &'a Path,
    pub start: &'a str,
    pub log: PathBuf,
    pub reach: Reach,
    /// What the person wrote for the agents, where that has a bearing.
    pub own: Option<String>,
    /// The notes kept about the project, where they help.
    pub memory: Option<String>,
    /// The model and effort the person chose, where they could.
    pub choice: Option<(Model, Effort)>,
    /// The shape of the answer, where it isn't the role's usual one.
    pub schema: Option<Value>,
}

/// What the agent is told, put together once its folder is there.
pub struct Brief {
    pub prompt: String,
    /// The commit the project's instructions are read from: one whose content is trusted.
    pub trusted: String,
}

type Briefing<'a> = dyn FnMut(&Repo) -> Result<Brief> + 'a;

/// An errand's answer, and what the agent reached for while finding it.
pub struct Done<T> {
    pub answer: T,
    pub looked_up: Vec<String>,
    /// Connected servers it had to do without.
    pub unreached: Vec<String>,
}

/// Has an agent do an errand, or says why it can't.
pub fn run<T: DeserializeOwned>(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    now: u64,
    errand: Errand,
    brief: &mut Briefing,
) -> Result<Done<T>> {
    // asked before a folder is made for it
    if let Pay::Wait(until) = billing::pay(store, now)? {
        bail!(
            "the usage limit is reached: try again after {}",
            store.clock(until)?
        );
    }
    // held until the folder is gone again
    let _turn = turn(&errand)?;
    sandbox.create(errand.folder, errand.repo, errand.start, errand.folder)?;
    let answer = ask(store, sandbox, agent, now, &errand, brief);
    // a failure to tidy up must not hide the answer
    let _ = sandbox.remove(errand.folder);
    answer
}

/// The only run in this folder, from this process or any other: a second one would replace the
/// folder under the first. The system lets go of the lock if a process dies.
fn turn(errand: &Errand) -> Result<File> {
    // every errand logs to logs/<its kind>/
    let logs = errand.log.parent().and_then(Path::parent);
    let logs = logs.context("the log has no folder")?;
    fs::create_dir_all(logs)?;
    let file = File::create(logs.join(format!("{}.lock", errand.folder)))?;
    if file.try_lock().is_err() {
        bail!("another request of this kind is still being worked on: try again when it is done");
    }
    Ok(file)
}

fn ask<T: DeserializeOwned>(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    now: u64,
    errand: &Errand,
    brief: &mut Briefing,
) -> Result<Done<T>> {
    let folder = Repo {
        sandbox,
        task: errand.folder.into(),
        keep_out: Vec::new(),
    };
    let Brief { prompt, trusted } = brief(&folder)?;
    let role = errand.role;
    // from the commit, not the folder: what is in a folder can't change what agents are told
    let project_instructions = guidelines::read(&folder, &trusted, role)?;
    let mut reach = errand.reach.clone();
    if role.looks_things_up() {
        // the person's own come after the project's
        let theirs = std::mem::replace(&mut reach.skills, skills::read(&folder, &trusted)?);
        reach.skills.extend(theirs);
    }
    let mut request = |billing| -> Result<AgentRequest> {
        Ok(AgentRequest {
            task: errand.folder.into(),
            role,
            model: errand.choice.map_or_else(
                || role.model(Default::default(), false),
                |(model, _)| model.name(),
            ),
            effort: errand
                .choice
                .map_or_else(|| role.effort(Default::default()), |(_, effort)| effort),
            prompt: prompt.clone(),
            instructions: prompts::instructions(
                role,
                false,
                project_instructions.as_deref(),
                errand.own.as_deref(),
                errand.memory.as_deref(),
                &reach,
            ),
            reach: reach.clone(),
            schema: errand
                .schema
                .clone()
                .unwrap_or_else(|| prompts::schema(role, false)),
            log: errand.log.clone(),
            resume: None,
            billing,
            install: None,
        })
    };
    let report = match billing::run(store, agent, 0, now, &mut request, &mut |_| Ok(()))? {
        Ran::Done { report, .. } => report,
        Ran::Wait { until, why } => bail!(
            "{}: try again after {}",
            why.as_deref().unwrap_or("the usage limit is reached"),
            store.clock(until)?
        ),
    };
    match report.end {
        AgentEnd::Ok(value) => {
            let answer = serde_json::from_value(value).with_context(|| {
                format!(
                    "the answer of the {} agent has the wrong shape",
                    role.name()
                )
            })?;
            Ok(Done {
                answer,
                looked_up: report.looked_up,
                unreached: report.unreached,
            })
        }
        AgentEnd::UsageLimit { .. } => bail!("the usage limit is reached"),
        AgentEnd::Blocked(reason) | AgentEnd::Failed(reason) | AgentEnd::Unpaid(reason) => {
            bail!("{reason}")
        }
    }
}
