//! The plan step, and the documentation it says will be needed.

use anyhow::Result;

use super::Answer;
use super::Engine;
use crate::lookup::{self};
use crate::models::Role;
use crate::prompts;
use crate::state::Event;
use crate::task::{Gate, Library, Plan, Project, Task};

/// Libraries looked up for one plan.
const MOST_LIBRARIES: usize = 3;

/// What the project has decides over what anyone says about tests.
pub(super) fn allow_for_gate(plan: &mut Plan, project: &Project) {
    plan.no_tests = project.gate == Gate::Open;
    plan.add_tests |= project.gate == Gate::SetUp;
}

impl Engine<'_> {
    /// The areas where a change is looked at more closely: the app's, and the project's paths.
    pub(super) fn risky_areas(&self, project: &Project) -> Result<Vec<String>> {
        let mut areas = self.store.settings()?.risky_areas;
        areas.extend(
            project
                .risky_paths
                .iter()
                .map(|path| format!("Changes under `{path}`")),
        );
        Ok(areas)
    }

    pub(super) fn plan(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let prompt = prompts::planner(task, project, &self.risky_areas(project)?);
        let answer = self.ask(task, Role::Planner, prompt, None, false);
        self.restore_folder(task)?;
        let mut plan: Plan = match answer? {
            Answer::Got(plan) => plan,
            Answer::Stop(event) => return Ok(event),
        };
        // a question needs its answer; whether to read the plan was the person's to say. Where the
        // app confirmed for them, a risky area the planner found is theirs to look at first
        let needs_approval = task.plan_first
            || !plan.questions.is_empty()
            || (task.self_confirmed && !plan.risky_areas.is_empty());
        allow_for_gate(&mut plan, project);
        task.documentation = match project.lookup {
            true => self.documentation(task, &plan.libraries)?,
            false => None,
        };
        let write_tests = plan.writes_tests() && project.tester_writes(task.size);
        task.plan = Some(plan);
        task.feedback = None;
        Ok(Event::Planned {
            needs_approval,
            write_tests,
        })
    }

    /// Looks up what the planner named, so that the writer has it whether or not it would have
    /// asked. One that can't be had is noted, and the task goes on without it.
    pub(super) fn documentation(
        &self,
        task: &Task,
        libraries: &[Library],
    ) -> Result<Option<String>> {
        let context7 = lookup::Server::new(&[], self.web);
        let mut text = String::new();
        for library in libraries.iter().take(MOST_LIBRARIES) {
            match context7.documentation(&library.name, &library.version, &library.question) {
                Ok((id, found)) => {
                    let question = &library.question;
                    self.note(task, &format!("looked up {id} for the writer: {question}"))?;
                    text.push_str(&format!("\n## {} ({id})\n\n{found}\n", library.name));
                }
                Err(error) => {
                    let name = &library.name;
                    self.note(task, &format!("no documentation for {name}: {error:#}"))?;
                }
            }
        }
        Ok((!text.is_empty()).then_some(text))
    }
}
