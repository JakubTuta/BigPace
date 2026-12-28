//! What on a task's page is new to the person, and what they have looked at.

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use super::Store;
use crate::marks::{self, PartId, TabId};
use crate::task::Task;

/// Now, fine enough to tell a change from a look in the same second.
fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

impl Store {
    /// Adds what the task page needs to tell new from seen. Tasks from before it count as
    /// seen, or every one of them would look new.
    pub(super) fn keep_marks(&self) -> Result<()> {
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

    pub(super) fn mark(&self, task: u64, part: &str, print: u64, changed: u64) -> Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO marks (task_id, part, print, changed) VALUES (?1, ?2, ?3, ?4)",
            params![task as i64, part, print as i64, changed as i64],
        )?;
        Ok(())
    }

    /// Notes which parts of the task a save has changed. What the person changed themself is
    /// no news to them, and keeps the time it had.
    pub(super) fn note_changes(&self, task: &Task) -> Result<()> {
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

    pub(super) fn saw_all(&self, task: u64) -> Result<()> {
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
}
