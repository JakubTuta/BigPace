//! Which model, effort and tools each role gets.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::task::{Effort, Efforts, Model, Models, Phases, Size, Task};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Planner,
    Tester,
    Implementer,
    Reviewer,
    /// Sizes a task before anything is done about it, and suggests how to work on it.
    Setup,
    /// Reads a project to find its check commands. No step of a task.
    Scout,
    /// Words a meeting note from facts the app gathered. No step of a task.
    Notes,
    /// Drafts your review of a teammate's pull request. No step of a task.
    Review,
    /// Talks with you about a project. No step of a task.
    Chat,
    /// Rewrites the notes kept about a project, after a task. No step of a task.
    Memory,
    /// Turns your idea for a new project into its rules and first tasks. No step of a task.
    Founder,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Role::Planner => "planner",
            Role::Tester => "tester",
            Role::Implementer => "implementer",
            Role::Reviewer => "reviewer",
            Role::Setup => "setup",
            Role::Scout => "scout",
            Role::Notes => "notes",
            Role::Review => "review",
            Role::Chat => "chat",
            Role::Memory => "memory",
            Role::Founder => "new-project",
        }
    }

    /// Whether it may look things up, where the project allows that: the roles that work from
    /// the code. The others have no use for it.
    pub fn looks_things_up(self) -> bool {
        matches!(
            self,
            Role::Planner
                | Role::Tester
                | Role::Implementer
                | Role::Reviewer
                | Role::Review
                | Role::Chat
        )
    }

    /// Whether what it writes is part of the change. Planner and reviewer have no tool that
    /// edits, and what their commands change is put back.
    pub fn writes(self) -> bool {
        matches!(self, Role::Tester | Role::Implementer)
    }

    /// Whether it may run commands, in the command sandbox: the roles that work from the code.
    /// Not the one that reads a teammate's pull request, as nothing of what that reads is run.
    pub fn runs_commands(self) -> bool {
        self.writes() || matches!(self, Role::Planner | Role::Reviewer | Role::Chat)
    }

    pub fn tools(self) -> &'static [&'static str] {
        // everything it works from is in its prompt
        if self == Role::Notes {
            &[]
        } else if self.writes() {
            &["Read", "Grep", "Glob", "Edit", "Write", "Bash"]
        } else if self.runs_commands() {
            &["Read", "Grep", "Glob", "Bash"]
        } else {
            &["Read", "Grep", "Glob"]
        }
    }

    pub fn time_limit(self) -> Duration {
        let minutes = match self {
            Role::Scout | Role::Notes => 5,
            Role::Setup | Role::Memory => 10,
            _ if self.runs_commands() => 30,
            _ => 15,
        };
        Duration::from_secs(minutes * 60)
    }

    pub fn model(self, size: Size, last_round: bool) -> &'static str {
        match self {
            Role::Scout | Role::Notes => return "haiku",
            // not by size: it is what decides the size
            Role::Setup | Role::Memory => return "sonnet",
            // a chat goes by what the person chose; this is what it starts with
            Role::Review | Role::Chat | Role::Founder => return "opus",
            _ => {}
        }
        let opus = match (self, size) {
            (Role::Tester, _) | (_, Size::Small) => false,
            (Role::Implementer, Size::Normal) => last_round,
            _ => true,
        };
        if opus { "opus" } else { "sonnet" }
    }

    /// Never `Max` unless the person asks: it can use up the 5-hour window quickly.
    pub fn effort(self, size: Size) -> Effort {
        match (self, size) {
            (Role::Review, _) => Effort::High,
            (Role::Chat | Role::Founder, _) => Effort::Medium,
            (Role::Scout | Role::Setup | Role::Notes | Role::Memory, _) | (_, Size::Small) => {
                Effort::Medium
            }
            (_, Size::Normal) | (Role::Tester, Size::Critical) => Effort::High,
            (_, Size::Critical) => Effort::Xhigh,
        }
    }
}

impl<T: Copy> Phases<T> {
    /// What was chosen for `role`; nothing for the roles that are no phase of a task.
    fn of(&self, role: Role, last_round: bool) -> Option<T> {
        match role {
            Role::Planner => Some(self.planner),
            Role::Tester => Some(self.tester),
            Role::Implementer if last_round => Some(self.last_round),
            Role::Implementer => Some(self.implementer),
            Role::Reviewer => Some(self.reviewer),
            Role::Setup
            | Role::Scout
            | Role::Notes
            | Role::Review
            | Role::Chat
            | Role::Memory
            | Role::Founder => None,
        }
    }
}

/// The model the person chose to always use for a step. None goes by the size of the task.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnModels {
    pub planner: Option<Model>,
    pub tester: Option<Model>,
    /// In every round, the last one too.
    pub implementer: Option<Model>,
    pub reviewer: Option<Model>,
}

impl OwnModels {
    /// `usual`, or a suggestion, with what the person chose put over it.
    pub fn over(&self, usual: Models) -> Models {
        Models {
            planner: self.planner.unwrap_or(usual.planner),
            tester: self.tester.unwrap_or(usual.tester),
            implementer: self.implementer.unwrap_or(usual.implementer),
            last_round: self.implementer.unwrap_or(usual.last_round),
            reviewer: self.reviewer.unwrap_or(usual.reviewer),
        }
    }
}

/// The usual choice for a size.
pub fn for_size(size: Size) -> Models {
    let usual = |role: Role, last_round| match role.model(size, last_round) {
        "opus" => Model::Opus,
        "haiku" => Model::Haiku,
        _ => Model::Sonnet,
    };
    Models {
        planner: usual(Role::Planner, false),
        tester: usual(Role::Tester, false),
        implementer: usual(Role::Implementer, false),
        last_round: usual(Role::Implementer, true),
        reviewer: usual(Role::Reviewer, false),
    }
}

/// The usual effort for a size.
pub fn efforts_for(size: Size) -> Efforts {
    Efforts {
        planner: Role::Planner.effort(size),
        tester: Role::Tester.effort(size),
        implementer: Role::Implementer.effort(size),
        last_round: Role::Implementer.effort(size),
        reviewer: Role::Reviewer.effort(size),
    }
}

/// The model this task's `role` runs on: what was chosen for it, then what the person always
/// uses for that step, or else by its size.
pub fn of_task(task: &Task, own: &OwnModels, role: Role, last_round: bool) -> &'static str {
    let models = task.models.unwrap_or_else(|| own.over(for_size(task.size)));
    match models.of(role, last_round) {
        Some(model) => model.name(),
        None => role.model(task.size, last_round),
    }
}

/// The effort it runs with, the same way.
pub fn effort_of_task(task: &Task, role: Role, last_round: bool) -> Effort {
    let chosen = task.efforts.and_then(|chosen| chosen.of(role, last_round));
    chosen.unwrap_or_else(|| role.effort(task.size))
}

/// Who gets which model and effort, as Settings shows it.
#[derive(Debug, Serialize)]
pub struct ModelRow {
    pub role: &'static str,
    pub small: Choice,
    pub normal: Choice,
    pub critical: Choice,
}

#[derive(Debug, Serialize)]
pub struct Choice {
    pub model: &'static str,
    pub effort: Effort,
}

pub fn table() -> Vec<ModelRow> {
    [
        ("Setup", Role::Setup, false),
        ("Planner", Role::Planner, false),
        ("Tester", Role::Tester, false),
        ("Implementer", Role::Implementer, false),
        ("Implementer, last round", Role::Implementer, true),
        ("Reviewer", Role::Reviewer, false),
    ]
    .into_iter()
    .map(|(role, who, last_round)| {
        let choice = |size| Choice {
            model: who.model(size, last_round),
            effort: who.effort(size),
        };
        ModelRow {
            role,
            small: choice(Size::Small),
            normal: choice(Size::Normal),
            critical: choice(Size::Critical),
        }
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_follow_the_table_in_the_architecture() {
        use Role::*;
        let row = |size, last| {
            [Planner, Tester, Implementer, Reviewer].map(|role| role.model(size, last))
        };
        assert_eq!(row(Size::Small, true), ["sonnet"; 4]);
        assert_eq!(
            row(Size::Normal, false),
            ["opus", "sonnet", "sonnet", "opus"]
        );
        assert_eq!(row(Size::Normal, true), ["opus", "sonnet", "opus", "opus"]);
        assert_eq!(
            row(Size::Critical, false),
            ["opus", "sonnet", "opus", "opus"]
        );
    }

    #[test]
    fn effort_follows_the_size_unless_the_task_says_otherwise() {
        use Effort::*;
        use Role::*;
        let row = |size| [Planner, Tester, Implementer, Reviewer].map(|role| role.effort(size));
        assert_eq!(row(Size::Small), [Medium; 4]);
        assert_eq!(row(Size::Normal), [High; 4]);
        assert_eq!(row(Size::Critical), [Xhigh, High, Xhigh, Xhigh]);

        let mut task = Task::new(1, "p".into(), "t".into(), vec![], Size::Small);
        assert_eq!(effort_of_task(&task, Implementer, true), Medium);
        task.efforts = Some(Efforts {
            last_round: Max,
            ..efforts_for(Size::Normal)
        });
        assert_eq!(effort_of_task(&task, Implementer, false), High);
        assert_eq!(effort_of_task(&task, Implementer, true), Max);
        // setup decides the size, so it can't go by it or by an earlier choice
        assert_eq!(effort_of_task(&task, Setup, false), Medium);
    }

    #[test]
    fn a_model_you_always_use_goes_over_the_usual_one() {
        use Role::*;
        let own = OwnModels {
            implementer: Some(Model::Opus),
            ..OwnModels::default()
        };
        let task = Task::new(1, "p".into(), "t".into(), vec![], Size::Small);
        assert_eq!(of_task(&task, &own, Implementer, false), "opus");
        assert_eq!(of_task(&task, &own, Implementer, true), "opus");
        assert_eq!(of_task(&task, &own, Planner, false), "sonnet");
        assert_eq!(of_task(&task, &own, Setup, false), "sonnet");
        let mut chosen = task.clone();
        chosen.models = Some(for_size(Size::Small));
        // what was chosen for the task itself comes first
        assert_eq!(of_task(&chosen, &own, Implementer, false), "sonnet");
    }
}
