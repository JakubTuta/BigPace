//! Chats about a project.

use std::cmp::Reverse;

use anyhow::{Context, Result};
use rusqlite::params;

use super::Store;
use crate::chat::{self, Chat};

impl Store {
    /// The questions asked before there were chats become chats of one answer each.
    pub(super) fn keep_questions_as_chats(&self) -> Result<()> {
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
        let chat: Chat = self
            .one("SELECT data FROM chats WHERE id = ?1", [id as i64])?
            .with_context(|| format!("there is no chat {id}"))?;
        Ok(Chat { id, ..chat })
    }

    /// Every chat, the one last spoken in first.
    pub fn chats(&self) -> Result<Vec<Chat>> {
        let rows = self.numbered::<Chat>("SELECT id, data FROM chats", [])?;
        let mut chats: Vec<Chat> = rows
            .into_iter()
            .map(|(id, chat)| Chat { id, ..chat })
            .collect();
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
}
