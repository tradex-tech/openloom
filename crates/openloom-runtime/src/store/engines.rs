use openloom_core::{AppError, BackendKind, EngineKind, EngineRecord};
use rusqlite::OptionalExtension;

use crate::store::Store;

fn parse_backend(s: &str) -> BackendKind {
    match s {
        "cuda" => BackendKind::Cuda,
        "vulkan" => BackendKind::Vulkan,
        _ => BackendKind::Cpu,
    }
}

fn backend_str(b: BackendKind) -> &'static str {
    match b {
        BackendKind::Cuda => "cuda",
        BackendKind::Vulkan => "vulkan",
        BackendKind::Cpu => "cpu",
    }
}

fn parse_engine_kind(s: &str) -> EngineKind {
    match s {
        "ik_llama.cpp" => EngineKind::IkLlamaCpp,
        "sd.cpp" => EngineKind::SdCpp,
        "mlx" => EngineKind::Mlx,
        "strata" => EngineKind::Strata,
        "edge0" => EngineKind::Edge0,
        _ => EngineKind::LlamaCpp,
    }
}

impl Store {
    pub fn list_engines(&self) -> Result<Vec<EngineRecord>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, kind, version, backend, binary_path, sha256, is_active, installed_at
                     FROM engines ORDER BY installed_at DESC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], map_engine_row)
                .map_err(|e| AppError::Database(e.to_string()))?;
            rows.collect::<Result<Vec<_>, _>>()
                .map_err(|e| AppError::Database(e.to_string()))
        })
    }

    pub fn upsert_engine(&self, rec: &EngineRecord) -> Result<(), AppError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            if rec.is_active {
                tx.execute("UPDATE engines SET is_active = 0", [])
                    .map_err(|e| AppError::Database(e.to_string()))?;
            }
            tx.execute(
                "INSERT INTO engines (id, kind, version, backend, binary_path, sha256, is_active, installed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                    kind = excluded.kind,
                    version = excluded.version,
                    backend = excluded.backend,
                    binary_path = excluded.binary_path,
                    sha256 = excluded.sha256,
                    is_active = excluded.is_active",
                rusqlite::params![
                    rec.id,
                    rec.kind.as_str(),
                    rec.version,
                    backend_str(rec.backend),
                    rec.binary_path,
                    rec.sha256,
                    rec.is_active as i64,
                    rec.installed_at_ms,
                ],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn set_active_engine(&self, engine_id: &str) -> Result<(), AppError> {
        self.with_conn_mut(|conn| {
            let tx = conn
                .transaction()
                .map_err(|e| AppError::Database(e.to_string()))?;
            let exists: i64 = tx
                .query_row(
                    "SELECT COUNT(1) FROM engines WHERE id = ?1",
                    [engine_id],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            if exists == 0 {
                return Err(AppError::EngineNotFound(format!(
                    "Engine not found in DB: {engine_id}"
                )));
            }
            tx.execute("UPDATE engines SET is_active = 0", [])
                .map_err(|e| AppError::Database(e.to_string()))?;
            tx.execute(
                "UPDATE engines SET is_active = 1 WHERE id = ?1",
                [engine_id],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            tx.commit()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn get_active_engine(&self) -> Result<Option<EngineRecord>, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, kind, version, backend, binary_path, sha256, is_active, installed_at
                 FROM engines WHERE is_active = 1 LIMIT 1",
                [],
                map_engine_row,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))
        })
    }
}

fn map_engine_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<EngineRecord> {
    let kind_str: String = row.get(1)?;
    let backend_str: String = row.get(3)?;
    Ok(EngineRecord {
        id: row.get(0)?,
        kind: parse_engine_kind(&kind_str),
        version: row.get(2)?,
        backend: parse_backend(&backend_str),
        binary_path: row.get(4)?,
        sha256: row.get(5)?,
        is_active: row.get::<_, i64>(6)? != 0,
        installed_at_ms: row.get(7)?,
    })
}
