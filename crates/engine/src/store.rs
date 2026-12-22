//! Projects, tasks and their history in SQLite. Records are stored as JSON.

use std::fs::File;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use rusqlite::{Connection, OptionalExtension, params};

use crate::task::{Project, Task};

pub struct Store {
    db: Connection,
}

pub struct Entry {
    pub at: String,
    pub text: String,
}

/// Held while the engine works, so the command line and the app can't run at the same time.
pub struct Lock {
    _file: File,
}

pub fn lock(folder: &Path) -> Result<Lock> {
    std::fs::create_dir_all(folder)?;
    let file = File::create(folder.join("engine.lock"))?;
    file.try_lock()
        .map_err(|_| anyhow!("Dev Agent is already working in another window"))?;
    Ok(Lock { _file: file })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Self::with(Connection::open(path)?)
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
                 text TEXT NOT NULL);",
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

    /// Stores a new task. `build` gets the id the task will have.
    pub fn add_task(&self, build: impl FnOnce(u64) -> Task) -> Result<Task> {
        // AUTOINCREMENT remembers removed tasks, so their ids and branch names aren't reused.
        let last: Option<i64> = self
            .db
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name = 'tasks'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        let next = last.unwrap_or(0) as u64 + 1;
        let task = build(next);
        self.db.execute(
            "INSERT INTO tasks (id, data) VALUES (?1, ?2)",
            params![task.id as i64, serde_json::to_string(&task)?],
        )?;
        Ok(task)
    }

    pub fn save_task(&self, task: &Task) -> Result<()> {
        self.db.execute(
            "UPDATE tasks SET data = ?2 WHERE id = ?1",
            params![task.id as i64, serde_json::to_string(task)?],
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
        self.db
            .execute("DELETE FROM tasks WHERE id = ?1", [id as i64])?;
        self.db
            .execute("DELETE FROM events WHERE task_id = ?1", [id as i64])?;
        Ok(())
    }

    pub fn log(&self, task: u64, text: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO events (task_id, text) VALUES (?1, ?2)",
            params![task as i64, text],
        )?;
        Ok(())
    }

    /// The task's history, oldest first, in local time.
    pub fn history(&self, task: u64) -> Result<Vec<Entry>> {
        let mut query = self.db.prepare(
            "SELECT datetime(at, 'localtime'), text FROM events WHERE task_id = ?1 ORDER BY rowid",
        )?;
        let rows = query.query_map([task as i64], |row| {
            Ok(Entry {
                at: row.get(0)?,
                text: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::State;
    use crate::task::Size;

    #[test]
    fn a_removed_tasks_id_is_not_used_again() {
        let store = Store::with(Connection::open_in_memory().unwrap()).unwrap();
        let task = |id| Task {
            id,
            project: "p".into(),
            title: "t".into(),
            description: String::new(),
            done_when: vec![],
            size: Size::Small,
            plan_first: true,
            max_rounds: 3,
            state: State::New,
            branch: String::new(),
            base_commit: None,
            tests_commit: None,
            plan: None,
            feedback: None,
            review: None,
            check_report: None,
            warnings: vec![],
        };
        assert_eq!(store.add_task(task).unwrap().id, 1);
        store.delete_task(1).unwrap();
        assert_eq!(store.add_task(task).unwrap().id, 2);
    }
}
