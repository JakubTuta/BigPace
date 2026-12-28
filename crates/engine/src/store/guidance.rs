//! What agents are told: the notes about a project, what is suggested for it, and the
//! person's rules and skills.

use anyhow::Result;
use rusqlite::params;

use super::Store;
use crate::memory::{Memory, Suggestion};
use crate::rules::Rule;

impl Store {
    /// The notes kept about a project; none where none were ever begun.
    pub fn memory(&self, project: &str) -> Result<Option<Memory>> {
        self.one("SELECT data FROM memory WHERE project = ?1", [project])
    }

    /// The notes about a project for an agent to be given: none where there is nothing in them.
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

    /// Every suggestion kept about a project, the oldest first, the answered ones too.
    pub fn suggestions(&self, project: &str) -> Result<Vec<Suggestion>> {
        let sql = "SELECT id, data FROM suggestions WHERE project = ?1 ORDER BY id";
        let rows = self.numbered::<Suggestion>(sql, [project])?.into_iter();
        Ok(rows
            .map(|(id, suggestion)| Suggestion { id, ..suggestion })
            .collect())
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

    /// The rules and skills, in the order they were added.
    pub fn rules(&self) -> Result<Vec<Rule>> {
        let sql = "SELECT id, data FROM rules ORDER BY id";
        let rows = self.numbered::<Rule>(sql, [])?.into_iter();
        Ok(rows.map(|(id, rule)| Rule { id, ..rule }).collect())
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
}
