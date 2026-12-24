use openloom_core::{AppError, ChatMetrics, Conversation, MessageRecord, MessageRole, Project};
use rusqlite::OptionalExtension;
use uuid::Uuid;

use crate::hardware::current_timestamp_ms;
use crate::store::Store;

fn parse_role(s: &str) -> MessageRole {
    match s {
        "system" => MessageRole::System,
        "assistant" => MessageRole::Assistant,
        _ => MessageRole::User,
    }
}

impl Store {
    pub fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, name, system_prompt, created_at, updated_at
                     FROM projects ORDER BY updated_at DESC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], map_project_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn get_project(&self, id: &str) -> Result<Project, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, name, system_prompt, created_at, updated_at
                 FROM projects WHERE id = ?1",
                [id],
                map_project_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))?
            .ok_or_else(|| AppError::NotFound(format!("Project not found: {id}")))
        })
    }

    pub fn create_project(
        &self,
        name: &str,
        system_prompt: Option<&str>,
    ) -> Result<Project, AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidArgument(
                "Project name cannot be empty".to_string(),
            ));
        }
        let id = Uuid::new_v4().to_string();
        let now = current_timestamp_ms();
        let clean_prompt = system_prompt
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let project = Project {
            id: id.clone(),
            name: trimmed.to_string(),
            system_prompt: clean_prompt.clone(),
            created_at: now,
            updated_at: now,
        };
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO projects (id, name, system_prompt, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![id, trimmed, clean_prompt, now, now],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(project)
        })
    }

    pub fn update_project(
        &self,
        id: &str,
        name: Option<&str>,
        system_prompt: Option<Option<&str>>,
    ) -> Result<Project, AppError> {
        let existing = self.get_project(id)?;
        let next_name = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.name)
            .to_string();
        let next_prompt = match system_prompt {
            Some(v) => v.map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
            None => existing.system_prompt,
        };
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE projects SET name = ?1, system_prompt = ?2, updated_at = ?3 WHERE id = ?4",
                rusqlite::params![next_name, next_prompt, now, id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_project(id)
    }

    pub fn delete_project(&self, id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM projects WHERE id = ?1", [id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn move_conversation_to_project(
        &self,
        conversation_id: &str,
        project_id: Option<&str>,
    ) -> Result<Conversation, AppError> {
        if let Some(pid) = project_id {
            let _ = self.get_project(pid)?;
        }
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            let changed = conn
                .execute(
                    "UPDATE conversations SET project_id = ?1, updated_at = ?2 WHERE id = ?3",
                    rusqlite::params![project_id, now, conversation_id],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            if changed == 0 {
                return Err(AppError::NotFound(format!(
                    "Conversation not found: {conversation_id}"
                )));
            }
            Ok(())
        })?;
        self.get_conversation(conversation_id)
    }

    pub fn list_conversations(&self) -> Result<Vec<Conversation>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, project_id, title, model_id, system_prompt, created_at, updated_at
                     FROM conversations ORDER BY updated_at DESC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], map_conversation_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn create_conversation(
        &self,
        title: Option<&str>,
        model_id: Option<&str>,
        system_prompt: Option<&str>,
        project_id: Option<&str>,
    ) -> Result<Conversation, AppError> {
        if let Some(pid) = project_id {
            let _ = self.get_project(pid)?;
        }
        let id = Uuid::new_v4().to_string();
        let now = current_timestamp_ms();
        let title_str = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("New Chat")
            .to_string();
        let conv = Conversation {
            id: id.clone(),
            project_id: project_id.map(str::to_string),
            title: title_str.clone(),
            model_id: model_id.map(str::to_string),
            system_prompt: system_prompt.map(str::to_string),
            created_at: now,
            updated_at: now,
        };

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO conversations (id, project_id, title, model_id, system_prompt, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![id, project_id, title_str, model_id, system_prompt, now, now],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(conv)
        })
    }

    pub fn get_conversation(&self, id: &str) -> Result<Conversation, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, project_id, title, model_id, system_prompt, created_at, updated_at
                 FROM conversations WHERE id = ?1",
                [id],
                map_conversation_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))?
            .ok_or_else(|| AppError::NotFound(format!("Conversation not found: {id}")))
        })
    }

    pub fn delete_conversation(&self, id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM conversations WHERE id = ?1", [id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn update_conversation(
        &self,
        id: &str,
        title: Option<&str>,
        system_prompt: Option<Option<&str>>,
    ) -> Result<Conversation, AppError> {
        let existing = self.get_conversation(id)?;
        let next_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&existing.title)
            .to_string();
        let next_system_prompt = match system_prompt {
            Some(v) => v.map(str::to_string),
            None => existing.system_prompt,
        };
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE conversations SET title = ?1, system_prompt = ?2, updated_at = ?3 WHERE id = ?4",
                rusqlite::params![next_title, next_system_prompt, now, id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_conversation(id)
    }

    pub fn delete_message(&self, message_id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM messages WHERE id = ?1", [message_id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    /// Removes the trailing assistant message (if present) and returns the preceding
    /// user message content so the caller can regenerate cleanly without duplicating it.
    pub fn pop_last_turn_for_regenerate(
        &self,
        conversation_id: &str,
    ) -> Result<Option<String>, AppError> {
        let msgs = self.get_messages(conversation_id)?;
        let Some(last) = msgs.last() else {
            return Ok(None);
        };
        let (remove_ids, prompt) = if last.role == MessageRole::Assistant {
            let prev_user = msgs
                .iter()
                .rev()
                .skip(1)
                .find(|m| m.role == MessageRole::User);
            match prev_user {
                Some(u) => (vec![last.id.clone(), u.id.clone()], u.content.clone()),
                None => return Ok(None),
            }
        } else if last.role == MessageRole::User {
            (vec![last.id.clone()], last.content.clone())
        } else {
            return Ok(None);
        };

        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            for id in remove_ids {
                tx.execute("DELETE FROM messages WHERE id = ?1", [id])
                    .map_err(|e| AppError::Database(e.to_string()))?;
            }
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })?;
        Ok(Some(prompt))
    }

    pub fn get_messages(&self, conversation_id: &str) -> Result<Vec<MessageRecord>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, conversation_id, role, content, thinking_content, model_id,
                            ttft_ms, duration_ms, prompt_tokens, completion_tokens,
                            tokens_per_sec, peak_vram_mb, peak_ram_mb, created_at
                     FROM messages
                     WHERE conversation_id = ?1
                     ORDER BY created_at ASC, rowid ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([conversation_id], map_message_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn insert_message(
        &self,
        conversation_id: &str,
        role: MessageRole,
        content: &str,
        thinking_content: Option<&str>,
        model_id: Option<&str>,
        metrics: Option<&ChatMetrics>,
    ) -> Result<MessageRecord, AppError> {
        let id = Uuid::new_v4().to_string();
        let now = current_timestamp_ms();
        let rec = MessageRecord {
            id: id.clone(),
            conversation_id: conversation_id.to_string(),
            role,
            content: content.to_string(),
            thinking_content: thinking_content.map(str::to_string),
            model_id: model_id.map(str::to_string),
            metrics: metrics.cloned(),
            created_at: now,
        };

        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            tx.execute(
                "INSERT INTO messages (
                    id, conversation_id, role, content, thinking_content, model_id,
                    ttft_ms, duration_ms, prompt_tokens, completion_tokens,
                    tokens_per_sec, peak_vram_mb, peak_ram_mb, created_at
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                rusqlite::params![
                    id,
                    conversation_id,
                    role.as_str(),
                    content,
                    thinking_content,
                    model_id,
                    metrics.map(|m| m.ttft_ms as i64),
                    metrics.map(|m| m.duration_ms as i64),
                    metrics.map(|m| m.prompt_tokens as i64),
                    metrics.map(|m| m.completion_tokens as i64),
                    metrics.map(|m| m.tokens_per_sec),
                    metrics.and_then(|m| m.peak_vram_mb.map(|v| v as i64)),
                    metrics.and_then(|m| m.peak_ram_mb.map(|v| v as i64)),
                    now,
                ],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;

            tx.execute(
                "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
                rusqlite::params![now, conversation_id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(rec)
        })
    }
}

fn map_project_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        system_prompt: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

fn map_conversation_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Conversation> {
    Ok(Conversation {
        id: row.get(0)?,
        project_id: row.get(1)?,
        title: row.get(2)?,
        model_id: row.get(3)?,
        system_prompt: row.get(4)?,
        created_at: row.get(5)?,
        updated_at: row.get(6)?,
    })
}

fn map_message_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MessageRecord> {
    let role_str: String = row.get(2)?;
    let ttft_ms: Option<i64> = row.get(6)?;
    let duration_ms: Option<i64> = row.get(7)?;
    let prompt_tokens: Option<i64> = row.get(8)?;
    let completion_tokens: Option<i64> = row.get(9)?;
    let tokens_per_sec: Option<f64> = row.get(10)?;
    let peak_vram_mb: Option<i64> = row.get(11)?;
    let peak_ram_mb: Option<i64> = row.get(12)?;

    let metrics = match (ttft_ms, duration_ms, prompt_tokens, completion_tokens, tokens_per_sec) {
        (Some(ttft), Some(dur), Some(pt), Some(ct), Some(tps)) => Some(ChatMetrics {
            ttft_ms: ttft.max(0) as u64,
            duration_ms: dur.max(0) as u64,
            prompt_tokens: pt.max(0) as u32,
            completion_tokens: ct.max(0) as u32,
            prompt_tokens_per_sec: None,
            tokens_per_sec: tps,
            peak_vram_mb: peak_vram_mb.map(|v| v.max(0) as u32),
            peak_ram_mb: peak_ram_mb.map(|v| v.max(0) as u32),
        }),
        _ => None,
    };

    Ok(MessageRecord {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        role: parse_role(&role_str),
        content: row.get(3)?,
        thinking_content: row.get(4)?,
        model_id: row.get(5)?,
        metrics,
        created_at: row.get(13)?,
    })
}
