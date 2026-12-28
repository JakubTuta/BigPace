//! The New task form and the setup that follows it: making a task, and confirming how it is
//! worked on.

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::commands;
use crate::inbox;
use crate::models::{self, OwnModels};
use crate::projects;
use crate::queue::{self, Advance, LONGEST_NAME, Queue};
use crate::settings::{self, MOST_ROUNDS};
use crate::state::{Event, State, transition};
use crate::store::Store;
use crate::task::{Efforts, Finish, Gate, Models, Project, Size, Task};
use crate::worker::now;

/// Everything the New task form offers.
#[derive(Debug, Serialize)]
pub struct Options {
    pub projects: Vec<ProjectOption>,
}

#[derive(Debug, Serialize)]
pub struct ProjectOption {
    pub name: String,
    /// What a task can start from: the base branch first, then the person's own.
    pub branches: Vec<String>,
    /// Its tasks start the moment they are added.
    pub trusted: bool,
}

#[derive(Debug, Serialize)]
pub struct QueueOption {
    pub name: String,
    /// The task a new one would wait for.
    pub last: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct FinishOption {
    pub value: Finish,
    pub label: &'static str,
    /// Why it can't be chosen for this project.
    pub unavailable: Option<String>,
}

pub(crate) fn choices(project: &Project) -> Vec<FinishOption> {
    choices_for(project.github.is_some(), project.dev_branch.is_some())
}

/// The same for a project that is still to be made.
pub(crate) fn choices_for(on_github: bool, integration_branch: bool) -> Vec<FinishOption> {
    let no_github = || (!on_github).then(|| "the project isn't on GitHub".to_string());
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
                (!integration_branch).then(|| "no integration branch is set".to_string())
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

pub fn options(store: &Store) -> Result<Options> {
    Ok(Options {
        projects: store.projects()?.into_iter().map(offered).collect(),
    })
}

fn offered(project: Project) -> ProjectOption {
    // a folder that can't be read still offers its base, and leaves the other projects alone
    let own = projects::branches(&project.repo)
        .unwrap_or_default()
        .into_iter()
        .filter(|branch| *branch != project.base && !branch.starts_with("agent/"));
    ProjectOption {
        branches: std::iter::once(project.base.clone()).chain(own).collect(),
        name: project.name,
        trusted: project.trusted,
    }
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
    /// The GitHub issue it comes from; `description` is then the issue's text.
    #[serde(default)]
    pub issue: Option<u64>,
    /// The person's own words about an issue, kept apart from the quoted text.
    #[serde(default)]
    pub note: String,
    /// The task this is a duplicate of.
    #[serde(default)]
    pub copy_of: Option<u64>,
    /// The person's own branch to start from. Empty for the project's base branch; None keeps
    /// what the task being changed or duplicated has.
    #[serde(default)]
    pub from_branch: Option<String>,
    /// "When it's done", where it is said with the task; otherwise the project's usual one.
    /// Said here, as a trusted project's task is being worked on the moment it exists.
    #[serde(default)]
    pub finish: Option<Finish>,
}

/// A task as the form shows it, to change it or to make another like it.
#[derive(Debug, Serialize)]
pub struct Form {
    pub project: String,
    pub title: String,
    pub description: String,
    pub done_when: Vec<String>,
    pub issue: Option<u64>,
    pub note: String,
    pub from_branch: Option<String>,
}

pub fn form(store: &Store, id: u64) -> Result<Form> {
    let task = store.task(id)?;
    // what was said later belongs to that run, not to the next one
    let note = match task.issue {
        Some(_) if commands::not_started(&task.state) => {
            task.notes.first().cloned().unwrap_or_default()
        }
        _ => String::new(),
    };
    // the base branch is the form's usual choice, not one of the others
    let base = store.project(&task.project)?.base;
    Ok(Form {
        project: task.project,
        title: task.title,
        description: task.description,
        done_when: task.done_when,
        issue: task.issue,
        note,
        from_branch: task.from_branch.filter(|branch| *branch != base),
    })
}

/// What the form says, checked against its project.
struct Checked {
    project: Project,
    title: String,
    description: String,
    done_when: Vec<String>,
    from_branch: Option<String>,
}

/// The "Done when" items that say something.
fn items(written: &[String]) -> Vec<String> {
    written
        .iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

/// `kept` is the task whose issue and branch this one may share: the one being changed or
/// duplicated.
fn checked(store: &Store, new: &NewTask, kept: Option<&Task>) -> Result<Checked> {
    let project = store.project(&new.project)?;
    let title = new.title.trim().to_string();
    let mut description = new.description.trim().to_string();
    let done_when = items(&new.done_when);
    ensure!(!title.is_empty(), "add a title");
    if let Some(number) = new.issue {
        project.on_github()?;
        match kept.filter(|task| task.issue == Some(number) && task.project == project.name) {
            // somebody else's text stays as it was read from GitHub
            Some(task) => description.clone_from(&task.description),
            None => inbox::ensure_free(store, &project.name, number)?,
        }
    } else {
        ensure!(!description.is_empty(), "describe the task");
        // an issue may come without a list: setup suggests one
        ensure!(!done_when.is_empty(), "add at least one \"Done when\"");
    }
    let from_branch = match &new.from_branch {
        Some(branch) => Some(branch.trim().to_string()).filter(|branch| !branch.is_empty()),
        // a branch belongs to its project
        None => kept
            .filter(|task| task.project == project.name)
            .and_then(|task| task.from_branch.clone()),
    };
    if let Some(branch) = &from_branch {
        projects::ensure_branch(&project.repo, branch)?;
    }
    Ok(Checked {
        project,
        title,
        description,
        done_when,
        from_branch,
    })
}

/// Puts what the form says on a task that hasn't started.
fn fill(task: &mut Task, new: &NewTask, checked: Checked) {
    let project = std::mem::replace(&mut task.project, checked.project.name);
    task.branch = Task::branch_name(task.id, &checked.title);
    task.title = checked.title;
    task.description = checked.description;
    task.done_when = checked.done_when;
    // a branch the person names is where it starts, whatever it was made to come after
    let named = new.from_branch.as_deref().map(str::trim);
    if named.is_some_and(|branch| !branch.is_empty()) || task.project != project {
        task.after = None;
    }
    task.from_branch = checked.from_branch;
    task.issue = new.issue;
    task.notes.clear();
    let note = new.note.trim();
    if new.issue.is_some() && !note.is_empty() {
        task.notes.push(note.to_string());
    }
}

/// What a task in a project starts from, before setup and the person have their say.
pub fn start_from(task: &mut Task, project: &Project, settings: &settings::Settings) {
    let defaults = settings::defaults(project, settings);
    // an issue is someone else's text: its plan is shown first unless you say otherwise
    task.plan_first = defaults.plan_first || task.issue.is_some();
    task.max_rounds = defaults.max_rounds;
    task.finish = defaults.finish;
}

/// The place behind everything that is queued.
fn last_place(store: &Store) -> Result<u64> {
    Ok(store
        .tasks()?
        .iter()
        .map(|task| task.place)
        .max()
        .unwrap_or(0)
        + 1)
}

/// Adds the task. Nothing happens to it until its setup is run.
pub fn create(store: &Store, new: NewTask) -> Result<Task> {
    create_queued(store, new, None)
}

/// Where a task stands among others that are made together.
pub(crate) struct InTurn<'a> {
    pub queue: &'a str,
    /// The task it builds on.
    pub after: Option<u64>,
}

/// Adds a task that is to take its turn in a queue. Its place there is the one it is made in,
/// however long each one's setup takes.
pub(crate) fn create_queued(store: &Store, new: NewTask, turn: Option<InTurn>) -> Result<Task> {
    if let Some(turn) = &turn
        && store.queue(turn.queue)?.is_none()
    {
        store.save_queue(&Queue {
            name: turn.queue.into(),
            advance: Advance::default(),
        })?;
    }
    let source = new.copy_of.map(|id| store.task(id)).transpose()?;
    let checked = checked(store, &new, source.as_ref())?;
    let settings = store.settings()?;
    let project = checked.project.clone();

    let task = store.add_task(|id| {
        let mut task = Task::new(id, String::new(), String::new(), Vec::new(), Size::Normal);
        fill(&mut task, &new, checked);
        start_from(&mut task, &project, &settings);
        task.finish = new.finish.unwrap_or(task.finish);
        task.place = id;
        task.queue = turn.as_ref().map(|turn| turn.queue.into());
        task.after = turn.as_ref().and_then(|turn| turn.after);
        task
    })?;
    // a trusted project's tasks don't wait to be told
    if project.trusted {
        return commands::set_up(store, task.id);
    }
    Ok(task)
}

/// Changes a task that hasn't started. In another project it has to be set up again.
pub fn change(store: &Store, id: u64, new: NewTask) -> Result<Task> {
    store.by_you(|| changed(store, id, new))
}

fn changed(store: &Store, id: u64, new: NewTask) -> Result<Task> {
    let before = store.task(id)?;
    let checked = checked(store, &new, Some(&before))?;
    let settings = store.settings()?;
    let project = checked.project.clone();

    let task = store.update_task(id, |task| {
        // the worker may have started it while the form was open
        ensure!(
            commands::not_started(&task.state),
            "the task has started: it can't be changed now"
        );
        ensure!(
            task.state != State::Ready || !checked.done_when.is_empty(),
            "add at least one \"Done when\""
        );
        let moved = task.project != project.name;
        fill(task, &new, checked);
        if moved {
            task.state = State::New;
            task.size = Size::Normal;
            task.plan_step = true;
            task.tests_first = true;
            task.models = None;
            task.efforts = None;
            task.setup = None;
            task.queue = None;
            task.start_at = None;
            task.after_reset = false;
            start_from(task, &project, &settings);
        }
        Ok(())
    })?;
    store.log(id, "you changed it")?;
    Ok(task)
}

/// What is usual for each size.
#[derive(Debug, Serialize)]
pub struct Usual {
    pub small: Choices,
    pub normal: Choices,
    pub critical: Choices,
}

#[derive(Debug, Serialize)]
pub struct Choices {
    pub models: Models,
    pub efforts: Efforts,
}

fn usual(size: Size, own: &OwnModels) -> Choices {
    Choices {
        models: own.over(models::for_size(size)),
        efforts: models::efforts_for(size),
    }
}

/// What the person confirms or changes before a task starts.
#[derive(Debug, Serialize)]
pub struct SetupForm {
    pub done_when: Vec<String>,
    pub size: Size,
    pub plan: bool,
    pub approve_plan: bool,
    pub tests_first: bool,
    pub models: Models,
    pub efforts: Efforts,
    pub max_rounds: u32,
    pub finish: Finish,
    /// The project has tests, so whether a change needs new ones is a choice.
    pub has_tests: bool,
    /// The task is to set them up, which a tester does whatever the size.
    pub sets_up_tests: bool,
    pub usual: Usual,
    pub finishes: Vec<FinishOption>,
    pub queues: Vec<QueueOption>,
    /// When the usage limit resets, if that is known.
    pub reset: Option<String>,
    /// The queue it was put in, the time it was given, as `HH:MM`, or the reset.
    pub queue: Option<String>,
    pub time: Option<String>,
    pub after_reset: bool,
}

pub fn setup_form(store: &Store, id: u64) -> Result<SetupForm> {
    let task = store.task(id)?;
    let project = store.project(&task.project)?;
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
    Ok(SetupForm {
        size: task.size,
        plan: task.plan_step,
        approve_plan: task.plan_first,
        tests_first: task.tests_first,
        models: task
            .models
            .unwrap_or_else(|| settings.models.over(models::for_size(task.size))),
        efforts: task
            .efforts
            .unwrap_or_else(|| models::efforts_for(task.size)),
        max_rounds: task.max_rounds,
        finish: task.finish,
        has_tests: project.gate == Gate::Tests,
        sets_up_tests: project.gate == Gate::SetUp,
        usual: Usual {
            small: usual(Size::Small, &settings.models),
            normal: usual(Size::Normal, &settings.models),
            critical: usual(Size::Critical, &settings.models),
        },
        finishes: choices(&project),
        queues,
        reset: next_reset(store, now())?
            .map(|at| store.when(at))
            .transpose()?,
        queue: task.queue.clone(),
        time: task.start_at.map(|at| store.clock(at)).transpose()?,
        after_reset: task.after_reset,
        done_when: task.done_when,
    })
}

/// The person's answer to a suggestion.
#[derive(Debug, Clone, Deserialize)]
pub struct Confirm {
    pub done_when: Vec<String>,
    pub size: Size,
    pub plan: bool,
    pub approve_plan: bool,
    pub tests_first: bool,
    pub models: Models,
    pub efforts: Efforts,
    pub max_rounds: u32,
    pub finish: Finish,
    #[serde(default)]
    pub start: When,
}

/// The suggestion as it stands, for where there is no form to change it in.
pub fn as_suggested(store: &Store, id: u64) -> Result<Confirm> {
    let form = setup_form(store, id)?;
    Ok(Confirm {
        done_when: form.done_when,
        size: form.size,
        plan: form.plan,
        approve_plan: form.approve_plan,
        tests_first: form.tests_first,
        models: form.models,
        efforts: form.efforts,
        max_rounds: form.max_rounds,
        finish: form.finish,
        // one that was made to take its turn keeps it
        start: form.queue.map_or(When::Now, |name| When::Queue {
            name,
            advance: None,
        }),
    })
}

/// Takes the settings the person confirmed, and starts the task or holds it as asked.
pub fn confirm(store: &Store, id: u64, chosen: Confirm) -> Result<Task> {
    store.by_you(|| confirmed(store, id, chosen, false))
}

/// Confirms the suggestion as it stands, in place of the person, and starts the task. Its plan
/// is shown first only where the project itself says that plans are to be approved.
pub(crate) fn confirm_for_trusted(store: &Store, id: u64) -> Result<Task> {
    let task = store.task(id)?;
    let project = store.project(&task.project)?;
    let chosen = Confirm {
        approve_plan: project.plan_first == Some(true),
        ..as_suggested(store, id)?
    };
    confirmed(store, id, chosen, true)
}

fn confirmed(store: &Store, id: u64, chosen: Confirm, by_app: bool) -> Result<Task> {
    let task = store.task(id)?;
    let project = store.project(&task.project)?;
    let done_when = items(&chosen.done_when);
    ensure!(!done_when.is_empty(), "add at least one \"Done when\"");
    ensure!(
        (1..=MOST_ROUNDS).contains(&chosen.max_rounds),
        "a task has 1 to {MOST_ROUNDS} rounds"
    );
    if let Some(why) = choices(&project)
        .into_iter()
        .find(|choice| choice.value == chosen.finish)
        .and_then(|choice| choice.unavailable)
    {
        anyhow::bail!("that can't be chosen for \"When it's done\": {why}");
    }
    let held = held(store, &chosen.start, now())?;
    let place = last_place(store)?;

    let task = store.update_task(id, |task| {
        task.state = transition(&task.state, Event::Confirmed, task.max_rounds)?;
        task.done_when = done_when;
        task.size = chosen.size;
        task.plan_step = chosen.plan;
        task.plan_first = chosen.plan && chosen.approve_plan;
        task.tests_first = chosen.tests_first;
        task.models = Some(chosen.models);
        task.efforts = Some(chosen.efforts);
        task.max_rounds = chosen.max_rounds;
        task.finish = chosen.finish;
        let queue = held.queue.as_ref().map(|queue| queue.name.clone());
        // it keeps its place while it stays in its queue
        if task.queue != queue {
            task.place = place;
        }
        task.queue = queue;
        task.start_at = held.at;
        task.after_reset = held.after_reset;
        task.self_confirmed = by_app;
        Ok(())
    })?;
    store.log(
        id,
        if by_app {
            "the app confirmed the setup, as the project is trusted"
        } else {
            "you confirmed the setup"
        },
    )?;
    settle(store, task, held)
}

/// Starts the task, or records what it waits for.
fn settle(store: &Store, task: Task, held: Held) -> Result<Task> {
    if let Some(queue) = held.queue {
        store.save_queue(&queue)?;
        store.log(task.id, &format!("queued in {}", queue.name))?;
    } else if let Some(at) = held.at {
        store.log(task.id, &format!("scheduled for {}", store.when(at)?))?;
    } else {
        return commands::start(store, task.id, None);
    }
    Ok(task)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        store
            .save_project(&Project {
                repo: folder.path().into(),
                ..Project::example("local")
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
            issue: None,
            note: String::new(),
            copy_of: None,
            from_branch: None,
            finish: None,
        }
    }

    fn on_github(store: &Store) {
        let mut project = store.project("local").unwrap();
        project.github = Some("me/local".into());
        store.save_project(&project).unwrap();
    }

    /// Stands in for the setup step: the suggestion is on the task, waiting to be confirmed.
    fn suggested(store: &Store, id: u64) -> Confirm {
        store
            .update_task(id, |task| {
                task.state = State::SetupReady;
                Ok(())
            })
            .unwrap();
        as_suggested(store, id).unwrap()
    }

    fn set_up(store: &Store, start: When) -> Task {
        let task = create(store, filled()).unwrap();
        let chosen = Confirm {
            start,
            ..suggested(store, task.id)
        };
        confirm(store, task.id, chosen).unwrap()
    }

    #[test]
    fn a_new_task_waits_to_be_set_up_and_starts_once_confirmed() {
        let (_folder, store) = store();
        let task = create(&store, filled()).unwrap();
        assert_eq!(task.state, State::New);
        assert_eq!(task.title, "Say hello");
        assert_eq!(task.done_when, ["it says hello"]);
        let chosen = suggested(&store, task.id);
        assert_eq!(
            confirm(&store, task.id, chosen.clone()).unwrap().state,
            State::Preparing
        );
        assert!(confirm(&store, task.id, chosen).is_err(), "only once");
    }

    #[test]
    fn the_plan_is_yours_to_turn_off_for_every_task() {
        let (_folder, store) = store();
        let task = create(&store, filled()).unwrap();
        let chosen = Confirm {
            size: Size::Critical,
            plan: true,
            approve_plan: false,
            ..suggested(&store, task.id)
        };
        let task = confirm(&store, task.id, chosen).unwrap();
        assert!(task.plan_step && !task.plan_first);

        let task = create(&store, filled()).unwrap();
        let chosen = Confirm {
            size: Size::Critical,
            plan: false,
            approve_plan: false,
            ..suggested(&store, task.id)
        };
        let task = confirm(&store, task.id, chosen).unwrap();
        assert!(!task.plan_step && !task.plan_first);

        on_github(&store);
        let from_issue = || NewTask {
            description: String::new(),
            done_when: vec![],
            issue: Some(7),
            note: " keep the old name ".into(),
            ..filled()
        };
        let task = create(&store, from_issue()).unwrap();
        assert_eq!(task.notes, ["keep the old name"]);
        assert!(create(&store, from_issue()).is_err());
        let chosen = Confirm {
            plan: false,
            approve_plan: false,
            ..suggested(&store, task.id)
        };
        assert!(
            confirm(&store, task.id, chosen.clone()).is_err(),
            "no list yet"
        );
        let chosen = Confirm {
            done_when: vec!["it works".into()],
            ..chosen
        };
        let task = confirm(&store, task.id, chosen).unwrap();
        assert!(!task.plan_step && !task.plan_first, "it is yours to say");
    }

    #[test]
    fn a_confirmed_task_can_be_queued_or_given_a_time() {
        let (_folder, store) = store();
        let queued = |name: &str| When::Queue {
            name: name.into(),
            advance: Some(Advance::AfterPr),
        };
        let task = set_up(&store, queued(" ui "));
        assert_eq!(
            (task.state, task.queue.as_deref()),
            (State::Ready, Some("ui"))
        );
        assert_eq!(
            store.queue("ui").unwrap().unwrap().advance,
            Advance::AfterPr
        );
        let form = setup_form(&store, create(&store, filled()).unwrap().id).unwrap();
        assert_eq!(form.queues[0].last.as_deref(), Some("Say hello"));

        let at = |time: &str| When::At { time: time.into() };
        let task = set_up(&store, at("18:00"));
        let start = task.start_at.unwrap();
        assert!(start > now() && start <= now() + 25 * 60 * 60);
        assert!(store.when(start).unwrap().ends_with("18:00"));
        let refused = |start: When| {
            let task = create(&store, filled()).unwrap();
            let chosen = Confirm {
                start,
                ..suggested(&store, task.id)
            };
            confirm(&store, task.id, chosen).is_err()
        };
        for wrong in ["", "25:00", "1:5", "noon"] {
            assert!(refused(at(wrong)), "{wrong}");
        }
        assert!(refused(queued("  ")));
        // no agent has run, so no reset time is known
        assert!(refused(When::AfterReset));
    }

    #[test]
    fn a_task_can_be_changed_until_it_starts_and_then_duplicated() {
        let (_folder, store) = store();
        on_github(&store);
        let from_issue = || NewTask {
            description: "The issue's text".into(),
            issue: Some(7),
            ..filled()
        };
        let task = create(&store, from_issue()).unwrap();

        let changed = NewTask {
            title: "Say goodbye".into(),
            description: "not the issue's text".into(),
            ..from_issue()
        };
        let after = change(&store, task.id, changed).unwrap();
        assert_eq!(after.title, "Say goodbye");
        assert_eq!(after.description, "The issue's text");
        assert!(after.branch.ends_with("say-goodbye"));

        let chosen = suggested(&store, task.id);
        confirm(&store, task.id, chosen).unwrap();
        assert!(change(&store, task.id, from_issue()).is_err());

        // the issue is taken, except for a duplicate of the task that has it
        assert!(create(&store, from_issue()).is_err());
        let copy = NewTask {
            copy_of: Some(task.id),
            description: "made up".into(),
            ..from_issue()
        };
        let copy = create(&store, copy).unwrap();
        assert_eq!((copy.state, copy.issue), (State::New, Some(7)));
        assert_eq!(copy.description, "The issue's text");
        assert_eq!(form(&store, copy.id).unwrap().title, "Say hello");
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
        assert!(store.tasks().unwrap().is_empty());

        let task = create(&store, filled()).unwrap();
        let refused = |change: fn(&mut Confirm)| {
            let mut chosen = suggested(&store, task.id);
            change(&mut chosen);
            assert!(confirm(&store, task.id, chosen).is_err());
        };
        refused(|chosen| chosen.max_rounds = 9);
        refused(|chosen| chosen.finish = Finish::PullRequest);
        refused(|chosen| chosen.done_when.clear());
    }
}
