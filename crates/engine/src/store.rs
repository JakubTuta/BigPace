//! Projects, tasks and their history in SQLite. Records are stored as JSON.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::agent::Usage;
use crate::claude::PlanReading;
use crate::queue::Queue;
use crate::settings::Settings;
use crate::state::Event;
use crate::stats::Run;
use crate::task::{Project, Task};
use crate::worker::now;

pub struct Store {
    db: Connection,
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
        Self::with(db)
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
             CREATE TABLE IF NOT EXISTS queues (name TEXT PRIMARY KEY, data TEXT NOT NULL);",
        )?;
        Ok(Self { db })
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
        Ok(())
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
        Ok(())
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
        for table in ["events", "requests", "sessions", "runs"] {
            self.db.execute(
                &format!("DELETE FROM {table} WHERE task_id = ?1"),
                [id as i64],
            )?;
        }
        self.db
            .execute("DELETE FROM tasks WHERE id = ?1", [id as i64])?;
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
        let (hours, minutes) = time.split_once(':').context("give a time as HH:MM")?;
        let number = |text: &str, under: u32| {
            text.parse::<u32>()
                .ok()
                .filter(|&number| number < under && text.len() == 2)
                .context("give a time as HH:MM")
        };
        let time = format!("{:02}:{:02}", number(hours, 24)?, number(minutes, 60)?);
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
    use crate::task::{Checks, Size};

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
            name: "p".into(),
            repo: "p".into(),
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
            gate: Default::default(),
            risky_paths: Vec::new(),
        };
        store.save_project(&project).unwrap();
        assert!(!store.setup_needed().unwrap());
    }
}
