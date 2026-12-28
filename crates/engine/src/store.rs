//! Projects, tasks and their history in SQLite. Records are stored as JSON.

use std::cell::Cell;
use std::cmp::Reverse;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::agent::Usage;
use crate::billing::Billing;
use crate::chat::{self, Chat};
use crate::claude::PlanReading;
use crate::marks::{self, PartId, TabId};
use crate::memory::{Memory, Suggestion};
use crate::newproject;
use crate::queue::Queue;
use crate::reviews::Draft;
use crate::rules::Rule;
use crate::screen;
use crate::settings::Settings;
use crate::state::Event;
use crate::stats::Run;
use crate::task::{Project, Task};
use crate::worker::now;

pub struct Store {
    db: Connection,
    /// The data folder the database is in; none for one that is in memory.
    folder: Option<PathBuf>,
    /// What is being changed now is the person's own doing.
    by_you: Cell<bool>,
}

/// Now, fine enough to tell a change from a look in the same second.
fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

pub struct Entry {
    pub at: String,
    /// The same moment in Unix seconds.
    pub unix: u64,
    pub text: String,
}

/// Where settings, the database and logs are kept.
pub fn data_folder() -> Result<PathBuf> {
    // An empty variable counts as unset: as a path it would mean "the current folder".
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(folder) = set("BIGPACE_HOME") {
        return Ok(std::path::absolute(folder)?);
    }
    let home = set("USERPROFILE")
        .or_else(|| set("HOME"))
        .context("there is no home folder")?;
    Ok(Path::new(&home).join(".bigpace"))
}

/// The database in the data folder.
pub fn database(folder: &Path) -> PathBuf {
    folder.join("bigpace.db")
}

/// The local date and time, for a log. Empty if it can't be told.
pub fn local_time() -> String {
    Connection::open_in_memory()
        .and_then(|db| db.query_row("SELECT datetime('now', 'localtime')", [], |row| row.get(0)))
        .unwrap_or_default()
}

/// A time of day as `HH:MM`, or an error.
pub fn clock_time(time: &str) -> Result<String> {
    let (hours, minutes) = time.split_once(':').context("give a time as HH:MM")?;
    let number = |text: &str, under: u32| {
        text.parse::<u32>()
            .ok()
            .filter(|&number| number < under && text.len() == 2)
            .context("give a time as HH:MM")
    };
    Ok(format!(
        "{:02}:{:02}",
        number(hours, 24)?,
        number(minutes, 60)?
    ))
}

/// What API credits were spent on, in dollars, as Claude estimates it.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize)]
pub struct Spend {
    pub today: f64,
    pub month: f64,
}

/// A day of the local calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// As `YYYY-MM-DD`.
    pub date: String,
    /// 1 is Monday.
    pub weekday: u32,
    pub month: u32,
    /// Of the month.
    pub day: u32,
}

/// Held by the one process that runs agents.
pub struct Lock {
    _file: File,
}

/// The engine lock, or `None` if another process is already working.
pub fn try_lock(folder: &Path) -> Result<Option<Lock>> {
    std::fs::create_dir_all(folder)?;
    let file = File::create(folder.join("engine.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Lock { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

/// What a person asked of a task that is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Stop,
    Pause,
}

impl Request {
    fn name(self) -> &'static str {
        match self {
            Request::Stop => "stop",
            Request::Pause => "pause",
        }
    }

    pub fn event(self) -> Event {
        match self {
            Request::Stop => Event::Stop,
            Request::Pause => Event::Pause,
        }
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let db = Connection::open(path)?;
        // The worker and the commands write to the same file.
        db.busy_timeout(Duration::from_secs(10))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        let mut store = Self::with(db)?;
        store.folder = path.parent().map(Path::to_path_buf);
        Ok(store)
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    fn with(db: Connection) -> Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects (name TEXT PRIMARY KEY, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS tasks (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS events (
                 task_id INTEGER NOT NULL,
                 at TEXT NOT NULL DEFAULT (datetime('now')),
                 text TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS requests (task_id INTEGER PRIMARY KEY, kind TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS sessions (
                 task_id INTEGER PRIMARY KEY,
                 step TEXT NOT NULL,
                 session TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS runs (task_id INTEGER NOT NULL, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS settings (name TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS queues (name TEXT PRIMARY KEY, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS reviews (project TEXT NOT NULL, number INTEGER NOT NULL,
                 data TEXT NOT NULL, PRIMARY KEY (project, number));
             CREATE TABLE IF NOT EXISTS spend (at INTEGER NOT NULL, usd REAL NOT NULL);
             CREATE TABLE IF NOT EXISTS chats (id INTEGER PRIMARY KEY AUTOINCREMENT,
                 project TEXT NOT NULL, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS memory (project TEXT PRIMARY KEY, data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS rules (id INTEGER PRIMARY KEY AUTOINCREMENT,
                 data TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS suggestions (id INTEGER PRIMARY KEY AUTOINCREMENT,
                 project TEXT NOT NULL, data TEXT NOT NULL);",
        )?;
        let store = Self {
            db,
            folder: None,
            by_you: Cell::new(false),
        };
        store.keep_marks()?;
        store.keep_questions_as_chats()?;
        Ok(store)
    }

    /// The questions asked before there were chats become chats of one answer each.
    fn keep_questions_as_chats(&self) -> Result<()> {
        let old = || -> Result<bool> {
            Ok(self.db.query_row(
                "SELECT COUNT(*) > 0 FROM sqlite_master WHERE name = 'questions'",
                [],
                |row| row.get(0),
            )?)
        };
        if !old()? {
            return Ok(());
        }
        self.alone(|| {
            // another one of the app may have done it while this one waited
            if !old()? {
                return Ok(());
            }
            let mut select = self
                .db
                .prepare("SELECT project, data FROM questions ORDER BY id")?;
            let rows = select.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (project, data) = row?;
                self.add_chat(&mut chat::of_question(project, &data)?)?;
            }
            drop(select);
            self.db.execute_batch("DROP TABLE questions")?;
            Ok(())
        })
    }

    /// Adds what the task page needs to tell new from seen. Tasks from before it count as
    /// seen, or every one of them would look new.
    fn keep_marks(&self) -> Result<()> {
        let kept: bool = self.db.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE name = 'marks'",
            [],
            |row| row.get(0),
        )?;
        if kept {
            return self.see_new_tab(TabId::Setup);
        }
        self.alone(|| {
            self.db.execute_batch(
                "CREATE TABLE IF NOT EXISTS marks (task_id INTEGER NOT NULL, part TEXT NOT NULL,
                     print INTEGER NOT NULL, changed INTEGER NOT NULL,
                     PRIMARY KEY (task_id, part));
                 CREATE TABLE IF NOT EXISTS seen (task_id INTEGER NOT NULL, tab TEXT NOT NULL,
                     at INTEGER NOT NULL, PRIMARY KEY (task_id, tab));",
            )?;
            for task in self.tasks()? {
                for (part, print) in marks::prints(&task) {
                    self.mark(task.id, part.name(), print, task.since * 1000)?;
                }
                self.saw_all(task.id)?;
            }
            Ok(())
        })
    }

    /// A tab added since the marks began: what tasks already have in it counts as looked at.
    fn see_new_tab(&self, tab: TabId) -> Result<()> {
        let known: bool = self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM seen WHERE tab = ?1)",
            [tab.name()],
            |row| row.get(0),
        )?;
        if known {
            return Ok(());
        }
        self.alone(|| {
            for task in self.tasks()? {
                // what a part of it is made of may have changed along with the tab
                let parts = marks::prints(&task).into_iter();
                for (part, print) in parts.filter(|(part, _)| part.tells() == Some(tab)) {
                    let before = self.marked(task.id, part)?;
                    let changed = before.map_or(task.since * 1000, |(_, changed)| changed);
                    self.mark(task.id, part.name(), print, changed)?;
                }
                self.see(task.id, tab)?;
            }
            Ok(())
        })
    }

    fn mark(&self, task: u64, part: &str, print: u64, changed: u64) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO marks (task_id, part, print, changed) VALUES (?1, ?2, ?3, ?4)",
            params![task as i64, part, print as i64, changed as i64],
        )?;
        Ok(())
    }

    /// Notes which parts of the task a save has changed. What the person changed themself is
    /// no news to them, and keeps the time it had.
    fn note_changes(&self, task: &Task) -> Result<()> {
        let at = millis();
        for (part, print) in marks::prints(task) {
            let before = self.marked(task.id, part)?;
            if before.is_some_and(|(held, _)| held == print) {
                continue;
            }
            let changed = match self.by_you.get() {
                true => before.map_or(0, |(_, changed)| changed),
                false => at,
            };
            self.mark(task.id, part.name(), print, changed)?;
        }
        Ok(())
    }

    fn marked(&self, task: u64, part: PartId) -> Result<Option<(u64, u64)>> {
        let found = self
            .db
            .query_row(
                "SELECT print, changed FROM marks WHERE task_id = ?1 AND part = ?2",
                params![task as i64, part.name()],
                |row| Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64)),
            )
            .optional()?;
        Ok(found)
    }

    /// Runs what the person asked for, so that what it changes isn't shown to them as new.
    pub fn by_you<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let before = self.by_you.replace(true);
        let done = work();
        self.by_you.set(before);
        done
    }

    /// When a part last changed, in milliseconds, or none if it never has.
    pub fn changed_at(&self, task: u64, part: PartId) -> Result<Option<u64>> {
        Ok(self
            .marked(task, part)?
            .map(|(_, changed)| changed)
            .filter(|changed| *changed > 0))
    }

    /// The person has looked at a tab of the task.
    pub fn see(&self, task: u64, tab: TabId) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO seen (task_id, tab, at) VALUES (?1, ?2, ?3)",
            params![task as i64, tab.name(), millis() as i64],
        )?;
        Ok(())
    }

    fn saw_all(&self, task: u64) -> Result<()> {
        marks::TABS.iter().try_for_each(|tab| self.see(task, *tab))
    }

    pub fn seen_at(&self, task: u64, tab: TabId) -> Result<u64> {
        let at = self
            .db
            .query_row(
                "SELECT at FROM seen WHERE task_id = ?1 AND tab = ?2",
                params![task as i64, tab.name()],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        Ok(at.unwrap_or(0) as u64)
    }

    pub fn save_project(&self, project: &Project) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO projects (name, data) VALUES (?1, ?2)",
            params![project.name, serde_json::to_string(project)?],
        )?;
        Ok(())
    }

    pub fn project(&self, name: &str) -> Result<Project> {
        let data: String = self
            .db
            .query_row("SELECT data FROM projects WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .optional()?
            .with_context(|| format!("there is no project called {name}"))?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut query = self.db.prepare("SELECT data FROM projects ORDER BY name")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|data| Ok(serde_json::from_str(&data?)?)).collect()
    }

    pub fn save_queue(&self, queue: &Queue) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO queues (name, data) VALUES (?1, ?2)",
            params![queue.name, serde_json::to_string(queue)?],
        )?;
        Ok(())
    }

    pub fn queue(&self, name: &str) -> Result<Option<Queue>> {
        let data: Option<String> = self
            .db
            .query_row("SELECT data FROM queues WHERE name = ?1", [name], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(data.map(|data| serde_json::from_str(&data)).transpose()?)
    }

    pub fn queues(&self) -> Result<Vec<Queue>> {
        let mut query = self.db.prepare("SELECT data FROM queues ORDER BY name")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|data| Ok(serde_json::from_str(&data?)?)).collect()
    }

    pub fn delete_project(&self, name: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM projects WHERE name = ?1", [name])?;
        self.db
            .execute("DELETE FROM reviews WHERE project = ?1", [name])?;
        self.db
            .execute("DELETE FROM chats WHERE project = ?1", [name])?;
        self.db
            .execute("DELETE FROM memory WHERE project = ?1", [name])?;
        self.db
            .execute("DELETE FROM suggestions WHERE project = ?1", [name])?;
        Ok(())
    }

    /// Every suggestion kept about a project, the oldest first, the answered ones too.
    pub fn suggestions(&self, project: &str) -> Result<Vec<Suggestion>> {
        let mut statement = self
            .db
            .prepare("SELECT id, data FROM suggestions WHERE project = ?1 ORDER BY id")?;
        let rows = statement.query_map([project], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (id, data) = row?;
            let mut suggestion: Suggestion = serde_json::from_str(&data)?;
            suggestion.id = id as u64;
            Ok(suggestion)
        })
        .collect()
    }

    /// Saves it, and gives a new one its number.
    pub fn save_suggestion(&self, project: &str, suggestion: &mut Suggestion) -> Result<()> {
        let data = serde_json::to_string(suggestion)?;
        if suggestion.id == 0 {
            self.db.execute(
                "INSERT INTO suggestions (project, data) VALUES (?1, ?2)",
                params![project, data],
            )?;
            suggestion.id = self.db.last_insert_rowid() as u64;
        } else {
            self.db.execute(
                "UPDATE suggestions SET data = ?2 WHERE id = ?1",
                params![suggestion.id as i64, data],
            )?;
        }
        Ok(())
    }

    pub fn delete_suggestion(&self, id: u64) -> Result<()> {
        self.db
            .execute("DELETE FROM suggestions WHERE id = ?1", [id as i64])?;
        Ok(())
    }

    /// The notes kept about a project; none where none were ever begun.
    pub fn memory(&self, project: &str) -> Result<Option<Memory>> {
        let data: Option<String> = self
            .db
            .query_row(
                "SELECT data FROM memory WHERE project = ?1",
                [project],
                |row| row.get(0),
            )
            .optional()?;
        Ok(data.map(|data| serde_json::from_str(&data)).transpose()?)
    }

    /// Those notes, for an agent to be given: none where there is nothing in them.
    /// The rules and skills, in the order they were added.
    pub fn rules(&self) -> Result<Vec<Rule>> {
        let mut statement = self.db.prepare("SELECT id, data FROM rules ORDER BY id")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (id, data) = row?;
            let mut rule: Rule = serde_json::from_str(&data)?;
            rule.id = id as u64;
            Ok(rule)
        })
        .collect()
    }

    /// Saves a rule, giving a new one its number.
    pub fn save_rule(&self, rule: &mut Rule) -> Result<()> {
        let data = serde_json::to_string(rule)?;
        if rule.id == 0 {
            self.db
                .execute("INSERT INTO rules (data) VALUES (?1)", params![data])?;
            rule.id = self.db.last_insert_rowid() as u64;
        } else {
            let changed = self.db.execute(
                "UPDATE rules SET data = ?2 WHERE id = ?1",
                params![rule.id as i64, data],
            )?;
            anyhow::ensure!(changed == 1, "it has been removed since");
        }
        Ok(())
    }

    pub fn delete_rule(&self, id: u64) -> Result<()> {
        self.db
            .execute("DELETE FROM rules WHERE id = ?1", params![id as i64])?;
        Ok(())
    }

    pub fn notes_of(&self, project: &str) -> Result<Option<String>> {
        let memory = self.memory(project)?.unwrap_or_default();
        Ok((!memory.text.is_empty()).then_some(memory.text))
    }

    pub fn save_memory(&self, project: &str, memory: &Memory) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO memory (project, data) VALUES (?1, ?2)",
            params![project, serde_json::to_string(memory)?],
        )?;
        Ok(())
    }

    /// Keeps a new chat, and gives it its number.
    pub fn add_chat(&self, chat: &mut Chat) -> Result<()> {
        self.db.execute(
            "INSERT INTO chats (project, data) VALUES (?1, ?2)",
            params![chat.project, serde_json::to_string(chat)?],
        )?;
        chat.id = self.db.last_insert_rowid() as u64;
        Ok(())
    }

    pub fn chat(&self, id: u64) -> Result<Chat> {
        let data: String = self
            .db
            .query_row("SELECT data FROM chats WHERE id = ?1", [id as i64], |row| {
                row.get(0)
            })
            .optional()?
            .with_context(|| format!("there is no chat {id}"))?;
        let mut chat: Chat = serde_json::from_str(&data)?;
        chat.id = id;
        Ok(chat)
    }

    /// Every chat, the one last spoken in first.
    pub fn chats(&self) -> Result<Vec<Chat>> {
        let mut select = self.db.prepare("SELECT id, data FROM chats")?;
        let rows = select.query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut chats = Vec::new();
        for row in rows {
            let (id, data) = row?;
            let mut chat: Chat = serde_json::from_str(&data)?;
            chat.id = id as u64;
            chats.push(chat);
        }
        chats.sort_by_key(|chat| Reverse((chat.updated, chat.id)));
        Ok(chats)
    }

    pub fn update_chat(&self, id: u64, change: impl FnOnce(&mut Chat) -> Result<()>) -> Result<()> {
        self.alone(|| {
            let mut chat = self.chat(id)?;
            change(&mut chat)?;
            self.db.execute(
                "UPDATE chats SET data = ?2 WHERE id = ?1",
                params![id as i64, serde_json::to_string(&chat)?],
            )?;
            Ok(())
        })
    }

    pub fn delete_chat(&self, id: u64) -> Result<()> {
        let gone = self
            .db
            .execute("DELETE FROM chats WHERE id = ?1", [id as i64])?;
        anyhow::ensure!(gone == 1, "there is no chat {id}");
        Ok(())
    }

    pub fn save_review(&self, draft: &Draft) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO reviews (project, number, data) VALUES (?1, ?2, ?3)",
            params![
                draft.project,
                draft.number as i64,
                serde_json::to_string(draft)?
            ],
        )?;
        Ok(())
    }

    /// The review drafted for a pull request, if there is one.
    pub fn review(&self, project: &str, number: u64) -> Result<Option<Draft>> {
        let data: Option<String> = self
            .db
            .query_row(
                "SELECT data FROM reviews WHERE project = ?1 AND number = ?2",
                params![project, number as i64],
                |row| row.get(0),
            )
            .optional()?;
        data.map(|data| Ok(serde_json::from_str(&data)?))
            .transpose()
    }

    /// Runs `work` while no other process can write.
    fn alone<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let transaction = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let out = work()?;
        transaction.commit()?;
        Ok(out)
    }

    /// Stores a new task. `build` gets the id the task will have.
    pub fn add_task(&self, build: impl FnOnce(u64) -> Task) -> Result<Task> {
        self.alone(|| {
            // AUTOINCREMENT remembers removed tasks, so their ids and branch names aren't
            // reused.
            let last: Option<i64> = self
                .db
                .query_row(
                    "SELECT seq FROM sqlite_sequence WHERE name = 'tasks'",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            let mut task = build(last.unwrap_or(0) as u64 + 1);
            task.since = now();
            self.db.execute(
                "INSERT INTO tasks (id, data) VALUES (?1, ?2)",
                params![task.id as i64, serde_json::to_string(&task)?],
            )?;
            // what there is to begin with is what the person just wrote
            self.note_changes(&task)?;
            self.saw_all(task.id)?;
            Ok(task)
        })
    }

    /// Reads, changes and saves a task in one go. For changes made while the task may be
    /// touched by another process.
    pub fn update_task(
        &self,
        id: u64,
        change: impl FnOnce(&mut Task) -> Result<()>,
    ) -> Result<Task> {
        self.alone(|| {
            let mut task = self.task(id)?;
            change(&mut task)?;
            self.save_task(&task)?;
            Ok(task)
        })
    }

    pub fn save_task(&self, task: &Task) -> Result<()> {
        // here, so that no change of state can forget to note when it happened
        let mut saved = task.clone();
        saved.since = match self.task(task.id) {
            Ok(before) if before.state == task.state => before.since,
            _ => now(),
        };
        self.db.execute(
            "UPDATE tasks SET data = ?2 WHERE id = ?1",
            params![task.id as i64, serde_json::to_string(&saved)?],
        )?;
        self.note_changes(&saved)
    }

    pub fn task(&self, id: u64) -> Result<Task> {
        let data: String = self
            .db
            .query_row("SELECT data FROM tasks WHERE id = ?1", [id as i64], |row| {
                row.get(0)
            })
            .optional()?
            .with_context(|| format!("there is no task {id}"))?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn tasks(&self) -> Result<Vec<Task>> {
        let mut query = self.db.prepare("SELECT data FROM tasks ORDER BY id")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        rows.map(|data| Ok(serde_json::from_str(&data?)?)).collect()
    }

    pub fn delete_task(&self, id: u64) -> Result<()> {
        for table in ["events", "requests", "sessions", "runs", "marks", "seen"] {
            self.db.execute(
                &format!("DELETE FROM {table} WHERE task_id = ?1"),
                [id as i64],
            )?;
        }
        self.db
            .execute("DELETE FROM tasks WHERE id = ?1", [id as i64])?;
        if let Some(data) = self.folder() {
            screen::forget(data, &format!("t-{id}"));
        }
        Ok(())
    }

    pub fn set_request(&self, task: u64, request: Request) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO requests (task_id, kind) VALUES (?1, ?2)",
            params![task as i64, request.name()],
        )?;
        Ok(())
    }

    pub fn request(&self, task: u64) -> Result<Option<Request>> {
        let kind: Option<String> = self
            .db
            .query_row(
                "SELECT kind FROM requests WHERE task_id = ?1",
                [task as i64],
                |row| row.get(0),
            )
            .optional()?;
        Ok(kind.map(|kind| match kind.as_str() {
            "pause" => Request::Pause,
            _ => Request::Stop,
        }))
    }

    /// The request for a task, removing it.
    pub fn take_request(&self, task: u64) -> Result<Option<Request>> {
        let request = self.request(task)?;
        if request.is_some() {
            self.db
                .execute("DELETE FROM requests WHERE task_id = ?1", [task as i64])?;
        }
        Ok(request)
    }

    /// Tasks that have a request waiting.
    pub fn requested(&self) -> Result<Vec<u64>> {
        let mut query = self.db.prepare("SELECT task_id FROM requests")?;
        let rows = query.query_map([], |row| row.get::<_, i64>(0))?;
        rows.map(|id| Ok(id? as u64)).collect()
    }

    /// The session of the agent that was working on `step` of the task, if it was cut off.
    pub fn session(&self, task: u64, step: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT session FROM sessions WHERE task_id = ?1 AND step = ?2",
                params![task as i64, step],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_session(&self, task: u64, step: &str, session: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO sessions (task_id, step, session) VALUES (?1, ?2, ?3)",
            params![task as i64, step, session],
        )?;
        Ok(())
    }

    pub fn clear_session(&self, task: u64) -> Result<()> {
        self.db
            .execute("DELETE FROM sessions WHERE task_id = ?1", [task as i64])?;
        Ok(())
    }

    /// The app's settings; the defaults until something is changed.
    pub fn settings(&self) -> Result<Settings> {
        let data: Option<String> = self
            .db
            .query_row("SELECT value FROM settings WHERE name = 'app'", [], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(match data {
            Some(data) => serde_json::from_str(&data)?,
            None => Settings::default(),
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES ('app', ?1)",
            [serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    /// The new project being made, if there is one.
    pub fn new_project(&self) -> Result<Option<newproject::Draft>> {
        let data: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = 'new_project'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(data.map(|data| serde_json::from_str(&data)).transpose()?)
    }

    pub fn save_new_project(&self, draft: Option<&newproject::Draft>) -> Result<()> {
        match draft {
            Some(draft) => self.db.execute(
                "INSERT OR REPLACE INTO settings (name, value) VALUES ('new_project', ?1)",
                [serde_json::to_string(draft)?],
            )?,
            None => self
                .db
                .execute("DELETE FROM settings WHERE name = 'new_project'", [])?,
        };
        Ok(())
    }

    /// First-run setup is shown until it is finished. Somebody with a project is past it.
    pub fn setup_needed(&self) -> Result<bool> {
        let finished: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = 'set_up'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(finished.is_none() && self.projects()?.is_empty())
    }

    pub fn finish_setup(&self) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES ('set_up', 'yes')",
            [],
        )?;
        Ok(())
    }

    /// Until when no agent should be started, in Unix seconds. The limit is account-wide.
    pub fn limit_until(&self) -> Result<u64> {
        let value: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = 'limit_until'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    pub fn set_limit_until(&self, until: u64) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES ('limit_until', ?1)",
            [until.to_string()],
        )?;
        Ok(())
    }

    /// Until when the plan is waited for because API credits could not pay, in Unix seconds.
    pub fn credits_refused_until(&self) -> Result<u64> {
        let value: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = 'credits_refused_until'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    pub fn set_credits_refused_until(&self, until: u64) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES ('credits_refused_until', ?1)",
            [until.to_string()],
        )?;
        Ok(())
    }

    /// What runs on API credits cost today and this month, by local time. It is kept apart from
    /// the runs, which go when their task is deleted.
    pub fn spent(&self, now: u64) -> Result<Spend> {
        Ok(self.db.query_row(
            "SELECT total(usd) FILTER (WHERE date(at, 'unixepoch', 'localtime')
                                          = date(?1, 'unixepoch', 'localtime')),
                    total(usd)
             FROM spend
             WHERE strftime('%Y-%m', at, 'unixepoch', 'localtime')
                 = strftime('%Y-%m', ?1, 'unixepoch', 'localtime')",
            [now as i64],
            |row| {
                Ok(Spend {
                    today: row.get(0)?,
                    month: row.get(1)?,
                })
            },
        )?)
    }

    /// A moment as `YYYY-MM-DD HH:MM`, local time.
    pub fn date_and_time(&self, unix: u64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT strftime('%Y-%m-%d %H:%M', ?1, 'unixepoch', 'localtime')",
            [unix as i64],
            |row| row.get(0),
        )?)
    }

    /// A Unix time as local hours and minutes.
    pub fn clock(&self, unix: u64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT strftime('%H:%M', ?1, 'unixepoch', 'localtime')",
            [unix as i64],
            |row| row.get(0),
        )?)
    }

    /// A Unix time as it is said: hours and minutes, with the day if it isn't today.
    pub fn when(&self, unix: u64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT CASE date(?1, 'unixepoch', 'localtime')
                 WHEN date('now', 'localtime') THEN ''
                 WHEN date('now', 'localtime', '+1 day') THEN 'tomorrow '
                 ELSE strftime('%d.%m ', ?1, 'unixepoch', 'localtime')
             END || strftime('%H:%M', ?1, 'unixepoch', 'localtime')",
            [unix as i64],
            |row| row.get(0),
        )?)
    }

    /// The next moment the clock shows `time`, given as `HH:MM`: today, or else tomorrow.
    pub fn next_time(&self, time: &str, now: u64) -> Result<u64> {
        let time = clock_time(time)?;
        for day in ["+0 day", "+1 day"] {
            let unix: i64 = self.db.query_row(
                "SELECT CAST(strftime('%s', date(?3, 'unixepoch', 'localtime', ?2) || ' ' || ?1,
                                      'utc') AS INTEGER)",
                params![time, day, now as i64],
                |row| row.get(0),
            )?;
            if unix as u64 > now {
                return Ok(unix as u64);
            }
        }
        anyhow::bail!("that time can't be worked out")
    }

    /// The local day `back` days before the one `unix` falls on.
    pub fn day(&self, unix: u64, back: u32) -> Result<Day> {
        let date: String = self.db.query_row(
            "SELECT date(?1, 'unixepoch', 'localtime', ?2)",
            params![unix as i64, format!("-{back} days")],
            |row| row.get(0),
        )?;
        self.on_date(&date)
    }

    pub fn on_date(&self, date: &str) -> Result<Day> {
        Ok(self.db.query_row(
            "SELECT date(?1), CAST(strftime('%u', ?1) AS INTEGER),
                    CAST(strftime('%m', ?1) AS INTEGER), CAST(strftime('%d', ?1) AS INTEGER)",
            [date],
            |row| {
                Ok(Day {
                    date: row.get(0)?,
                    weekday: row.get(1)?,
                    month: row.get(2)?,
                    day: row.get(3)?,
                })
            },
        )?)
    }

    /// The same day a month earlier, or that month's last day if it is shorter.
    pub fn month_before(&self, date: &str) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT date(?1, '-1 month', 'floor')", [date], |row| {
                row.get(0)
            })?)
    }

    /// The moment a local date and time of day stand for, in Unix seconds.
    pub fn moment(&self, date: &str, time: &str) -> Result<u64> {
        let unix: i64 = self.db.query_row(
            "SELECT CAST(strftime('%s', ?1 || ' ' || ?2, 'utc') AS INTEGER)",
            [date, time],
            |row| row.get(0),
        )?;
        Ok(unix.max(0) as u64)
    }

    /// A Unix time the way GitHub takes it.
    pub fn utc(&self, unix: u64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1, 'unixepoch')",
            [unix as i64],
            |row| row.get(0),
        )?)
    }

    /// Up to when the automatic notes of a kind have been dealt with.
    pub fn note_mark(&self, kind: &str) -> Result<u64> {
        let value: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = ?1",
                [format!("note_{kind}")],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    pub fn set_note_mark(&self, kind: &str, at: u64) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES (?1, ?2)",
            params![format!("note_{kind}"), at.to_string()],
        )?;
        Ok(())
    }

    pub fn log(&self, task: u64, text: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO events (task_id, text) VALUES (?1, ?2)",
            params![task as i64, text],
        )?;
        Ok(())
    }

    pub fn save_run(&self, task: u64, run: &Run) -> Result<()> {
        self.db.execute(
            "INSERT INTO runs (task_id, data) VALUES (?1, ?2)",
            params![task as i64, serde_json::to_string(run)?],
        )?;
        if let (Billing::Credits, Some(spent)) = (run.billing, run.spent) {
            self.db.execute(
                "INSERT INTO spend (at, usd) VALUES (?1, ?2)",
                params![run.at as i64, spent.cost_usd],
            )?;
        }
        Ok(())
    }

    /// The task's agent runs, oldest first.
    pub fn runs(&self, task: u64) -> Result<Vec<Run>> {
        let mut query = self
            .db
            .prepare("SELECT data FROM runs WHERE task_id = ?1 ORDER BY rowid")?;
        let rows = query.query_map([task as i64], |row| row.get::<_, String>(0))?;
        rows.map(|data| Ok(serde_json::from_str(&data?)?)).collect()
    }

    /// When the task's history last grew (Unix seconds).
    pub fn last_event(&self, task: u64) -> Result<u64> {
        let at: Option<i64> = self.db.query_row(
            "SELECT CAST(strftime('%s', max(at)) AS INTEGER) FROM events WHERE task_id = ?1",
            [task as i64],
            |row| row.get(0),
        )?;
        Ok(at.unwrap_or(0) as u64)
    }

    /// Keeps what claude.ai said the limits were at `at`.
    pub fn save_plan_reading(&self, reading: &PlanReading, at: u64) -> Result<()> {
        let resets_at: Option<i64> =
            self.db
                .query_row("SELECT unixepoch(?1)", [&reading.five_hour_resets], |row| {
                    row.get(0)
                })?;
        let usage = Usage {
            five_hour_start: reading.five_hour,
            five_hour: reading.five_hour,
            seven_day: reading.seven_day,
            resets_at: resets_at.unwrap_or(0).max(0) as u64,
        };
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES ('usage', ?1)",
            [serde_json::to_string(&(usage, at))?],
        )?;
        Ok(())
    }

    /// The last reading of the plan's limits, and when it was taken: what claude.ai said, or
    /// what an agent run reported since.
    pub fn last_usage(&self) -> Result<Option<(Usage, u64)>> {
        let asked: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = 'usage'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let asked: Option<(Usage, u64)> = asked.and_then(|data| serde_json::from_str(&data).ok());
        let ran = self.last_run_usage()?;
        Ok(match (asked, ran) {
            (Some(asked), Some(ran)) if ran.1 > asked.1 => Some(ran),
            (asked, ran) => asked.or(ran),
        })
    }

    fn last_run_usage(&self) -> Result<Option<(Usage, u64)>> {
        let mut query = self
            .db
            .prepare("SELECT data FROM runs ORDER BY rowid DESC LIMIT 20")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        for data in rows {
            let run: Run = serde_json::from_str(&data?)?;
            if let Some(usage) = run.usage {
                return Ok(Some((usage, run.at)));
            }
        }
        Ok(None)
    }

    /// When a worker last said it was there (Unix seconds).
    pub fn worker_seen(&self) -> Result<u64> {
        let value: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = 'worker_seen'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
    }

    pub fn set_worker_seen(&self, at: u64) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES ('worker_seen', ?1)",
            [at.to_string()],
        )?;
        Ok(())
    }

    /// The tasks the worker is on, listed only while it has no room for another.
    pub fn busy(&self) -> Result<Vec<u64>> {
        let value: Option<String> = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = 'busy'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default())
    }

    pub fn set_busy(&self, tasks: &[u64]) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES ('busy', ?1)",
            [serde_json::to_string(tasks)?],
        )?;
        Ok(())
    }

    /// The task's history, oldest first, in local time.
    pub fn history(&self, task: u64) -> Result<Vec<Entry>> {
        let mut query = self.db.prepare(
            "SELECT datetime(at, 'localtime'), text, CAST(strftime('%s', at) AS INTEGER)
             FROM events WHERE task_id = ?1 ORDER BY rowid",
        )?;
        let rows = query.query_map([task as i64], |row| {
            Ok(Entry {
                at: row.get(0)?,
                text: row.get(1)?,
                unix: row.get::<_, i64>(2)? as u64,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Size;

    #[test]
    fn a_removed_tasks_id_is_not_used_again() {
        let store = Store::with(Connection::open_in_memory().unwrap()).unwrap();
        let task = |id| Task::new(id, "p".into(), "t".into(), vec![], Size::Small);
        assert_eq!(store.add_task(task).unwrap().id, 1);
        store.delete_task(1).unwrap();
        assert_eq!(store.add_task(task).unwrap().id, 2);
    }

    #[test]
    fn setup_is_for_a_new_install_only() {
        let store = Store::with(Connection::open_in_memory().unwrap()).unwrap();
        assert!(store.setup_needed().unwrap());
        store.finish_setup().unwrap();
        assert!(!store.setup_needed().unwrap());

        // added from the command line, before the app was ever opened
        let store = Store::with(Connection::open_in_memory().unwrap()).unwrap();
        let project = Project {
            ..Project::example("p")
        };
        store.save_project(&project).unwrap();
        assert!(!store.setup_needed().unwrap());
    }
}
