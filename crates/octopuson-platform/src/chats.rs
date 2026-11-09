//! Chats with the assistant: a project's conversations, each kept whole as JSON (its messages
//! and, while the user approves a call, the paused turn). Chats stay in the copy they were made
//! in: they do not sync.

use duckdb::{OptionalExt, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{PlatformStore, PlatformStoreError};

/// Chats a project keeps; the oldest go first.
pub const MAX_CHATS: usize = 50;

/// Longest chat title.
const MAX_TITLE: usize = 80;

/// A chat as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatSummary {
    /// Chat id.
    pub id: i64,
    /// The project it belongs to.
    pub project_id: i64,
    /// Its title: the first question.
    pub title: String,
    /// It waits for the user to approve a call.
    pub waiting: bool,
    /// RFC 3339.
    pub updated_at: String,
}

/// A whole chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatRow {
    /// Chat id.
    pub id: i64,
    /// The project it belongs to.
    pub project_id: i64,
    /// Its title.
    pub title: String,
    /// Its messages, as the program writes them.
    pub messages: Value,
    /// The turn waiting for the user's approval.
    pub pending: Option<Value>,
    /// RFC 3339.
    pub created_at: String,
    /// RFC 3339.
    pub updated_at: String,
}

/// A title of at most 80 characters on one line.
fn title_of(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MAX_TITLE {
        return line;
    }
    let mut title: String = line.chars().take(MAX_TITLE - 1).collect();
    title.push('…');
    title
}

fn json_text(value: &Value) -> Result<String, PlatformStoreError> {
    serde_json::to_string(value).map_err(|error| PlatformStoreError::Invalid(error.to_string()))
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

impl PlatformStore {
    /// A project's chats, the latest first.
    ///
    /// # Errors
    /// Database errors.
    pub fn chats(&self, project_id: i64) -> Result<Vec<ChatSummary>, PlatformStoreError> {
        let mut statement = self.connection.prepare(
            "SELECT id, project_id, title, pending IS NOT NULL, updated_at FROM chats
             WHERE project_id = ? ORDER BY updated_at DESC, id DESC",
        )?;
        let rows = statement.query_map(params![project_id], |row| {
            Ok(ChatSummary {
                id: row.get(0)?,
                project_id: row.get(1)?,
                title: row.get(2)?,
                waiting: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// One chat.
    ///
    /// # Errors
    /// [`PlatformStoreError::NotFound`] or database errors.
    pub fn chat(&self, id: i64) -> Result<ChatRow, PlatformStoreError> {
        self.connection
            .query_row(
                "SELECT id, project_id, title, messages, pending, created_at, updated_at FROM chats WHERE id = ?",
                params![id],
                |row| {
                    let messages: String = row.get(3)?;
                    let pending: Option<String> = row.get(4)?;
                    Ok(ChatRow {
                        id: row.get(0)?,
                        project_id: row.get(1)?,
                        title: row.get(2)?,
                        messages: json_of(&messages),
                        pending: pending.as_deref().map(json_of),
                        created_at: row.get(5)?,
                        updated_at: row.get(6)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| PlatformStoreError::NotFound(format!("chat {id}")))
    }

    /// Starts a chat titled after its first question; a project keeps its 50 latest chats.
    ///
    /// # Errors
    /// [`PlatformStoreError::NotFound`] for an unknown project; database errors.
    pub fn create_chat(
        &self,
        project_id: i64,
        question: &str,
        now: &str,
    ) -> Result<i64, PlatformStoreError> {
        self.project(project_id)?;
        let id: i64 = self.connection.query_row(
            "INSERT INTO chats (project_id, title, messages, created_at, updated_at)
             VALUES (?, ?, '[]', ?, ?) RETURNING id",
            params![project_id, title_of(question), now, now],
            |row| row.get(0),
        )?;
        self.connection.execute(
            "DELETE FROM chats WHERE project_id = ? AND id NOT IN (
                SELECT id FROM chats WHERE project_id = ? ORDER BY updated_at DESC, id DESC LIMIT ?)",
            params![
                project_id,
                project_id,
                i64::try_from(MAX_CHATS).unwrap_or(i64::MAX)
            ],
        )?;
        Ok(id)
    }

    /// Keeps a chat's messages and its paused turn (`None` once nothing waits).
    ///
    /// # Errors
    /// [`PlatformStoreError::NotFound`] or database errors.
    pub fn save_chat(
        &self,
        id: i64,
        messages: &Value,
        pending: Option<&Value>,
        now: &str,
    ) -> Result<(), PlatformStoreError> {
        let pending = pending.map(json_text).transpose()?;
        let changed = self.connection.execute(
            "UPDATE chats SET messages = ?, pending = ?, updated_at = ? WHERE id = ?",
            params![json_text(messages)?, pending, now, id],
        )?;
        if changed == 0 {
            return Err(PlatformStoreError::NotFound(format!("chat {id}")));
        }
        Ok(())
    }

    /// Removes a chat.
    ///
    /// # Errors
    /// [`PlatformStoreError::NotFound`] or database errors.
    pub fn delete_chat(&self, id: i64) -> Result<(), PlatformStoreError> {
        if self
            .connection
            .execute("DELETE FROM chats WHERE id = ?", params![id])?
            == 0
        {
            return Err(PlatformStoreError::NotFound(format!("chat {id}")));
        }
        Ok(())
    }

    pub(crate) fn delete_chat_data(&self, project_id: i64) -> Result<(), PlatformStoreError> {
        self.connection.execute(
            "DELETE FROM chats WHERE project_id = ?",
            params![project_id],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::title_of;

    #[test]
    fn a_title_is_one_short_line() {
        assert_eq!(
            title_of("  Bu hafta\n ne  değişti? "),
            "Bu hafta ne değişti?"
        );
        let long = "kelime ".repeat(30);
        let title = title_of(&long);
        assert_eq!(title.chars().count(), 80);
        assert!(title.ends_with('…'));
    }
}
