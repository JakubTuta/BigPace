//! Chats about a project: a conversation the person returns to, with an agent that reads the
//! code of the base branch, runs commands and looks things up. It changes nothing that lasts.
//! Work goes into tasks, which it proposes and the person starts.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::activity;
use crate::agent::{AgentEnd, AgentRequest, AgentRunner, Reach};
use crate::billing::{self, Pay, Ran};
use crate::commands;
use crate::git::Repo;
use crate::guidelines;
use crate::models::Role;
use crate::newtask::{self, InTurn, NewTask};
use crate::overview;
use crate::pipeline::literal_pattern;
use crate::process::Cancel;
use crate::prompts;
use crate::queue::LONGEST_NAME;
use crate::rules;
use crate::sandbox::{Profile, Sandbox, task_paths};
use crate::skills;
use crate::state::State;
use crate::store::Store;
use crate::task::{Effort, Model, Project, Task};
use crate::tools;

/// A message may carry an error message or a part of a log with it.
const LONGEST: usize = 20_000;
/// The first line of the first message names the chat.
const TITLE: usize = 80;
/// How many chats keep their folder in the sandbox, and with it the conversation as Claude had
/// it. An older one is told what was said.
const FOLDERS: usize = 5;
/// How much of what was said earlier such a chat is told, from its end.
const RETOLD: usize = 30_000;
const STOPPED: &str = "You stopped it.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chat {
    /// Where the database keeps it.
    #[serde(skip_deserializing)]
    pub id: u64,
    pub project: String,
    pub title: String,
    /// What the next message is answered with.
    pub model: Model,
    pub effort: Effort,
    pub turns: Vec<Turn>,
    /// The conversation Claude keeps in the chat's sandbox folder.
    #[serde(default)]
    pub session: Option<String>,
    /// Whether it has a folder in the sandbox.
    #[serde(default)]
    pub folder: bool,
    /// The commit the project's setup command last ran at, in that folder.
    #[serde(default)]
    pub set_up: Option<String>,
    /// What is being done before the agent can start, to show.
    #[serde(default)]
    pub preparing: Option<String>,
    /// When something was last said.
    pub updated: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "who", rename_all = "snake_case")]
pub enum Turn {
    You {
        text: String,
    },
    Agent {
        /// Markdown.
        answer: String,
        /// Work it proposes.
        #[serde(default)]
        tasks: Vec<Proposal>,
        /// What it searched, asked and read outside the sandbox.
        #[serde(default)]
        looked_up: Vec<String>,
        /// Connected servers it had to do without.
        #[serde(default)]
        unreached: Vec<String>,
    },
    /// No answer came.
    Failed {
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub title: String,
    pub description: String,
    pub done_when: Vec<String>,
    /// The task made of it.
    #[serde(default)]
    pub task: Option<u64>,
}

/// A question of the time before chats, as it was kept.
pub(crate) fn of_question(project: String, data: &str) -> Result<Chat> {
    #[derive(Deserialize)]
    struct Question {
        question: String,
        answer: String,
        #[serde(default)]
        files: Vec<String>,
        commit: String,
        at: u64,
        #[serde(default)]
        looked_up: Vec<String>,
        #[serde(default)]
        unreached: Vec<String>,
    }
    let old: Question = serde_json::from_str(data).context("an old question can't be read")?;
    let commit: String = old.commit.chars().take(7).collect();
    let mut read = format!("\n\nRead at commit `{commit}`.");
    if !old.files.is_empty() {
        read.push_str(&format!(" Rests on {}.", old.files.join(", ")));
    }
    Ok(Chat {
        id: 0,
        project,
        title: title(&old.question),
        model: Model::Opus,
        effort: Effort::Medium,
        turns: vec![
            Turn::You { text: old.question },
            Turn::Agent {
                answer: old.answer + &read,
                tasks: Vec::new(),
                looked_up: old.looked_up,
                unreached: old.unreached,
            },
        ],
        session: None,
        folder: false,
        set_up: None,
        preparing: None,
        updated: old.at,
    })
}

/// A message, and what is to answer it.
#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    /// The chat it goes on; none starts one.
    pub chat: Option<u64>,
    /// The project of a chat that is being started.
    #[serde(default)]
    pub project: String,
    pub model: Model,
    pub effort: Effort,
    pub text: String,
}

/// The right to answer one chat, held until the answer is kept.
pub struct Pending {
    pub id: u64,
    _lock: File,
}

pub(crate) fn folder(id: u64) -> String {
    format!("chat-{id}")
}

fn lock_file(logs: &Path, id: u64) -> PathBuf {
    logs.join(format!("{}.lock", folder(id)))
}

/// The only one at this chat, from this process or any other. The system lets go of the lock if
/// a process dies.
fn lock(logs: &Path, id: u64) -> Result<File> {
    fs::create_dir_all(logs)?;
    let file = File::create(lock_file(logs, id))?;
    // a look at whether it is being answered holds it for a moment
    for _ in 0..10 {
        if file.try_lock().is_ok() {
            return Ok(file);
        }
        thread::sleep(Duration::from_millis(20));
    }
    bail!("this chat is still being answered")
}

/// Whether a chat is being answered now.
fn running(logs: &Path, id: u64) -> bool {
    File::open(lock_file(logs, id)).is_ok_and(|file| file.try_lock().is_err())
}

fn title(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default().trim();
    match line.char_indices().nth(TITLE) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.into(),
    }
}

/// Keeps a message, and takes the chat to answer it.
pub fn begin(store: &Store, logs: &Path, message: Message, now: u64) -> Result<Pending> {
    let text = message.text.trim().to_string();
    ensure!(!text.is_empty(), "write something first");
    ensure!(
        text.chars().count() <= LONGEST,
        "a message is at most {LONGEST} characters"
    );
    let said = Turn::You { text: text.clone() };
    let (id, turn_lock) = match message.chat {
        Some(id) => {
            store.chat(id)?;
            let turn_lock = lock(logs, id)?;
            store.update_chat(id, |chat| {
                chat.turns.push(said);
                chat.model = message.model;
                chat.effort = message.effort;
                chat.updated = now;
                Ok(())
            })?;
            (id, turn_lock)
        }
        None => {
            let project = store.project(&message.project)?;
            let mut chat = Chat {
                id: 0,
                project: project.name,
                title: title(&text),
                model: message.model,
                effort: message.effort,
                turns: vec![said],
                session: None,
                folder: false,
                set_up: None,
                preparing: None,
                updated: now,
            };
            store.add_chat(&mut chat)?;
            (chat.id, lock(logs, chat.id)?)
        }
    };
    Ok(Pending {
        id,
        _lock: turn_lock,
    })
}

/// Has an agent answer what was last said, and keeps the answer, or why there is none.
pub fn answer(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    pending: Pending,
    logs: &Path,
    cancel: &Cancel,
    now: u64,
) -> Result<()> {
    let id = pending.id;
    let turn = match respond(store, sandbox, agent, id, logs, cancel, now) {
        Ok(turn) => turn,
        Err(_) if cancel.is_set() => Turn::Failed {
            why: STOPPED.into(),
        },
        Err(error) => Turn::Failed {
            why: format!("{error:#}"),
        },
    };
    store.update_chat(id, |chat| {
        chat.turns.push(turn);
        chat.preparing = None;
        Ok(())
    })?;
    // the answer is kept: what can't be tidied now is tidied another time
    let _ = prune(store, sandbox, logs);
    Ok(())
}

#[derive(Deserialize)]
struct Answer {
    answer: String,
    tasks: Vec<Proposal>,
}

/// Brings the chat's folder to the newest of the base branch, without what an earlier answer's
/// commands changed. Ignored files stay: what setup installed is among them.
fn refresh(sandbox: &dyn Sandbox, folder: &str, project: &Project) -> Result<()> {
    let base = format!("refs/heads/{}", project.base);
    sandbox.receive(folder, &project.repo, &[(&base, "base")])?;
    sandbox.git(folder, &["reset", "-q", "--hard", "refs/bigpace/base"])?;
    sandbox.git(folder, &["clean", "-qfd"])?;
    Ok(())
}

fn respond(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    id: u64,
    logs: &Path,
    cancel: &Cancel,
    now: u64,
) -> Result<Turn> {
    let chat = store.chat(id)?;
    let project = store.project(&chat.project)?;
    // asked before a folder is made for it
    if let Pay::Wait(until) = billing::pay(store, now)? {
        bail!(
            "the usage limit is reached: try again after {}",
            store.clock(until)?
        );
    }
    let name = folder(id);
    let kept = chat.folder && refresh(sandbox, &name, &project).is_ok();
    if !kept {
        let start = format!("refs/heads/{}", project.base);
        sandbox.create(&name, &project.repo, &start, "chat")?;
        store.update_chat(id, |chat| {
            chat.folder = true;
            chat.session = None;
            chat.set_up = None;
            Ok(())
        })?;
    }
    let repo = Repo {
        sandbox,
        task: name.clone(),
        keep_out: Vec::new(),
    };
    let head = repo
        .head()
        .with_context(|| format!("could not read {}", project.base))?;
    let without = install(store, sandbox, id, &project, &repo, &head)?;
    let role = Role::Chat;
    let project_instructions = guidelines::read(&repo, &head, role)?;
    let own = rules::told(store, &project, Some(rules::Step::Chat))?;
    let memory = store.notes_of(&project.name)?;
    let mut reach = Reach::of(store, &project, role)?;
    reach.skills = skills::read(&repo, &head)?;
    reach
        .skills
        .extend(rules::fitting(store, &project, Some(rules::Step::Chat))?);
    let instructions = prompts::instructions(
        role,
        false,
        project_instructions.as_deref(),
        own.as_deref(),
        memory.as_deref(),
        &reach,
    );
    let log = logs
        .join(&name)
        .join(format!("{:03}.jsonl", chat.turns.len()));
    let mut session = kept.then(|| chat.session.clone()).flatten();
    let made = made(store, &chat)?;
    loop {
        ensure!(!cancel.is_set(), STOPPED);
        let prompt = prompts::chat(
            &messages(&chat.turns),
            session.is_none().then(|| retold(&chat.turns)).as_deref(),
            &made,
            without.as_deref(),
        );
        let mut request = |billing| -> Result<AgentRequest> {
            Ok(AgentRequest {
                task: name.clone(),
                role,
                model: chat.model.name(),
                effort: chat.effort,
                prompt: prompt.clone(),
                instructions: instructions.clone(),
                reach: reach.clone(),
                schema: prompts::schema(role, false),
                log: log.clone(),
                resume: session.clone(),
                billing,
                install: None,
            })
        };
        let mut begun = false;
        let ran = billing::run(store, agent, 0, now, &mut request, &mut |session| {
            begun = true;
            store.update_chat(id, |chat| {
                chat.session = Some(session.into());
                Ok(())
            })?;
            Ok(())
        })?;
        let report = match ran {
            Ran::Done { report, .. } => report,
            Ran::Wait { until, why } => bail!(
                "{}: try again after {}",
                why.as_deref().unwrap_or("the usage limit is reached"),
                store.clock(until)?
            ),
        };
        match report.end {
            AgentEnd::Ok(value) => {
                let answer: Answer =
                    serde_json::from_value(value).context("the answer has the wrong shape")?;
                let (work, ..) = task_paths(&name);
                let ours = |text: &str| from_the_top(text, &work);
                let mut tasks = answer.tasks;
                for proposal in &mut tasks {
                    proposal.task = None;
                    proposal.title = ours(&proposal.title);
                    proposal.description = ours(&proposal.description);
                    proposal.done_when = proposal.done_when.iter().map(|one| ours(one)).collect();
                }
                return Ok(Turn::Agent {
                    answer: ours(answer.answer.trim()),
                    tasks,
                    looked_up: report.looked_up,
                    unreached: report.unreached,
                });
            }
            // the conversation may be gone from the sandbox: it is told what was said instead
            AgentEnd::Failed(_) if session.is_some() && !begun && !cancel.is_set() => {
                session = None;
            }
            AgentEnd::UsageLimit { .. } => bail!("the usage limit is reached"),
            AgentEnd::Blocked(why) | AgentEnd::Failed(why) | AgentEnd::Unpaid(why) => bail!(why),
        }
    }
}

/// An agent may name files by where the chat's folder is. A task's agent works in another.
fn from_the_top(text: &str, work: &str) -> String {
    text.replace(&format!("{work}/"), "")
        .replace(work, "the project's folder")
}

/// Gets the toolchains the project asks for and runs its setup command, for a folder that is
/// new or whose code has moved on. A failure doesn't keep the question from being answered: what
/// comes back tells the agent what it is without.
fn install(
    store: &Store,
    sandbox: &dyn Sandbox,
    id: u64,
    project: &Project,
    repo: &Repo,
    head: &str,
) -> Result<Option<String>> {
    if store.chat(id)?.set_up.as_deref() == Some(head) {
        return Ok(None);
    }
    let preparing = |what: Option<&str>| {
        store.update_chat(id, |chat| {
            chat.preparing = what.map(Into::into);
            Ok(())
        })
    };
    let mut without = None;
    let wanted = tools::wanted(&|file| repo.show(head, file));
    if !wanted.is_empty() {
        preparing(Some(&format!("Getting {}", wanted.join(" "))))?;
        let got = sandbox.tools(&repo.task, &wanted)?;
        if !got.ok {
            without = Some(format!("Couldn't get {}.", wanted.join(" ")));
        }
    }
    if let Some(setup) = &project.checks.setup {
        preparing(Some("Installing dependencies"))?;
        let ran = sandbox.run(&repo.task, Profile::Setup, setup)?;
        // what installing left behind stays from one message to the next
        let left: String = repo
            .untracked()?
            .split_terminator('\0')
            .map(literal_pattern)
            .collect();
        sandbox.exclude(&repo.task, &left)?;
        sandbox.git(&repo.task, &["checkout", "-q", "--", "."])?;
        if !ran.ok {
            let from = ran.output.char_indices().rev().nth(1_500);
            let end = &ran.output[from.map_or(0, |(at, _)| at)..];
            without = Some(format!(
                "The project's setup command, `{setup}`, failed, so dependencies may be \
                 missing. It ended:\n{end}"
            ));
        }
    }
    preparing(None)?;
    store.update_chat(id, |chat| {
        chat.set_up = Some(head.into());
        Ok(())
    })?;
    Ok(without)
}

/// What has been said since the last answer: a message that got none is said again.
fn messages(turns: &[Turn]) -> Vec<&str> {
    let from = turns
        .iter()
        .rposition(|turn| matches!(turn, Turn::Agent { .. }))
        .map_or(0, |last| last + 1);
    turns[from..]
        .iter()
        .filter_map(|turn| match turn {
            Turn::You { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The conversation up to the last answer, for an agent that doesn't have it.
fn retold(turns: &[Turn]) -> String {
    let Some(last) = turns
        .iter()
        .rposition(|turn| matches!(turn, Turn::Agent { .. }))
    else {
        return String::new();
    };
    let mut text = String::new();
    for turn in &turns[..=last] {
        match turn {
            Turn::You { text: said } => text.push_str(&format!("The person: {said}\n\n")),
            Turn::Agent { answer, tasks, .. } => {
                text.push_str(&format!("You: {answer}\n\n"));
                for proposal in tasks {
                    text.push_str(&format!(
                        "You proposed the task \"{}\": {}\n\n",
                        proposal.title, proposal.description
                    ));
                }
            }
            Turn::Failed { .. } => {}
        }
    }
    let over = text.chars().count().saturating_sub(RETOLD);
    let start = text.char_indices().nth(over).map_or(0, |(at, _)| at);
    text.split_off(start)
}

/// A task that was made of one of a chat's proposals.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Made {
    pub id: u64,
    pub title: String,
    pub label: String,
}

/// Those of a chat that are still there.
fn made(store: &Store, chat: &Chat) -> Result<Vec<Made>> {
    let ids: Vec<u64> = chat
        .turns
        .iter()
        .filter_map(|turn| match turn {
            Turn::Agent { tasks, .. } => Some(tasks),
            _ => None,
        })
        .flatten()
        .filter_map(|proposal| proposal.task)
        .collect();
    let tasks = store.tasks()?;
    ids.into_iter()
        .filter_map(|id| tasks.iter().find(|task| task.id == id))
        .map(|task| {
            Ok(Made {
                id: task.id,
                title: task.title.clone(),
                label: overview::label(task, store)?,
            })
        })
        .collect()
}

/// Lets go of the folders of all but the chats last spoken in.
fn prune(store: &Store, sandbox: &dyn Sandbox, logs: &Path) -> Result<()> {
    let old = store
        .chats()?
        .into_iter()
        .filter(|chat| chat.folder)
        .skip(FOLDERS);
    for chat in old {
        // one that is being answered keeps it
        let Ok(_turn) = lock(logs, chat.id) else {
            continue;
        };
        sandbox.remove(&folder(chat.id))?;
        store.update_chat(chat.id, |chat| {
            chat.folder = false;
            chat.session = None;
            Ok(())
        })?;
    }
    Ok(())
}

/// Forgets a chat, with its folder and logs. Tasks made of it stay.
pub fn delete(store: &Store, sandbox: &dyn Sandbox, logs: &Path, id: u64) -> Result<()> {
    let chat = store.chat(id)?;
    let turn = lock(logs, id)?;
    if chat.folder {
        sandbox.remove(&folder(id))?;
    }
    store.delete_chat(id)?;
    drop(turn);
    let _ = fs::remove_dir_all(logs.join(folder(id)));
    let _ = fs::remove_file(lock_file(logs, id));
    Ok(())
}

/// How many chats are being answered now.
pub fn answering(store: &Store, logs: &Path) -> Result<usize> {
    let chats = store.chats()?;
    Ok(chats.iter().filter(|chat| running(logs, chat.id)).count())
}

/// A line of the list of chats.
#[derive(Debug, Serialize)]
pub struct Row {
    pub id: u64,
    pub project: String,
    pub title: String,
    /// How long ago something was last said.
    pub time: String,
    pub running: bool,
    /// How many tasks were made of it.
    pub tasks: usize,
    /// What a new chat starts with, taken from the last one.
    pub model: Model,
    pub effort: Effort,
}

/// Every chat, the one last spoken in first.
pub fn rows(store: &Store, logs: &Path, now: u64) -> Result<Vec<Row>> {
    store
        .chats()?
        .into_iter()
        .map(|chat| {
            Ok(Row {
                tasks: made(store, &chat)?.len(),
                running: running(logs, chat.id),
                time: overview::duration(now.saturating_sub(chat.updated)),
                id: chat.id,
                project: chat.project,
                title: chat.title,
                model: chat.model,
                effort: chat.effort,
            })
        })
        .collect()
}

/// A chat as its page shows it.
#[derive(Debug, Serialize)]
pub struct View {
    #[serde(flatten)]
    pub chat: Chat,
    pub running: bool,
    /// What the agent did last, while it answers.
    pub doing: Option<String>,
    pub made: Vec<Made>,
}

pub fn view(store: &Store, logs: &Path, id: u64) -> Result<View> {
    // before it is read: an answer kept in between must not look like one that never came
    let running = running(logs, id);
    let chat = store.chat(id)?;
    let doing = running
        .then(|| {
            if chat.preparing.is_some() {
                return chat.preparing.clone();
            }
            let name = folder(id);
            let log = logs
                .join(&name)
                .join(format!("{:03}.jsonl", chat.turns.len()));
            activity::lines(&log, &name).pop()
        })
        .flatten();
    Ok(View {
        made: made(store, &chat)?,
        running,
        doing,
        chat,
    })
}

fn proposal(chat: &mut Chat, turn: usize, index: usize) -> Result<&mut Proposal> {
    match chat.turns.get_mut(turn) {
        Some(Turn::Agent { tasks, .. }) => tasks.get_mut(index),
        _ => None,
    }
    .context("there is no such proposed task")
}

/// Notes which task was made of a proposal.
pub fn link(store: &Store, id: u64, turn: usize, index: usize, task: u64) -> Result<()> {
    store.task(task)?;
    store.update_chat(id, |chat| {
        proposal(chat, turn, index)?.task = Some(task);
        Ok(())
    })
}

/// Makes the task of one proposal, in its turn among others where it has one.
fn make(
    store: &Store,
    id: u64,
    turn: usize,
    index: usize,
    in_turn: Option<InTurn>,
) -> Result<Option<Task>> {
    let mut chat = store.chat(id)?;
    let found = proposal(&mut chat, turn, index)?.clone();
    // one that was removed can be made again
    if found.task.is_some_and(|task| store.task(task).is_ok()) {
        return Ok(None);
    }
    let new = NewTask {
        project: chat.project,
        title: found.title,
        description: found.description,
        done_when: found.done_when,
        issue: None,
        note: String::new(),
        copy_of: None,
        from_branch: None,
        finish: None,
    };
    let mut task = newtask::create_queued(store, new, in_turn)?;
    link(store, id, turn, index, task.id)?;
    // "Start": a trusted project's is on its way already, another's is set up for you to check
    if task.state == State::New {
        task = commands::set_up(store, task.id)?;
    }
    Ok(Some(task))
}

/// Makes the task of one proposal, and starts its setup.
pub fn start(store: &Store, id: u64, turn: usize, index: usize) -> Result<Task> {
    make(store, id, turn, index, None)?.context("that task was already made")
}

/// Makes the tasks of an answer's proposals, to be worked on one after the other, each on the
/// work of the one before. Gives how many it made.
pub fn start_all(store: &Store, id: u64, turn: usize) -> Result<usize> {
    let chat = store.chat(id)?;
    let Some(Turn::Agent { tasks, .. }) = chat.turns.get(turn) else {
        bail!("there is no such answer");
    };
    let queue: String = chat.title.chars().take(LONGEST_NAME).collect();
    let mut made = 0;
    let mut after = None;
    for (index, proposal) in tasks.iter().enumerate() {
        let in_turn = InTurn {
            queue: &queue,
            after,
        };
        after = match make(store, id, turn, index, Some(in_turn))? {
            Some(task) => {
                made += 1;
                Some(task.id)
            }
            None => proposal.task,
        };
    }
    ensure!(made > 0, "those tasks were already made");
    Ok(made)
}

#[cfg(test)]
mod tests;
