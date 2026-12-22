//! The New task form: what a project allows, and making the task.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::commands;
use crate::github::Forge;
use crate::inbox;
use crate::settings::{self, MOST_ROUNDS};
use crate::store::Store;
use crate::task::{Finish, Project, Size, Task};

#[derive(Debug, Serialize)]
pub struct ProjectOptions {
    pub name: String,
    /// The "When it's done" choices, in the order shown.
    pub finishes: Vec<FinishOption>,
    /// What the form starts from.
    pub finish: Finish,
    pub plan_first: bool,
    pub max_rounds: u32,
}

#[derive(Debug, Serialize)]
pub struct FinishOption {
    pub value: Finish,
    pub label: &'static str,
    /// Why it can't be chosen for this project.
    pub unavailable: Option<String>,
}

pub(crate) fn choices(project: &Project) -> Vec<FinishOption> {
    let no_github = || {
        project
            .github
            .is_none()
            .then(|| "the project isn't on GitHub".to_string())
    };
    let option = |value, label, unavailable| FinishOption {
        value,
        label,
        unavailable,
    };
    vec![
        option(Finish::PullRequest, "Open a PR, I merge it", no_github()),
        option(Finish::AutoMerge, "Merge when checks pass", no_github()),
        option(
            Finish::DevBranch,
            "Merge into my integration branch",
            no_github().or_else(|| {
                project
                    .dev_branch
                    .is_none()
                    .then(|| "no integration branch is set".to_string())
            }),
        ),
        option(Finish::KeepBranch, "Keep the branch, no PR", None),
    ]
}

/// Every project, without asking GitHub anything.
pub fn options(store: &Store) -> Result<Vec<ProjectOptions>> {
    let settings = store.settings()?;
    Ok(store
        .projects()?
        .into_iter()
        .map(|project| {
            let defaults = settings::defaults(&project, &settings);
            ProjectOptions {
                finishes: choices(&project),
                finish: defaults.finish,
                plan_first: defaults.plan_first,
                max_rounds: defaults.max_rounds,
                name: project.name,
            }
        })
        .collect())
}

/// Why GitHub won't merge by itself in this project, if it won't. This asks GitHub.
pub fn auto_merge_refusal(
    store: &Store,
    forge: &dyn Forge,
    project: &str,
) -> Result<Option<String>> {
    let project = store.project(project)?;
    let github = project
        .github
        .as_deref()
        .context("the project isn't on GitHub")?;
    forge.auto_merge_refusal(github, &project.base)
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewTask {
    pub project: String,
    pub title: String,
    pub description: String,
    pub done_when: Vec<String>,
    pub size: Size,
    pub plan_first: bool,
    pub max_rounds: u32,
    pub finish: Finish,
    /// The GitHub issue it comes from; `description` is then the issue's text.
    #[serde(default)]
    pub issue: Option<u64>,
    /// The person's own words about an issue, kept apart from the quoted text.
    #[serde(default)]
    pub note: String,
}

/// Adds the task and queues it.
pub fn create(store: &Store, new: NewTask) -> Result<Task> {
    let project = store.project(&new.project)?;
    let title = new.title.trim().to_string();
    let description = new.description.trim().to_string();
    let done_when: Vec<String> = new
        .done_when
        .iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect();
    ensure!(!title.is_empty(), "add a title");
    if let Some(number) = new.issue {
        inbox::github_of(&project)?;
        inbox::ensure_free(store, &project.name, number)?;
    } else {
        ensure!(!description.is_empty(), "describe the task");
    }
    ensure!(!done_when.is_empty(), "add at least one \"Done when\"");
    ensure!(
        (1..=MOST_ROUNDS).contains(&new.max_rounds),
        "a task has 1 to {MOST_ROUNDS} rounds"
    );
    if let Some(why) = choices(&project)
        .into_iter()
        .find(|choice| choice.value == new.finish)
        .and_then(|choice| choice.unavailable)
    {
        anyhow::bail!("that can't be chosen for \"When it's done\": {why}");
    }
    let critical = new.size == Size::Critical;
    ensure!(
        !(critical && new.finish == Finish::AutoMerge),
        "a critical task isn't merged without you"
    );

    let task = store.add_task(|id| {
        let mut task = Task::new(id, project.name, title, done_when, new.size);
        task.description = description;
        // an issue is someone else's text: its plan is always shown first
        task.plan_first = new.plan_first || critical || new.issue.is_some();
        task.issue = new.issue;
        let note = new.note.trim();
        if new.issue.is_some() && !note.is_empty() {
            task.notes.push(note.to_string());
        }
        task.max_rounds = new.max_rounds;
        task.finish = new.finish;
        task
    })?;
    commands::start(store, task.id, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;
    use crate::task::Checks;

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        store
            .save_project(&Project {
                name: "local".into(),
                repo: folder.path().into(),
                base: "main".into(),
                checks: Checks::default(),
                author_name: "a".into(),
                author_email: "a@b".into(),
                github: None,
                finish: None,
                plan_first: None,
                max_rounds: None,
                dev_branch: None,
                env_file: None,
            })
            .unwrap();
        (folder, store)
    }

    fn filled() -> NewTask {
        NewTask {
            project: "local".into(),
            title: " Say hello ".into(),
            description: "In a file.".into(),
            done_when: vec!["it says hello".into(), "  ".into()],
            size: Size::Critical,
            plan_first: false,
            max_rounds: 1,
            finish: Finish::KeepBranch,
            issue: None,
            note: String::new(),
        }
    }

    #[test]
    fn a_new_task_is_queued_and_a_critical_one_always_plans_first() {
        let (_folder, store) = store();
        let task = create(&store, filled()).unwrap();
        assert_eq!(task.state, State::Preparing);
        assert_eq!(task.title, "Say hello");
        assert_eq!(task.done_when, ["it says hello"]);
        assert!(task.plan_first);
    }

    #[test]
    fn a_task_from_an_issue_keeps_your_words_apart_and_plans_first() {
        let (_folder, store) = store();
        let mut project = store.project("local").unwrap();
        project.github = Some("me/local".into());
        store.save_project(&project).unwrap();
        let from_issue = || NewTask {
            description: String::new(),
            size: Size::Small,
            issue: Some(7),
            note: " keep the old name ".into(),
            ..filled()
        };
        let task = create(&store, from_issue()).unwrap();
        assert_eq!((task.issue, task.plan_first), (Some(7), true));
        assert_eq!(task.notes, ["keep the old name"]);
        assert!(create(&store, from_issue()).is_err());
    }

    #[test]
    fn what_is_missing_or_not_possible_is_refused() {
        let (_folder, store) = store();
        let refused = |change: fn(&mut NewTask)| {
            let mut new = filled();
            change(&mut new);
            assert!(create(&store, new).is_err());
        };
        refused(|new| new.title = "  ".into());
        refused(|new| new.description.clear());
        refused(|new| new.done_when.clear());
        refused(|new| new.max_rounds = 9);
        refused(|new| new.finish = Finish::PullRequest);
        assert!(store.tasks().unwrap().is_empty());
    }
}
