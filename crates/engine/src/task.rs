//! What is stored about projects and tasks, and the structured answers agents give.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::state::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Normal,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    /// The user's own repository on Windows.
    pub repo: PathBuf,
    pub base: String,
    pub checks: Checks,
    /// Commits the app makes carry this authorship only.
    pub author_name: String,
    pub author_email: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Checks {
    /// Installs dependencies. The only command that gets network access.
    pub setup: Option<String>,
    pub test: String,
    pub others: Vec<Check>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub project: String,
    pub title: String,
    pub description: String,
    /// "Done when" items. At least one.
    pub done_when: Vec<String>,
    pub size: Size,
    pub plan_first: bool,
    pub max_rounds: u32,
    pub state: State,
    pub branch: String,
    pub base_commit: Option<String>,
    pub tests_commit: Option<String>,
    pub plan: Option<Plan>,
    /// Passed to the next agent step: check failures, review findings or the user's comment.
    pub feedback: Option<String>,
    pub review: Option<Review>,
    /// Results of the last passing check run, for the reviewer.
    pub check_report: Option<String>,
    /// Things the user should look at before merging.
    pub warnings: Vec<String>,
    /// What the user said after adding the task: answers, retry notes, plan changes. Every
    /// later agent is told, or it can't know what was decided.
    #[serde(default)]
    pub notes: Vec<String>,
    /// Usage limits hit in a row, without an agent finishing in between.
    #[serde(default)]
    pub limit_hits: u32,
}

impl Task {
    /// The task's folder name inside the sandbox.
    pub fn key(&self) -> String {
        format!("t-{}", self.id)
    }

    /// A task that hasn't been started.
    pub fn new(
        id: u64,
        project: String,
        title: String,
        done_when: Vec<String>,
        size: Size,
    ) -> Self {
        Task {
            id,
            project,
            branch: Task::branch_name(id, &title),
            title,
            description: String::new(),
            done_when,
            size,
            plan_first: true,
            max_rounds: 3,
            state: State::New,
            base_commit: None,
            tests_commit: None,
            plan: None,
            feedback: None,
            review: None,
            check_report: None,
            warnings: Vec::new(),
            notes: Vec::new(),
            limit_hits: 0,
        }
    }

    pub fn branch_name(id: u64, title: &str) -> String {
        let slug: String = title
            .to_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
            .chars()
            .take(40)
            .collect();
        format!("agent/t-{id}-{}", slug.trim_end_matches('-'))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    Feature,
    Bugfix,
    Refactor,
    Docs,
    Style,
    Dependencies,
}

impl TaskType {
    /// Writing failing tests first only suits new behaviour and fixes.
    pub fn writes_tests_first(self) -> bool {
        matches!(self, TaskType::Feature | TaskType::Bugfix)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub summary: String,
    pub task_type: TaskType,
    pub steps: Vec<String>,
    #[serde(default)]
    pub interfaces: Vec<String>,
    #[serde(default)]
    pub risky_areas: Vec<String>,
    #[serde(default)]
    pub questions: Vec<String>,
    #[serde(default)]
    pub test_approach: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Review {
    pub summary: String,
    pub done_when: Vec<Verdict>,
    #[serde(default)]
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verdict {
    pub met: bool,
    pub evidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub blocking: bool,
    #[serde(default)]
    pub file: String,
    pub description: String,
}

impl Review {
    /// The reviewer reports; this decides. Every "Done when" item needs its own verdict.
    pub fn passes(&self, items: usize) -> bool {
        self.done_when.len() == items
            && self.done_when.iter().all(|v| v.met)
            && !self.findings.iter().any(|f| f.blocking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_names_are_safe() {
        assert_eq!(
            Task::branch_name(3, "Fix: login -- time-out!"),
            "agent/t-3-fix-login-time-out"
        );
        assert!(Task::branch_name(1, &"word ".repeat(30)).len() <= 52);
    }

    #[test]
    fn a_review_passes_only_with_a_met_verdict_for_every_item() {
        let met = Verdict {
            met: true,
            evidence: "x".into(),
        };
        let mut review = Review {
            summary: String::new(),
            done_when: vec![met.clone()],
            findings: vec![],
        };
        assert!(review.passes(1));
        assert!(!review.passes(2), "an item without a verdict");
        review.findings.push(Finding {
            blocking: true,
            file: String::new(),
            description: "bug".into(),
        });
        assert!(!review.passes(1));
    }
}
