//! Projects, their queues, and the drafts of reviews of their pull requests.

use anyhow::{Context, Result};
use rusqlite::params;

use super::Store;
use crate::queue::Queue;
use crate::reviews::Draft;
use crate::task::Project;

impl Store {
    pub fn save_project(&self, project: &Project) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO projects (name, data) VALUES (?1, ?2)",
            params![project.name, serde_json::to_string(project)?],
        )?;
        Ok(())
    }

    pub fn project(&self, name: &str) -> Result<Project> {
        self.one("SELECT data FROM projects WHERE name = ?1", [name])?
            .with_context(|| format!("there is no project called {name}"))
    }

    pub fn projects(&self) -> Result<Vec<Project>> {
        self.all("SELECT data FROM projects ORDER BY name", [])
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

    pub fn save_queue(&self, queue: &Queue) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO queues (name, data) VALUES (?1, ?2)",
            params![queue.name, serde_json::to_string(queue)?],
        )?;
        Ok(())
    }

    pub fn queue(&self, name: &str) -> Result<Option<Queue>> {
        self.one("SELECT data FROM queues WHERE name = ?1", [name])
    }

    pub fn queues(&self) -> Result<Vec<Queue>> {
        self.all("SELECT data FROM queues ORDER BY name", [])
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
        self.one(
            "SELECT data FROM reviews WHERE project = ?1 AND number = ?2",
            params![project, number as i64],
        )
    }
}
