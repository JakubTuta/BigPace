//! Projects, tasks and their history in SQLite. Records are stored as JSON.

mod chats;
mod guidance;
mod marks;
mod projects;
mod settings;
mod tasks;
mod time;

use std::cell::Cell;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Params, Transaction, TransactionBehavior};
use serde::de::DeserializeOwned;

pub use settings::Spend;
pub use tasks::{Entry, Request};
pub use time::{Day, clock_time, local_time};

pub struct Store {
    db: Connection,
    /// The data folder the database is in; none for one that is in memory.
    folder: Option<PathBuf>,
    /// What is being changed now is the person's own doing.
    by_you: Cell<bool>,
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

/// The folder of agent runs' logs, and of `app.log`, in the data folder.
pub fn logs(folder: &Path) -> PathBuf {
    folder.join("logs")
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

    /// Runs `work` while no other process can write.
    fn alone<T>(&self, work: impl FnOnce() -> Result<T>) -> Result<T> {
        let transaction = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let out = work()?;
        transaction.commit()?;
        Ok(out)
    }

    /// The record a query finds, if it finds one. Records are stored as JSON.
    fn one<T: DeserializeOwned>(&self, sql: &str, with: impl Params) -> Result<Option<T>> {
        let data: Option<String> = self.db.query_row(sql, with, |row| row.get(0)).optional()?;
        Ok(data.map(|data| serde_json::from_str(&data)).transpose()?)
    }

    /// Every record a query finds, in its order.
    fn all<T: DeserializeOwned>(&self, sql: &str, with: impl Params) -> Result<Vec<T>> {
        let mut query = self.db.prepare(sql)?;
        let rows = query.query_map(with, |row| row.get::<_, String>(0))?;
        rows.map(|data| Ok(serde_json::from_str(&data?)?)).collect()
    }

    /// The same for records whose number is the row's, selected as `id, data`.
    fn numbered<T: DeserializeOwned>(&self, sql: &str, with: impl Params) -> Result<Vec<(u64, T)>> {
        let mut query = self.db.prepare(sql)?;
        let rows = query.query_map(with, |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.map(|row| {
            let (id, data) = row?;
            Ok((id as u64, serde_json::from_str(&data)?))
        })
        .collect()
    }

    /// What the `settings` table keeps under `name`: the app's settings, and the other things
    /// there is one of.
    fn value(&self, name: &str) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row(
                "SELECT value FROM settings WHERE name = ?1",
                [name],
                |row| row.get(0),
            )
            .optional()?)
    }

    fn set_value(&self, name: &str, value: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO settings (name, value) VALUES (?1, ?2)",
            [name, value],
        )?;
        Ok(())
    }

    /// A number kept under `name`; 0 if none is.
    fn number(&self, name: &str) -> Result<u64> {
        let value = self.value(name)?;
        Ok(value.and_then(|v| v.parse().ok()).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::{Project, Size, Task};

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
