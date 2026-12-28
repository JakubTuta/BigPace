//! One agent run of a step: what it is given, how it may end, and going on with it later.

use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::Engine;
use super::effective;
use super::scripts_compared_with;
use super::unlocked;
use crate::agent::{AgentEnd, AgentReport, AgentRequest, Reach};
use crate::billing::{self, Billing, Ran};
use crate::guidelines;
use crate::install::Install;
use crate::mcp::Tools;
use crate::models::{self, Role};
use crate::prompts;
use crate::rules;
use crate::skills;
use crate::state::{Event, Need};
use crate::task::{Answered, Conversation, Task};
use crate::worker::now;

/// How long after its run a finished conversation is gone on with. Runs are cached for an
/// hour: within it, reading a conversation again costs little, and after it starting over does
/// no worse.
pub(super) const KEEP_WARM: u64 = 50 * 60;

/// Automatic continues in a row, after usage limits, before a person is asked.
const MAX_RESUMES: u32 = 3;

/// An agent's answer, or the event that ends the step because there is none.
pub(super) enum Answer<T> {
    Got(T),
    Stop(Event),
}

/// What the end of a run is read by.
struct Run {
    /// The task's state it was for.
    step: String,
    role: Role,
    model: &'static str,
    /// The conversation's id, once the agent has given one.
    session: Option<String>,
    /// It went on with a conversation, and didn't start one.
    continued: bool,
}

pub(super) fn parse<T: DeserializeOwned>(role: Role, value: Value) -> Result<T> {
    serde_json::from_value(value)
        .with_context(|| format!("the {}'s answer has the wrong shape", role.name()))
}

impl Engine<'_> {
    /// The conversation a new run of this role may go on with: finished on the model that would
    /// run now, and not long ago.
    pub(super) fn earlier(
        &self,
        task: &Task,
        role: Role,
        last_round: bool,
    ) -> Result<Option<Conversation>> {
        let model = models::of_task(task, &self.store.settings()?.models, role, last_round);
        Ok(task
            .conversations
            .get(role.name())
            .filter(|before| before.model == model)
            .filter(|before| now().saturating_sub(before.ended) < KEEP_WARM)
            .cloned())
    }

    /// `again` is the session of an earlier round and what to say to it, to go on with it.
    /// Without one, or where a run was cut off, `prompt` is not what is sent.
    pub(super) fn ask<T: DeserializeOwned>(
        &self,
        task: &mut Task,
        role: Role,
        prompt: String,
        again: Option<(String, String)>,
        last_round: bool,
    ) -> Result<Answer<T>> {
        let step = format!("{:?}", task.state);
        if let Some(before) = task.answered.take_if(|before| before.step == step) {
            let who = role.name();
            self.note(task, &format!("going on with what the {who} had answered"))?;
            return Ok(Answer::Got(parse(role, before.value)?));
        }
        let base = task
            .base_commit
            .as_deref()
            .context("the task has no base")?;
        // From the base commit, not the folder: task code can't change what agents are told.
        let project_instructions = guidelines::read(&self.repo(task), base, role)?;
        let project = effective(&self.store.project(&task.project)?, task);
        let step_of_role = rules::Step::of(role);
        let own = rules::told(self.store, &project, step_of_role)?;
        let memory = self.store.notes_of(&project.name)?;
        let mut reach = Reach::of(self.store, &project, role)?;
        if role.looks_things_up() {
            reach.skills = skills::read(&self.repo(task), base)?;
            reach
                .skills
                .extend(rules::fitting(self.store, &project, step_of_role)?);
        }
        let model = models::of_task(task, &self.store.settings()?.models, role, last_round);
        let effort = models::effort_of_task(task, role, last_round);
        // for the one role that adds dependencies, where the project has a way to install them
        let install = match project.checks.setup.clone() {
            Some(setup) if role == Role::Implementer => {
                let repo = self.repo(task);
                let scripts_at = scripts_compared_with(task, &repo.head()?);
                Some(Install::new(repo, unlocked(&setup), scripts_at))
            }
            _ => None,
        };
        let tool = install.as_ref().map(|install| install as &dyn Tools);
        let mut continued = false;
        let mut request = |billing| {
            let number = self.store.history(task.id)?.len();
            // a run that was cut off comes before an earlier round's
            let (resume, prompt) = match (self.store.session(task.id, &step)?, &again) {
                (Some(session), _) => (Some(session), prompts::resume(task)),
                (None, Some((session, said))) => (Some(session.clone()), said.clone()),
                (None, None) => (None, prompt.clone()),
            };
            continued = resume.is_some();
            let started = if resume.is_some() {
                "continued"
            } else {
                "started"
            };
            let paid = match billing {
                Billing::Plan => "",
                Billing::Credits => ", on API credits",
            };
            let (who, how) = (role.name(), effort.name());
            self.note(
                task,
                &format!("{who} {started} ({model}, {how} effort{paid})"),
            )?;
            Ok(AgentRequest {
                task: task.key(),
                role,
                model,
                effort,
                prompt,
                instructions: prompts::instructions(
                    role,
                    !project.tester_writes(task.size),
                    project_instructions.as_deref(),
                    own.as_deref(),
                    memory.as_deref(),
                    &reach,
                ),
                reach: reach.clone(),
                schema: prompts::schema(role, !project.tester_writes(task.size)),
                log: self
                    .logs
                    .join(task.key())
                    .join(format!("{number:03}-{}.jsonl", role.name())),
                resume,
                billing,
                install: tool,
            })
        };
        let mut session = None;
        let ran = billing::run(
            self.store,
            self.agent,
            task.id,
            now(),
            &mut request,
            &mut |id| {
                session = Some(id.to_string());
                self.store.set_session(task.id, &step, id)
            },
        )?;
        for line in install.iter().flat_map(|install| install.done.take()) {
            self.note(task, &format!("{}: {line}", role.name()))?;
        }
        let (billing, report) = match ran {
            // the limit is the account's: one task hitting it holds back the others
            Ran::Wait { until, why } => {
                if let Some(why) = why {
                    self.note(task, &format!("{why}: waiting for the plan instead"))?;
                }
                return Ok(Answer::Stop(Event::LimitHit { until }));
            }
            Ran::Done { billing, report } => (billing, report),
        };
        self.note_run(task, role, billing, &report)?;
        let run = Run {
            step,
            role,
            model,
            session,
            continued,
        };
        self.concluded(task, run, report.end)
    }

    /// Puts into the task's history what a run did besides answering.
    fn note_run(
        &self,
        task: &Task,
        role: Role,
        billing: Billing,
        report: &AgentReport,
    ) -> Result<()> {
        for why in &report.unreached {
            self.note(task, &format!("{}: {why}", role.name()))?;
        }
        for what in &report.looked_up {
            self.note(task, &format!("{} looked up {what}", role.name()))?;
        }
        if let Some(usage) = report.usage {
            let text = format!(
                "usage: 5-hour {:.0}%, week {:.0}%",
                usage.five_hour * 100.0,
                usage.seven_day * 100.0
            );
            self.note(task, &text)?;
        }
        if let (Billing::Credits, Some(spent)) = (billing, report.spent) {
            let text = format!("cost: about ${:.2} of API credits", spent.cost_usd);
            self.note(task, &text)?;
        }
        Ok(())
    }

    /// What the end of a run means for the task.
    fn concluded<T: DeserializeOwned>(
        &self,
        task: &mut Task,
        run: Run,
        end: AgentEnd,
    ) -> Result<Answer<T>> {
        Ok(match end {
            AgentEnd::Ok(value) => {
                task.limit_hits = 0;
                let answer = parse(run.role, value.clone())?;
                if matches!(run.role, Role::Implementer | Role::Reviewer)
                    && let Some(session) = run.session
                {
                    let before = Conversation {
                        session,
                        model: run.model.into(),
                        ended: now(),
                        tests: task.tests_commit.clone(),
                        commit: self.repo(task).head()?,
                    };
                    task.conversations.insert(run.role.name().into(), before);
                }
                task.answered = Some(Answered {
                    step: run.step,
                    value,
                });
                Answer::Got(answer)
            }
            AgentEnd::UsageLimit { .. } => {
                let until = self.store.limit_until()?;
                task.limit_hits += 1;
                Answer::Stop(if task.limit_hits > MAX_RESUMES {
                    Event::Stuck(Need::ResumeFailed)
                } else {
                    Event::LimitHit { until }
                })
            }
            AgentEnd::Blocked(reason) | AgentEnd::Unpaid(reason) => {
                Answer::Stop(Event::Stuck(Need::Blocked { reason }))
            }
            AgentEnd::Failed(reason) => {
                // the conversation may be what fails: the next run starts over
                if run.continued {
                    self.forget(task, run.role)?;
                }
                Answer::Stop(Event::Stuck(Need::StepFailed { reason }))
            }
        })
    }

    /// Makes the next run of this role start a new conversation.
    pub(super) fn forget(&self, task: &mut Task, role: Role) -> Result<()> {
        task.conversations.remove(role.name());
        self.store.clear_session(task.id)
    }
}
