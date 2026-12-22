//! Which model and tools each role gets.

use std::time::Duration;

use serde::Serialize;

use crate::task::Size;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Planner,
    Tester,
    Implementer,
    Reviewer,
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
            _ if self.writes() => 30,
            _ => 15,
        };
        Duration::from_secs(minutes * 60)
    }

    pub fn model(self, size: Size, last_round: bool) -> &'static str {
        if self == Role::Scout {
            return "haiku";
        }
        let opus = match (self, size) {
            (Role::Tester, _) | (_, Size::Small) => false,
            (Role::Implementer, Size::Normal) => last_round,
            _ => true,
        };
        if opus { "opus" } else { "sonnet" }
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
