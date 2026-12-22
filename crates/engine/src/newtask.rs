//! The New task form: what a project allows, and making the task.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::commands;
use crate::github::Forge;
use crate::inbox;
use crate::queue::{self, Advance, LONGEST_NAME, Queue};
use crate::settings::{self, MOST_ROUNDS};
use crate::store::Store;
use crate::task::{Finish, Project, Size, Task};
use crate::worker::now;

/// Everything the New task form offers.
#[derive(Debug, Serialize)]
pub struct Options {
    pub projects: Vec<ProjectOptions>,
    pub queues: Vec<QueueOption>,
    /// When the usage limit resets, if that is known.
    pub reset: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct QueueOption {
    pub name: String,
    /// The task a new one would wait for.
    pub last: Option<String>,
}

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

/// When the usage limit next resets, going by the last run.
fn next_reset(store: &Store, now: u64) -> Result<Option<u64>> {
    Ok(store
        .last_usage()?
        .map(|(usage, _)| usage.resets_at)
        .filter(|&at| at > now))
}

/// Every project and queue, without asking GitHub anything.
pub fn options(store: &Store) -> Result<Options> {
    let settings = store.settings()?;
    let tasks = store.tasks()?;
    let queues = store
        .queues()?
        .into_iter()
        .map(|queue| {
            let last = queue::waiting(&tasks, &queue.name)
                .last()
                .copied()
                .or_else(|| queue::blocker(&tasks, &queue, settings.pause_queue));
            QueueOption {
                last: last.map(|task| task.title.clone()),
                name: queue.name,
            }
        })
        .collect();
    let projects = store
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
        .collect();
    Ok(Options {
        projects,
        queues,
        reset: next_reset(store, now())?
            .map(|at| store.when(at))
            .transpose()?,
    })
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

/// When a new task starts.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum When {
    #[default]
    Now,
    /// After the others in a queue. `advance` is for a queue that doesn't exist yet.
    Queue {
        name: String,
        #[serde(default)]
        advance: Option<Advance>,
    },
    AfterReset,
    /// The next time the clock shows this, as `HH:MM`.
    At {
        time: String,
    },
}

/// What `When` comes to: a queue to stand in, or a time to wait for.
#[derive(Default)]
struct Held {
    queue: Option<Queue>,
    at: Option<u64>,
    after_reset: bool,
}

fn held(store: &Store, when: &When, now: u64) -> Result<Held> {
    Ok(match when {
        When::Now => Held::default(),
        When::Queue { name, advance } => {
            let name = name.trim();
            ensure!(!name.is_empty(), "name the queue");
            ensure!(
                name.chars().count() <= LONGEST_NAME,
                "a queue's name is at most {LONGEST_NAME} characters"
            );
            let queue = store.queue(name)?.unwrap_or(Queue {
                name: name.into(),
                advance: advance.unwrap_or_default(),
            });
            Held {
                queue: Some(queue),
                ..Held::default()
            }
        }
        When::AfterReset => Held {
            // a minute's margin, as for a task that waits out the limit
            at: Some(
                next_reset(store, now)?.context("no reset time is known yet: choose a time")? + 60,
            ),
            after_reset: true,
            ..Held::default()
        },
        When::At { time } => Held {
            at: Some(store.next_time(time, now)?),
            ..Held::default()
        },
    })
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
    #[serde(default)]
    pub start: When,
}

/// Adds the task, and starts it now or holds it as asked.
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

    let Held {
        queue,
        at,
        after_reset,
    } = held(store, &new.start, now())?;
    let name = queue.as_ref().map(|queue| queue.name.clone());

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
        task.place = id;
        task.queue = name;
        task.start_at = at;
        task.after_reset = after_reset;
        task
    })?;
    if let Some(queue) = queue {
        store.save_queue(&queue)?;
        store.log(task.id, &format!("queued in {}", queue.name))?;
    } else if let Some(at) = at {
        store.log(task.id, &format!("scheduled for {}", store.when(at)?))?;
    } else {
        return commands::start(store, task.id, None);
    }
    Ok(task)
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
            start: When::Now,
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
    fn a_task_can_be_queued_or_given_a_time() {
        let (_folder, store) = store();
        let queued = |name: &str| NewTask {
            start: When::Queue {
                name: name.into(),
                advance: Some(Advance::AfterPr),
            },
            ..filled()
        };
        let task = create(&store, queued(" ui ")).unwrap();
        assert_eq!(
            (task.state, task.queue.as_deref()),
            (State::New, Some("ui"))
        );
        assert_eq!(
            store.queue("ui").unwrap().unwrap().advance,
            Advance::AfterPr
        );
        assert!(create(&store, queued("  ")).is_err());
        assert_eq!(
            options(&store).unwrap().queues[0].last.as_deref(),
            Some("Say hello")
        );

        let at = |time: &str| NewTask {
            start: When::At { time: time.into() },
            ..filled()
        };
        let task = create(&store, at("18:00")).unwrap();
        let start = task.start_at.unwrap();
        assert!(start > now() && start <= now() + 25 * 60 * 60);
        assert!(store.when(start).unwrap().ends_with("18:00"));
        for wrong in ["", "25:00", "1:5", "noon"] {
            assert!(create(&store, at(wrong)).is_err(), "{wrong}");
        }
        // no agent has run, so no reset time is known
        let after = NewTask {
            start: When::AfterReset,
            ..filled()
        };
        assert!(create(&store, after).is_err());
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
