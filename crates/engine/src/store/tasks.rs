//! Tasks and what is kept beside them: history, agent runs, sessions and requests.

use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, params};

use super::Store;
use crate::billing::Billing;
use crate::screen;
use crate::state::Event;
use crate::stats::Run;
use crate::task::Task;
use crate::worker::now;

pub struct Entry {
    pub at: String,
    /// The same moment in Unix seconds.
    pub unix: u64,
    pub text: String,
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
        self.one("SELECT data FROM tasks WHERE id = ?1", [id as i64])?
            .with_context(|| format!("there is no task {id}"))
    }

    pub fn tasks(&self) -> Result<Vec<Task>> {
        self.all("SELECT data FROM tasks ORDER BY id", [])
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

    /// When the task's history last grew (Unix seconds).
    pub fn last_event(&self, task: u64) -> Result<u64> {
        let at: Option<i64> = self.db.query_row(
            "SELECT CAST(strftime('%s', max(at)) AS INTEGER) FROM events WHERE task_id = ?1",
            [task as i64],
            |row| row.get(0),
        )?;
        Ok(at.unwrap_or(0) as u64)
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
        let sql = "SELECT data FROM runs WHERE task_id = ?1 ORDER BY rowid";
        self.all(sql, [task as i64])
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
}
