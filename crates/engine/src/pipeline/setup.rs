//! The setup step: an agent sizes the task and suggests how to work on it.

use anyhow::Result;
use serde::Deserialize;

use super::Answer;
use super::Engine;
use super::local_start;
use crate::models::{OwnModels, Role};
use crate::prompts;
use crate::settings;
use crate::state::Event;
use crate::task::{Model, Models, Project, SetupNotes, Size, Task};

/// What the setup agent suggests.
#[derive(Deserialize)]
struct SetupAnswer {
    size: Size,
    plan: bool,
    tests_first: bool,
    models: Models,
    #[serde(default)]
    done_when: Vec<String>,
    #[serde(default)]
    risky_areas: Vec<String>,
    reason: String,
    brief: String,
}

/// The most "Done when" items a suggestion adds.
const MOST_SUGGESTED: usize = 5;

/// Whether a task starts on its setup's suggestion without the person: in a project they trust,
/// unless it is one they would want to see first.
pub(super) fn runs_by_itself(task: &Task, project: &Project) -> bool {
    project.trusted
        && task.size != Size::Critical
        && task.risky_areas().is_empty()
        && !task.others_issue()
        && !task.done_when.is_empty()
}

/// Puts a suggestion on the task, within what the rules allow. "When it's done" and the number
/// of rounds stay the person's: a task's text may be anyone's.
fn suggest(task: &mut Task, answer: SetupAnswer, own: &OwnModels) {
    task.size = answer.size;
    let mut models = own.over(answer.models);
    // what isn't small has design to get right, which the best model plans
    let designed = task.size != Size::Small;
    if designed && own.planner.is_none() {
        models.planner = Model::Opus;
    }
    task.models = Some(models);
    // a new suggestion starts again from what is usual for its size
    task.efforts = None;
    task.tests_first = answer.tests_first;
    if task.done_when.is_empty() {
        task.done_when = answer
            .done_when
            .iter()
            .map(|item| item.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|item| !item.is_empty())
            .take(MOST_SUGGESTED)
            .collect();
    }
    task.setup = Some(SetupNotes {
        reason: answer.reason.trim().into(),
        brief: answer.brief.trim().into(),
        risky_areas: answer.risky_areas,
    });
    let advised = task.plan_advised();
    task.plan_step = answer.plan || advised || designed;
    task.plan_first |= advised;
}

impl Engine<'_> {
    /// Has an agent read the project and suggest how to work on the task. It changes settings
    /// only: the person confirms them before anything else happens.
    pub(super) fn set_up(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let key = task.key();
        let start = local_start(task, project)?;
        self.sandbox
            .create(&key, &project.repo, &start, &task.branch)?;
        // the folder is new: there is no conversation to go on with
        self.store.clear_session(task.id)?;
        task.self_confirmed = false;
        self.check_issue_author(task, project)?;
        task.base_commit = Some(self.repo(task).head()?);
        let own = self.store.settings()?.models;
        let prompt = prompts::setup(task, project, &self.risky_areas(project)?, &own);
        let answer = self.ask(task, Role::Setup, prompt, None, false);
        task.base_commit = None;
        // the folder was only there to be read
        let removed = self.sandbox.remove(&key);
        let answer: SetupAnswer = match answer? {
            Answer::Got(answer) => answer,
            Answer::Stop(event) => return Ok(event),
        };
        if let Err(error) = removed {
            self.note(task, &format!("could not delete its folder: {error:#}"))?;
        }
        suggest(task, answer, &self.store.settings()?.models);
        Ok(Event::SetUpDone)
    }

    /// An issue the person wrote isn't someone else's text. Where GitHub can't say who wrote
    /// it, it counts as somebody else's.
    fn check_issue_author(&self, task: &mut Task, project: &Project) -> Result<()> {
        let Some(number) = task.issue else {
            return Ok(());
        };
        let asked = project
            .on_github()
            .and_then(|repo| self.forge.wrote_issue(repo, number));
        task.own_issue = asked.unwrap_or(false);
        if task.own_issue {
            task.plan_first = settings::defaults(project, &self.store.settings()?).plan_first;
        }
        Ok(())
    }
}
