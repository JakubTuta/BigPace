//! One run of an agent outside any task: the scout, a meeting note, a review draft. It reads a
//! folder made for it, which is removed afterwards.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::de::DeserializeOwned;

use crate::agent::{AgentEnd, AgentRequest, AgentRunner};
use crate::billing::{self, Pay, Ran};
use crate::git::Repo;
use crate::guidelines;
use crate::models::Role;
use crate::prompts;
use crate::sandbox::Sandbox;
use crate::store::Store;

pub struct Errand<'a> {
    pub role: Role,
    /// The sandbox folder it reads, made for this.
    pub folder: &'a str,
    /// What the folder starts from: a ref of this repository.
    pub repo: &'a Path,
    pub start: &'a str,
    pub log: PathBuf,
    /// The sites it may read pages from, where it may look things up.
    pub lookup: Option<Vec<String>>,
}

/// What the agent is told, put together once its folder is there.
pub struct Brief {
    pub prompt: String,
    /// The commit the project's instructions are read from: one whose content is trusted.
    pub trusted: String,
}

type Briefing<'a> = dyn FnMut(&Repo) -> Result<Brief> + 'a;

/// Has an agent do an errand. Returns its answer and what it looked up, or says why there is
/// none.
pub fn run<T: DeserializeOwned>(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    now: u64,
    errand: Errand,
    brief: &mut Briefing,
) -> Result<(T, Vec<String>)> {
    // asked before a folder is made for it
    if let Pay::Wait(until) = billing::pay(store, now)? {
        bail!(
            "the usage limit is reached: try again after {}",
            store.clock(until)?
        );
    }
    sandbox.create(errand.folder, errand.repo, errand.start, errand.folder)?;
    let answer = ask(store, sandbox, agent, now, &errand, brief);
    // a failure to tidy up must not hide the answer
    let _ = sandbox.remove(errand.folder);
    answer
}

fn ask<T: DeserializeOwned>(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    now: u64,
    errand: &Errand,
    brief: &mut Briefing,
) -> Result<(T, Vec<String>)> {
    let folder = Repo {
        sandbox,
        task: errand.folder.into(),
        keep_out: Vec::new(),
    };
    let Brief { prompt, trusted } = brief(&folder)?;
    let role = errand.role;
    // from the commit, not the folder: what is in a folder can't change what agents are told
    let project_instructions = guidelines::read(&folder, &trusted, role)?;
    let mut request = |billing| -> Result<AgentRequest> {
        Ok(AgentRequest {
            task: errand.folder.into(),
            role,
            model: role.model(Default::default(), false),
            effort: role.effort(Default::default()),
            prompt: prompt.clone(),
            instructions: prompts::instructions(
                role,
                project_instructions.as_deref(),
                errand.lookup.is_some(),
            ),
            lookup: errand.lookup.clone(),
            schema: prompts::schema(role),
            log: errand.log.clone(),
            resume: None,
            billing,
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
            Ok((answer, report.looked_up))
        }
        AgentEnd::UsageLimit { .. } => bail!("the usage limit is reached"),
        AgentEnd::Blocked(reason) | AgentEnd::Failed(reason) | AgentEnd::Unpaid(reason) => {
            bail!("{reason}")
        }
    }
}
