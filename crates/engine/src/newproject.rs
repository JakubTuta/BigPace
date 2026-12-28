//! Starting a new project from your idea. An agent asks what it has to and plans the rules and
//! the first tasks. Once you have read them, the app makes the folder, its first commit, the
//! repository and the tasks. There is one such draft at a time, kept until it becomes a project
//! or you discard it.

use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::activity;
use crate::agent::{AgentRunner, Reach};
use crate::commands;
use crate::errand::{self, Brief, Errand};
use crate::github::Forge;
use crate::memory::Memory;
use crate::models::Role;
use crate::newtask::{self, FinishOption, InTurn, NewTask};
use crate::pipeline::one_command;
use crate::process::Cancel;
use crate::projects::{self, NewProject, git};
use crate::prompts;
use crate::queue::LONGEST_NAME;
use crate::sandbox::Sandbox;
use crate::state::State;
use crate::store::{self, Store};
use crate::task::{Checks, Effort, Finish, Gate, Model};

/// The sandbox folder the agent reads, and the folder its logs go in.
const FOLDER: &str = "new-project";
const IDEA: usize = 10_000;
const ANSWER: usize = 2_000;
const CLAUDE_MD: usize = 20_000;
const MOST_QUESTIONS: usize = 3;
const MOST_TASKS: usize = 6;
/// GitHub takes 100, and a folder's name should still be readable.
const LONGEST_FOLDER: usize = 60;
const STOPPED: &str = "You stopped it.";

/// What you write to begin with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub idea: String,
    /// Of the project, its folder and its repository.
    pub name: String,
    /// The folder the project's own folder is made in.
    pub parent: PathBuf,
    /// The project to take the starting point from; none takes the one in Settings.
    pub like: Option<String>,
    /// Make a private repository on GitHub too.
    pub github: bool,
    /// What plans it.
    pub model: Model,
    pub effort: Effort,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub question: String,
    /// Suggested ones, the agent's own choice first.
    pub answers: Vec<String>,
}

/// One of the first tasks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Planned {
    pub title: String,
    pub description: String,
    pub done_when: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The language, framework and so on, in a sentence or two.
    pub tools: String,
    /// Empty for none.
    pub setup: String,
    pub test: String,
    pub claude_md: String,
    pub tasks: Vec<Planned>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Draft {
    pub form: Form,
    /// None until they have been asked; empty where nothing needed asking.
    #[serde(default)]
    pub questions: Option<Vec<Question>>,
    #[serde(default)]
    pub answers: Vec<String>,
    #[serde(default)]
    pub plan: Option<Plan>,
    /// Why the last run came to nothing.
    #[serde(default)]
    pub failed: Option<String>,
    /// The log of the run that is going, or went last.
    #[serde(default)]
    log: String,
}

/// The right to work on the draft, held until its run is over.
pub struct Pending {
    _lock: File,
}

fn lock_file(logs: &Path) -> PathBuf {
    logs.join("new-project-draft.lock")
}

/// The only one at the draft, from this process or any other.
fn lock(logs: &Path) -> Result<File> {
    fs::create_dir_all(logs)?;
    let file = File::create(lock_file(logs))?;
    if file.try_lock().is_err() {
        bail!("the new project is still being worked on");
    }
    Ok(file)
}

/// Whether an agent is at work on the draft.
pub fn drafting(logs: &Path) -> bool {
    File::open(lock_file(logs)).is_ok_and(|file| file.try_lock().is_err())
}

fn draft(store: &Store) -> Result<Draft> {
    store.new_project()?.context("there is no new project")
}

/// A name that works as a folder on Windows and as a repository on GitHub.
fn check_name(name: &str) -> Result<()> {
    ensure!(
        (1..=LONGEST_FOLDER).contains(&name.len())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !name.starts_with(['.', '-'])
            && !name.ends_with('.'),
        "a project's name is up to {LONGEST_FOLDER} letters, digits, dashes, dots and underscores"
    );
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|rest| rest.len() == 1 && rest.starts_with(|c: char| c.is_ascii_digit()))
    };
    ensure!(
        !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
            && !numbered("com")
            && !numbered("lpt"),
        "Windows keeps the name {name} for itself"
    );
    Ok(())
}

/// Where the project goes, if nothing is in the way there.
fn free_folder(store: &Store, form: &Form) -> Result<PathBuf> {
    check_name(&form.name)?;
    ensure!(
        form.parent.is_absolute(),
        "give the folder it goes in as a full path"
    );
    let folder = form.parent.join(&form.name);
    ensure!(
        projects::existing(store, &form.name, &folder)?.is_none(),
        "there is already a project called {}",
        form.name
    );
    let empty = match fs::read_dir(&folder) {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => !folder.exists(),
    };
    ensure!(
        empty,
        "{} is already there and isn't empty",
        folder.display()
    );
    Ok(folder)
}

/// Keeps what you wrote, and takes the draft to have it read.
pub fn begin(store: &Store, logs: &Path, mut form: Form) -> Result<Pending> {
    form.idea = form.idea.trim().to_string();
    form.name = form.name.trim().to_string();
    ensure!(!form.idea.is_empty(), "say what it should be");
    ensure!(
        form.idea.chars().count() <= IDEA,
        "the idea is at most {IDEA} characters"
    );
    if let Some(like) = &form.like {
        store.project(like)?;
    }
    free_folder(store, &form)?;
    let pending = Pending { _lock: lock(logs)? };
    store.save_new_project(Some(&Draft {
        form,
        questions: None,
        answers: Vec::new(),
        plan: None,
        failed: None,
        log: String::new(),
    }))?;
    Ok(pending)
}

/// Keeps your answers, and takes the draft to have the project planned.
pub fn reply(store: &Store, logs: &Path, answers: Vec<String>) -> Result<Pending> {
    let pending = Pending { _lock: lock(logs)? };
    let mut draft = draft(store)?;
    let asked = draft.questions.as_ref().context("nothing was asked yet")?;
    ensure!(
        answers
            .iter()
            .all(|answer| answer.chars().count() <= ANSWER),
        "an answer is at most {ANSWER} characters"
    );
    draft.answers = answers;
    draft.answers.resize(asked.len(), String::new());
    draft.plan = None;
    draft.failed = None;
    store.save_new_project(Some(&draft))?;
    Ok(pending)
}

/// An empty repository for the agent's folder to be made from, where there is no project to
/// start from. It is never pushed.
fn seed(data: &Path) -> Result<PathBuf> {
    let seed = data.join(FOLDER).join("seed");
    if git(&seed, &["rev-parse", "--verify", "refs/heads/main"]).is_ok() {
        return Ok(seed);
    }
    fs::create_dir_all(&seed)?;
    git(&seed, &["init", "-q", "-b", "main"])?;
    let who = [
        "-c",
        "user.name=Big Pace",
        "-c",
        "user.email=bigpace@localhost",
    ];
    let commit = [
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "Empty",
    ];
    git(&seed, &[&who[..], &commit].concat())?;
    Ok(seed)
}

#[derive(Deserialize)]
struct Asked {
    questions: Vec<Question>,
}

/// Has the agent take the draft's next step: ask its questions, or plan the project.
pub fn run(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    _pending: Pending,
    data: &Path,
    cancel: &Cancel,
    now: u64,
) -> Result<()> {
    let mut draft = draft(store)?;
    draft.failed = None;
    let steps = Steps {
        store,
        sandbox,
        agent,
        data,
        now,
    };
    if let Err(error) = steps.take(&mut draft, cancel) {
        draft.failed = Some(if cancel.is_set() {
            STOPPED.into()
        } else {
            format!("{error:#}")
        });
    }
    store.save_new_project(Some(&draft))
}

struct Steps<'a> {
    store: &'a Store,
    sandbox: &'a dyn Sandbox,
    agent: &'a dyn AgentRunner,
    data: &'a Path,
    now: u64,
}

impl Steps<'_> {
    fn take(&self, draft: &mut Draft, cancel: &Cancel) -> Result<()> {
        if draft.questions.is_none() {
            let asked: Asked = self.ask(draft, "ask", prompts::new_project_questions_schema())?;
            let mut questions = asked.questions;
            questions.retain(|question| !question.question.trim().is_empty());
            questions.truncate(MOST_QUESTIONS);
            draft.answers = vec![String::new(); questions.len()];
            let none = questions.is_empty();
            draft.questions = Some(questions);
            // nothing to ask: straight on to the plan
            if !none {
                return Ok(());
            }
            ensure!(!cancel.is_set(), STOPPED);
        }
        let mut plan: Plan = self.ask(draft, "plan", prompts::new_project_plan_schema())?;
        plan.setup = one_command(Some(plan.setup)).unwrap_or_default();
        plan.test = one_command(Some(plan.test)).unwrap_or_default();
        plan.claude_md = plan.claude_md.trim().to_string();
        plan.tasks.truncate(MOST_TASKS);
        draft.plan = Some(plan);
        Ok(())
    }

    fn ask<T: serde::de::DeserializeOwned>(
        &self,
        draft: &mut Draft,
        step: &str,
        schema: serde_json::Value,
    ) -> Result<T> {
        let form = draft.form.clone();
        let like = form
            .like
            .as_deref()
            .map(|name| self.store.project(name))
            .transpose()?;
        let (repo, start) = match &like {
            Some(project) => (project.repo.clone(), format!("refs/heads/{}", project.base)),
            None => (seed(self.data)?, "refs/heads/main".into()),
        };
        let starting_point = match &like {
            Some(project) => format!(
                "Take it from the project {}, which is in this folder: its CLAUDE.md, manifests \
                 and layout.",
                project.name
            ),
            None => self.store.settings()?.starting_point,
        };
        let prompt = if step == "ask" {
            prompts::new_project_questions(&form.name, &form.idea, &starting_point)
        } else {
            let questions = draft.questions.as_deref().unwrap_or_default();
            let answered: Vec<(&str, &str)> = questions
                .iter()
                .zip(&draft.answers)
                .map(|(asked, answer)| match answer.trim() {
                    "" => (asked.question.as_str(), "You choose."),
                    answer => (asked.question.as_str(), answer),
                })
                .collect();
            prompts::new_project_plan(&form.name, &form.idea, &starting_point, &answered)
        };
        draft.log = format!("{}-{step}.jsonl", self.now);
        // saved before the run, for the page to say what the agent is doing
        self.store.save_new_project(Some(draft))?;
        let errand = Errand {
            role: Role::Founder,
            folder: FOLDER,
            repo: &repo,
            start: &start,
            log: store::logs(self.data).join(FOLDER).join(&draft.log),
            reach: Reach::default(),
            own: None,
            memory: None,
            choice: Some((form.model, form.effort)),
            schema: Some(schema),
        };
        let done = errand::run(
            self.store,
            self.sandbox,
            self.agent,
            self.now,
            errand,
            &mut |folder| {
                Ok(Brief {
                    prompt: prompt.clone(),
                    trusted: folder.head()?,
                })
            },
        )?;
        Ok(done.answer)
    }
}

/// Goes back a step: from the plan to the questions, from those to what you wrote.
pub fn back(store: &Store, logs: &Path) -> Result<()> {
    let _lock = lock(logs)?;
    let mut draft = draft(store)?;
    let asked = draft
        .questions
        .as_ref()
        .is_some_and(|list| !list.is_empty());
    if draft.plan.take().is_none() || !asked {
        draft.questions = None;
    }
    draft.failed = None;
    store.save_new_project(Some(&draft))
}

/// Forgets the draft.
pub fn discard(store: &Store, logs: &Path) -> Result<()> {
    let _lock = lock(logs)?;
    store.save_new_project(None)
}

/// The draft as its page shows it, with what the page needs to offer.
#[derive(Debug, Serialize)]
pub struct View {
    pub draft: Option<Draft>,
    pub running: bool,
    /// What the agent did last, while it works.
    pub doing: Option<String>,
    /// Where a new project is made unless you say otherwise.
    pub parent: PathBuf,
    /// The projects a starting point can be taken from.
    pub projects: Vec<String>,
    /// What "When a task is done" can be for this one, and what it starts as.
    pub finishes: Vec<FinishOption>,
    pub finish: Finish,
}

/// The folder most projects are in, or else `Projects` in the person's home.
fn usual_parent(store: &Store, home: &Path) -> Result<PathBuf> {
    let projects = store.projects()?;
    let mut counts: HashMap<&Path, usize> = HashMap::new();
    for parent in projects.iter().filter_map(|project| project.repo.parent()) {
        *counts.entry(parent).or_default() += 1;
    }
    let most = counts
        .into_iter()
        .max_by(|one, other| one.1.cmp(&other.1).then_with(|| other.0.cmp(one.0)));
    Ok(most.map_or_else(|| home.join("Projects"), |(parent, _)| parent.into()))
}

pub fn view(store: &Store, logs: &Path, home: &Path) -> Result<View> {
    // before it is read: a plan kept in between must not look like one that never came
    let running = drafting(logs);
    let draft = store.new_project()?;
    let doing = draft
        .as_ref()
        .filter(|draft| running && !draft.log.is_empty())
        .and_then(|draft| activity::lines(&logs.join(FOLDER).join(&draft.log), FOLDER).pop());
    let github = draft.as_ref().is_some_and(|draft| draft.form.github);
    let finishes = newtask::choices_for(github, github);
    let possible = |finish| {
        finishes
            .iter()
            .any(|choice| choice.value == finish && choice.unavailable.is_none())
    };
    let finish = [store.settings()?.finish, Finish::PullRequest]
        .into_iter()
        .find(|&finish| possible(finish))
        .unwrap_or(Finish::KeepBranch);
    Ok(View {
        running,
        doing,
        parent: usual_parent(store, home)?,
        projects: store.projects()?.into_iter().map(|one| one.name).collect(),
        finishes,
        finish,
        draft,
    })
}

/// What you settled on, on the page that shows the plan.
#[derive(Debug, Clone, Deserialize)]
pub struct Chosen {
    pub claude_md: String,
    pub setup: String,
    pub test: String,
    pub tasks: Vec<Planned>,
    pub finish: Finish,
    /// Its tasks run without confirmations, and their commands may reach the internet.
    pub trusted: bool,
}

/// The choices as they are kept, or what is wrong with them.
fn cleaned(mut chosen: Chosen) -> Result<Chosen> {
    chosen.claude_md = chosen.claude_md.trim().to_string();
    ensure!(!chosen.claude_md.is_empty(), "CLAUDE.md is empty");
    ensure!(
        chosen.claude_md.chars().count() <= CLAUDE_MD,
        "CLAUDE.md is at most {CLAUDE_MD} characters"
    );
    chosen.test =
        one_command(Some(chosen.test)).context("give the one command that will run the tests")?;
    if !chosen.setup.trim().is_empty() {
        chosen.setup = one_command(Some(chosen.setup)).context("the setup command is one line")?;
    }
    for (index, task) in chosen.tasks.iter_mut().enumerate() {
        task.done_when.retain(|item| !item.trim().is_empty());
        ensure!(
            !task.title.trim().is_empty()
                && !task.description.trim().is_empty()
                && !task.done_when.is_empty(),
            "task {} needs a title, a description and a \"Done when\"",
            index + 1
        );
    }
    Ok(chosen)
}

/// Makes the project as you settled it: the folder with its first commit, the repository, and
/// the first tasks. Gives its name.
pub fn create(
    store: &Store,
    forge: &dyn Forge,
    login: &dyn Fn() -> Result<String>,
    logs: &Path,
    chosen: Chosen,
) -> Result<String> {
    create_as(store, forge, login, logs, chosen, None)
}

/// `author` is for where git has none set up.
fn create_as(
    store: &Store,
    forge: &dyn Forge,
    login: &dyn Fn() -> Result<String>,
    logs: &Path,
    chosen: Chosen,
    author: Option<(&str, &str)>,
) -> Result<String> {
    // held so that a second press makes nothing
    let _lock = lock(logs)?;
    let draft = draft(store)?;
    ensure!(draft.plan.is_some(), "there is no plan yet");
    let form = draft.form;
    let chosen = cleaned(chosen)?;
    ensure!(
        form.github || !chosen.finish.opens_pr(),
        "pull requests need a repository on GitHub"
    );
    let folder = free_folder(store, &form)?;
    let was_there = folder.exists();

    let made = make(store, forge, login, &form, &chosen, &folder, author);
    if let Err(error) = made {
        // nothing of it was there before, so nothing of the person's is lost
        if was_there {
            let _ = fs::remove_dir_all(folder.join(".git"));
            let _ = fs::remove_file(folder.join("CLAUDE.md"));
            let _ = fs::remove_file(folder.join("README.md"));
        } else {
            let _ = fs::remove_dir_all(&folder);
        }
        return Err(error);
    }

    // the project is there now, whatever becomes of a task
    store.save_new_project(None)?;
    let queue: String = form.name.chars().take(LONGEST_NAME).collect();
    let mut after = None;
    for planned in chosen.tasks {
        let new = NewTask {
            project: form.name.clone(),
            title: planned.title,
            description: planned.description,
            done_when: planned.done_when,
            issue: None,
            note: String::new(),
            copy_of: None,
            from_branch: None,
            finish: Some(chosen.finish),
        };
        let turn = InTurn {
            queue: &queue,
            after,
        };
        let task = newtask::create_queued(store, new, Some(turn))?;
        // "Create project": a trusted project's is on its way already
        if task.state == State::New {
            commands::set_up(store, task.id)?;
        }
        after = Some(task.id);
    }
    Ok(form.name)
}

fn make(
    store: &Store,
    forge: &dyn Forge,
    login: &dyn Fn() -> Result<String>,
    form: &Form,
    chosen: &Chosen,
    folder: &Path,
    author: Option<(&str, &str)>,
) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("could not make {}", folder.display()))?;
    git(folder, &["init", "-q", "-b", "main"])?;
    if let Some((name, email)) = author {
        git(folder, &["config", "user.name", name])?;
        git(folder, &["config", "user.email", email])?;
    }
    for key in ["user.name", "user.email"] {
        git(folder, &["config", key])
            .ok()
            .with_context(|| format!("set git's {key} first: git config --global {key} \"…\""))?;
    }
    fs::write(folder.join("CLAUDE.md"), format!("{}\n", chosen.claude_md))?;
    let readme = format!("# {}\n\n{}\n", form.name, form.idea);
    fs::write(folder.join("README.md"), readme)?;
    git(folder, &["add", "CLAUDE.md", "README.md"])?;
    git(folder, &["commit", "-q", "-m", "Start the project"])?;

    if form.github {
        let repo = forge.create_repo(folder, &form.name)?;
        forge.push(folder, "main").with_context(|| {
            format!(
                "the repository {repo} was made on GitHub but the first push failed: delete it \
                 there, or choose another name"
            )
        })?;
    }
    let new = NewProject {
        repo: folder.into(),
        name: form.name.clone(),
        base: "main".into(),
        checks: Checks::default(),
        finish: Some(chosen.finish),
        dev_branch: None,
        // the first task sets the tests up
        gate: Gate::SetUp,
    };
    let mut project = projects::build(new, login)?;
    project.trusted = chosen.trusted;
    project.agreed = Some(Checks {
        setup: Some(chosen.setup.clone()).filter(|command| !command.is_empty()),
        test: chosen.test.clone(),
        others: Vec::new(),
    });
    projects::add(store, &project)?;
    // there is nothing to read yet: the notes start with what the first task leaves
    store.save_memory(&project.name, &Memory::default())
}

#[cfg(test)]
mod tests;
