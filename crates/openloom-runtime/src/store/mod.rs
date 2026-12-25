pub mod chat;
pub mod engines;
pub mod models;
pub mod settings;
pub mod studio;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use openloom_core::AppError;
use rusqlite::Connection;
use serde_json::json;

use crate::hardware::current_timestamp_ms;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "0001_init", include_str!("migrations/0001_init.sql")),
    (
        2,
        "0002_chat_projects",
        include_str!("migrations/0002_chat_projects.sql"),
    ),
    (
        3,
        "0003_studio",
        include_str!("migrations/0003_studio.sql"),
    ),
];

/// Resolves `%LOCALAPPDATA%\OpenLoom\openloom.db` on Windows.
pub fn resolve_db_path() -> PathBuf {
    resolve_app_data_dir().join("openloom.db")
}

/// Resolves `%LOCALAPPDATA%\OpenLoom\models` on Windows.
pub fn resolve_managed_models_dir() -> PathBuf {
    resolve_app_data_dir().join("models")
}

/// Resolves `%LOCALAPPDATA%\OpenLoom\studio` on Windows.
pub fn resolve_default_studio_root() -> PathBuf {
    resolve_app_data_dir().join("studio")
}

fn resolve_app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app_data).join("OpenLoom");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("openloom");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(".local").join("share").join("openloom");
        }
    }
    std::env::temp_dir().join("openloom")
}

/// Thread-safe SQLite store (WAL mode, foreign keys ON, numbered migrations).
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)
            .map_err(|e| AppError::Database(format!("Failed opening SQLite DB: {e}")))?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.configure_pragmas(true)?;
        store.migrate()?;
        store.seed_defaults()?;
        Ok(store)
    }

    pub fn open_in_memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory()
            .map_err(|e| AppError::Database(format!("Failed opening in-memory SQLite DB: {e}")))?;
        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.configure_pragmas(false)?;
        store.migrate()?;
        store.seed_defaults()?;
        Ok(store)
    }

    pub(crate) fn with_conn<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let guard = self
            .conn
            .lock()
            .map_err(|_| AppError::Database("SQLite mutex poisoned".to_string()))?;
        f(&guard)
    }

    pub(crate) fn with_conn_mut<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| AppError::Database("SQLite mutex poisoned".to_string()))?;
        f(&mut guard)
    }

    fn configure_pragmas(&self, enable_wal: bool) -> Result<(), AppError> {
        self.with_conn(|conn| {
            let mut sql = String::from("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;");
            if enable_wal {
                sql = format!("PRAGMA journal_mode = WAL; {sql}");
            }
            conn.execute_batch(&sql)
                .map_err(|e| AppError::Database(format!("Failed setting SQLite PRAGMAs: {e}")))
        })
    }

    /// Runs numbered migrations idempotently via `schema_migrations`.
    pub fn migrate(&self) -> Result<(), AppError> {
        self.with_conn_mut(|conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    version    INTEGER PRIMARY KEY,
                    name       TEXT NOT NULL,
                    applied_at INTEGER NOT NULL
                );",
            )
            .map_err(|e| AppError::Database(format!("Failed creating schema_migrations: {e}")))?;

            for &(version, name, sql) in MIGRATIONS {
                let exists: i64 = conn
                    .query_row(
                        "SELECT COUNT(1) FROM schema_migrations WHERE version = ?1",
                        [version],
                        |row| row.get(0),
                    )
                    .map_err(|e| AppError::Database(e.to_string()))?;
                if exists > 0 {
                    continue;
                }

                let tx = conn
                    .transaction()
                    .map_err(|e| AppError::Database(e.to_string()))?;
                tx.execute_batch(sql)
                    .map_err(|e| AppError::Database(format!("Migration {name} failed: {e}")))?;
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                    rusqlite::params![version, name, current_timestamp_ms()],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
                tx.commit()
                    .map_err(|e| AppError::Database(e.to_string()))?;
            }
            Ok(())
        })
    }

    fn seed_defaults(&self) -> Result<(), AppError> {
        let managed_dir = resolve_managed_models_dir().to_string_lossy().into_owned();
        let studio_root = resolve_default_studio_root().to_string_lossy().into_owned();
        let now = current_timestamp_ms();
        let defaults = [
            ("language", json!("system")),
            ("theme", json!("system")),
            ("default_mirror", json!("huggingface")),
            ("download_concurrency", json!(8)),
            ("gateway_port", json!(11435)),
            ("gateway_api_key", json!(null)),
            ("gateway_auto_load", json!(true)),
            ("idle_unload_minutes", json!(10)),
            ("minimize_to_tray", json!(false)),
            ("managed_models_dir", json!(managed_dir)),
            ("studio_root", json!(studio_root)),
            ("studio_auto_unload_llm", json!(true)),
            ("studio_default_feather_px", json!(16)),
        ];

        self.with_conn(|conn| {
            for (key, value) in &defaults {
                let value_json = serde_json::to_string(value)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
                conn.execute(
                    "INSERT OR IGNORE INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)",
                    rusqlite::params![key, value_json, now],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_is_idempotent_and_enables_wal_on_file_db() {
        let dir = std::env::temp_dir().join(format!("openloom_db_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let db_path = dir.join("openloom.db");

        let s1 = Store::open(&db_path).expect("initial open should succeed");
        s1.migrate().expect("repeat migrate should be idempotent");
        drop(s1);

        let s2 = Store::open(&db_path).expect("reopen should succeed");
        let mode: String = s2
            .with_conn(|c| {
                c.query_row("PRAGMA journal_mode;", [], |r| r.get(0))
                    .map_err(|e| AppError::Database(e.to_string()))
            })
            .unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");

        let mig_count: i64 = s2
            .with_conn(|c| {
                c.query_row("SELECT COUNT(*) FROM schema_migrations;", [], |r| r.get(0))
                    .map_err(|e| AppError::Database(e.to_string()))
            })
            .unwrap();
        assert_eq!(mig_count, 3);

        drop(s2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_crud_roundtrip_in_memory() {
        use openloom_core::gguf::parse_gguf_reader;
        use openloom_core::{
            BackendKind, ChatMetrics, DirectorySourceType, EngineKind, EngineRecord, MessageRole,
            ModelSourceType, ScannedModel,
        };
        use std::io::Cursor;

        let store = Store::open_in_memory().unwrap();

        // Settings
        assert_eq!(
            store.get_setting("gateway_port").unwrap(),
            Some(json!(11435))
        );
        store.set_setting("theme", &json!("dark")).unwrap();
        assert_eq!(store.get_setting("theme").unwrap(), Some(json!("dark")));
        let all = store.get_all_settings().unwrap();
        assert!(all.contains_key("managed_models_dir"));

        // Model directory & models
        let dir_rec = store
            .add_model_directory("C:/fake/models", DirectorySourceType::Custom, true)
            .unwrap();
        assert_eq!(store.list_model_directories().unwrap().len(), 1);

        let mut gguf = Vec::new();
        gguf.extend_from_slice(b"GGUF");
        gguf.extend_from_slice(&3u32.to_le_bytes());
        gguf.extend_from_slice(&0u64.to_le_bytes());
        gguf.extend_from_slice(&1u64.to_le_bytes());
        gguf.extend_from_slice(&(20u64).to_le_bytes());
        gguf.extend_from_slice(b"general.architecture");
        gguf.extend_from_slice(&8u32.to_le_bytes());
        gguf.extend_from_slice(&(5u64).to_le_bytes());
        gguf.extend_from_slice(b"qwen3");
        let meta = parse_gguf_reader(&mut Cursor::new(&gguf), "C:/fake/models/q.gguf", 5_000_000_000, 1).unwrap();
        let scanned = vec![ScannedModel {
            id: "m1".to_string(),
            display_name: "Qwen3-8B".to_string(),
            path: "C:/fake/models/q.gguf".to_string(),
            source_type: ModelSourceType::Custom,
            directory_id: Some(dir_rec.id.clone()),
            metadata: meta,
        }];
        store.upsert_scanned_models(&scanned).unwrap();
        assert_eq!(store.list_models().unwrap().len(), 1);
        store.touch_model_used("m1").unwrap();
        assert!(store.get_model("m1").unwrap().last_used_at.is_some());

        // Engines
        let eng = EngineRecord {
            id: "llama.cpp:b13638:vulkan".to_string(),
            kind: EngineKind::LlamaCpp,
            version: "b13638".to_string(),
            backend: BackendKind::Vulkan,
            binary_path: "C:/engines/llama-server.exe".to_string(),
            sha256: Some("abc".to_string()),
            is_active: true,
            installed_at_ms: 1000,
        };
        store.upsert_engine(&eng).unwrap();
        assert_eq!(
            store.get_active_engine().unwrap().unwrap().id,
            "llama.cpp:b13638:vulkan"
        );

        // Projects & Conversations & messages with telemetry metrics
        let proj = store
            .create_project("Work", Some("Be concise and technical."))
            .unwrap();
        assert_eq!(store.list_projects().unwrap().len(), 1);
        let proj_updated = store
            .update_project(&proj.id, Some("Engineering"), None)
            .unwrap();
        assert_eq!(proj_updated.name, "Engineering");
        assert_eq!(
            proj_updated.system_prompt.as_deref(),
            Some("Be concise and technical.")
        );

        let conv = store
            .create_conversation(Some("Hello"), Some("m1"), None, None)
            .unwrap();
        assert!(conv.project_id.is_none());
        let moved = store
            .move_conversation_to_project(&conv.id, Some(&proj.id))
            .unwrap();
        assert_eq!(moved.project_id.as_deref(), Some(proj.id.as_str()));

        // Deleting project preserves conversations (ON DELETE SET NULL)
        store.delete_project(&proj.id).unwrap();
        assert!(store.list_projects().unwrap().is_empty());
        assert!(store.get_conversation(&conv.id).unwrap().project_id.is_none());
        let user_msg = store
            .insert_message(&conv.id, MessageRole::User, "Hi!", None, Some("m1"), None)
            .unwrap();
        assert_eq!(user_msg.role, MessageRole::User);

        let metrics = ChatMetrics {
            ttft_ms: 210,
            duration_ms: 1850,
            prompt_tokens: 18,
            completion_tokens: 64,
            prompt_tokens_per_sec: Some(920.5),
            tokens_per_sec: 39.2,
            peak_vram_mb: Some(6120),
            peak_ram_mb: Some(14200),
        };
        let asst_msg = store
            .insert_message(
                &conv.id,
                MessageRole::Assistant,
                "Hello there!",
                Some("brief reasoning"),
                Some("m1"),
                Some(&metrics),
            )
            .unwrap();
        assert_eq!(asst_msg.thinking_content.as_deref(), Some("brief reasoning"));

        let msgs = store.get_messages(&conv.id).unwrap();
        assert_eq!(msgs.len(), 2);
        let saved_metrics = msgs[1].metrics.as_ref().unwrap();
        assert_eq!(saved_metrics.ttft_ms, 210);
        assert_eq!(saved_metrics.duration_ms, 1850);
        assert_eq!(saved_metrics.prompt_tokens, 18);
        assert_eq!(saved_metrics.completion_tokens, 64);
        assert!((saved_metrics.tokens_per_sec - 39.2).abs() < 0.01);
        assert_eq!(saved_metrics.peak_vram_mb, Some(6120));
        assert_eq!(saved_metrics.peak_ram_mb, Some(14200));

        // Removing directory does not delete models row (ON DELETE SET NULL)
        store.remove_model_directory(&dir_rec.id).unwrap();
        assert!(store.list_model_directories().unwrap().is_empty());
        assert!(store.get_model("m1").unwrap().directory_id.is_none());

        // Delete conversation cascades messages
        store.delete_conversation(&conv.id).unwrap();
        assert!(store.get_messages(&conv.id).unwrap().is_empty());
    }
}
