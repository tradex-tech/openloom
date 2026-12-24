use openloom_core::quant::classify_quant_tier;
use openloom_core::{
    AppError, DirectorySourceType, GgufMetadata, ModelDirectory, ModelRecord, ModelSourceType,
    ScannedModel,
};
use rusqlite::OptionalExtension;
use uuid::Uuid;

use crate::hardware::current_timestamp_ms;
use crate::store::Store;

fn parse_dir_source(s: &str) -> DirectorySourceType {
    match s {
        "ollama" => DirectorySourceType::Ollama,
        "lmstudio" => DirectorySourceType::LmStudio,
        "managed" => DirectorySourceType::Managed,
        _ => DirectorySourceType::Custom,
    }
}

fn parse_model_source(s: &str) -> ModelSourceType {
    match s {
        "ollama" => ModelSourceType::Ollama,
        "lmstudio" => ModelSourceType::LmStudio,
        "downloaded" => ModelSourceType::Downloaded,
        _ => ModelSourceType::Custom,
    }
}

fn model_source_str(s: ModelSourceType) -> &'static str {
    match s {
        ModelSourceType::Custom => "custom",
        ModelSourceType::Ollama => "ollama",
        ModelSourceType::LmStudio => "lmstudio",
        ModelSourceType::Downloaded => "downloaded",
    }
}

impl Store {
    pub fn list_model_directories(&self) -> Result<Vec<ModelDirectory>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, path, source_type, read_only, enabled, created_at
                     FROM model_directories ORDER BY created_at ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], |row| {
                    let src: String = row.get(2)?;
                    Ok(ModelDirectory {
                        id: row.get(0)?,
                        path: row.get(1)?,
                        source_type: parse_dir_source(&src),
                        read_only: row.get::<_, i64>(3)? != 0,
                        enabled: row.get::<_, i64>(4)? != 0,
                        created_at: row.get(5)?,
                    })
                })
                .map_err(|e| AppError::Database(e.to_string()))?;

            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn add_model_directory(
        &self,
        path: &str,
        source_type: DirectorySourceType,
        read_only: bool,
    ) -> Result<ModelDirectory, AppError> {
        let id = Uuid::new_v4().to_string();
        let now = current_timestamp_ms();
        let norm_path = path.trim().to_string();

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO model_directories (id, path, source_type, read_only, enabled, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5)
                 ON CONFLICT(path) DO NOTHING",
                rusqlite::params![id, norm_path, source_type.as_str(), read_only as i64, now],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;

            conn.query_row(
                "SELECT id, path, source_type, read_only, enabled, created_at
                 FROM model_directories WHERE path = ?1",
                [&norm_path],
                |row| {
                    let src: String = row.get(2)?;
                    Ok(ModelDirectory {
                        id: row.get(0)?,
                        path: row.get(1)?,
                        source_type: parse_dir_source(&src),
                        read_only: row.get::<_, i64>(3)? != 0,
                        enabled: row.get::<_, i64>(4)? != 0,
                        created_at: row.get(5)?,
                    })
                },
            )
            .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    /// Removes a directory index entry only. NEVER deletes files on disk.
    pub fn remove_model_directory(&self, id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM model_directories WHERE id = ?1", [id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn upsert_scanned_models(&self, models: &[ScannedModel]) -> Result<(), AppError> {
        let now = current_timestamp_ms();
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            for m in models {
                let meta_json = serde_json::to_string(&m.metadata)
                    .map_err(|e| AppError::Internal(e.to_string()))?;
                tx.execute(
                    "INSERT INTO models (
                        id, display_name, path, source_type, directory_id,
                        architecture, quant_label, file_size_bytes, shard_count,
                        is_moe, block_count, expert_count, max_context_len,
                        metadata_json, created_at
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
                    ON CONFLICT(path) DO UPDATE SET
                        display_name = excluded.display_name,
                        source_type = excluded.source_type,
                        directory_id = COALESCE(excluded.directory_id, models.directory_id),
                        architecture = excluded.architecture,
                        quant_label = excluded.quant_label,
                        file_size_bytes = excluded.file_size_bytes,
                        shard_count = excluded.shard_count,
                        is_moe = excluded.is_moe,
                        block_count = excluded.block_count,
                        expert_count = excluded.expert_count,
                        max_context_len = excluded.max_context_len,
                        metadata_json = excluded.metadata_json",
                    rusqlite::params![
                        m.id,
                        m.display_name,
                        m.path,
                        model_source_str(m.source_type),
                        m.directory_id,
                        m.metadata.architecture,
                        m.metadata.quant_label,
                        m.metadata.total_file_bytes as i64,
                        m.metadata.shard_count as i64,
                        m.metadata.is_moe as i64,
                        m.metadata.block_count as i64,
                        m.metadata.expert_count.map(|v| v as i64),
                        m.metadata.context_length as i64,
                        meta_json,
                        now,
                    ],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            }
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn list_models(&self) -> Result<Vec<ModelRecord>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, display_name, path, source_type, directory_id,
                            architecture, quant_label, file_size_bytes, shard_count,
                            is_moe, block_count, expert_count, max_context_len,
                            metadata_json, last_used_at, created_at
                     FROM models
                     ORDER BY COALESCE(last_used_at, 0) DESC, created_at DESC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], map_model_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn get_model(&self, id: &str) -> Result<ModelRecord, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, display_name, path, source_type, directory_id,
                        architecture, quant_label, file_size_bytes, shard_count,
                        is_moe, block_count, expert_count, max_context_len,
                        metadata_json, last_used_at, created_at
                 FROM models WHERE id = ?1",
                [id],
                map_model_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))?
            .ok_or_else(|| AppError::NotFound(format!("Model not found: {id}")))
        })
    }

    pub fn touch_model_used(&self, id: &str) -> Result<(), AppError> {
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE models SET last_used_at = ?1 WHERE id = ?2",
                rusqlite::params![now, id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    /// Deletes a `downloaded` model row from SQLite and returns its on-disk file paths
    /// (including sibling shards) for caller cleanup. Strictly refuses external read-only sources.
    pub fn delete_downloaded_model(&self, id: &str) -> Result<Vec<std::path::PathBuf>, AppError> {
        let model = self.get_model(id)?;
        if model.source_type != ModelSourceType::Downloaded {
            return Err(AppError::InvalidArgument(
                "Only downloaded models managed by OpenLoom can be deleted from disk".to_string(),
            ));
        }

        let primary = std::path::PathBuf::from(&model.path);
        let mut paths = Vec::new();
        if let (Some(parent), Some(fname)) = (
            primary.parent(),
            primary.file_name().and_then(|n| n.to_str()),
        ) {
            let expanded = crate::hub::downloader::expand_shard_filenames(fname);
            for name in expanded {
                paths.push(parent.join(name));
            }
        } else {
            paths.push(primary);
        }

        self.with_conn(|conn| {
            conn.execute("DELETE FROM models WHERE id = ?1", [id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })?;
        Ok(paths)
    }
}

fn map_model_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ModelRecord> {
    let source_str: String = row.get(3)?;
    let quant_label: Option<String> = row.get(6)?;
    let meta_json: Option<String> = row.get(13)?;
    let metadata: Option<GgufMetadata> = meta_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok());
    let path: String = row.get(2)?;
    let quant_quality_tier = metadata
        .as_ref()
        .map(|m| m.quant_quality_tier)
        .unwrap_or_else(|| classify_quant_tier(quant_label.as_deref().unwrap_or(&path)));

    Ok(ModelRecord {
        id: row.get(0)?,
        display_name: row.get(1)?,
        path,
        source_type: parse_model_source(&source_str),
        directory_id: row.get(4)?,
        architecture: row.get(5)?,
        quant_label,
        quant_quality_tier,
        file_size_bytes: row.get::<_, i64>(7)?.max(0) as u64,
        shard_count: row.get::<_, i64>(8)?.max(1) as u32,
        is_moe: row.get::<_, i64>(9)? != 0,
        block_count: row.get::<_, Option<i64>>(10)?.map(|v| v as u32),
        expert_count: row.get::<_, Option<i64>>(11)?.map(|v| v as u32),
        max_context_len: row.get::<_, Option<i64>>(12)?.map(|v| v as u32),
        metadata,
        last_used_at: row.get(14)?,
        created_at: row.get(15)?,
    })
}
