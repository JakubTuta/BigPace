//! Which model and tools each role gets.

use std::time::Duration;

use serde::Serialize;

use crate::task::{Model, Models, Size, Task};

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
        }
    }

    /// Planner and reviewer can't change or run anything.
    pub fn writes(self) -> bool {
        matches!(self, Role::Tester | Role::Implementer)
    }

    pub fn tools(self) -> &'static [&'static str] {
        if self.writes() {
            &["Read", "Grep", "Glob", "Edit", "Write", "Bash"]
        } else {
            &["Read", "Grep", "Glob"]
        }
    }

    pub fn time_limit(self) -> Duration {
        let minutes = match self {
            Role::Scout => 5,
            Role::Setup => 10,
            _ if self.writes() => 30,
            _ => 15,
        };
        Duration::from_secs(minutes * 60)
    }

    pub fn model(self, size: Size, last_round: bool) -> &'static str {
        match self {
            Role::Scout => return "haiku",
            // not by size: it is what decides the size
            Role::Setup => return "sonnet",
            _ => {}
        }
        let opus = match (self, size) {
            (Role::Tester, _) | (_, Size::Small) => false,
            (Role::Implementer, Size::Normal) => last_round,
            _ => true,
        };
        if opus { "opus" } else { "sonnet" }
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

/// The model this task's `role` runs on: what was chosen for it, or else by its size.
pub fn of_task(task: &Task, role: Role, last_round: bool) -> &'static str {
    let chosen = task.models.and_then(|models| match role {
        Role::Planner => Some(models.planner),
        Role::Tester => Some(models.tester),
        Role::Implementer if last_round => Some(models.last_round),
        Role::Implementer => Some(models.implementer),
        Role::Reviewer => Some(models.reviewer),
        Role::Setup | Role::Scout => None,
    });
    match chosen {
        Some(model) => model.name(),
        None => role.model(task.size, last_round),
    }
}

/// Who gets which model, as Settings shows it.
#[derive(Debug, Serialize)]
pub struct ModelRow {
    pub role: &'static str,
    pub small: &'static str,
    pub normal: &'static str,
    pub critical: &'static str,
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
    .map(|(role, who, last_round)| ModelRow {
        role,
        small: who.model(Size::Small, last_round),
        normal: who.model(Size::Normal, last_round),
        critical: who.model(Size::Critical, last_round),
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
}
