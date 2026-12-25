use std::collections::HashMap;
use std::path::PathBuf;

use openloom_core::AppError;
use rusqlite::OptionalExtension;
use serde_json::Value;

use crate::hardware::current_timestamp_ms;
use crate::store::{resolve_managed_models_dir, Store};

impl Store {
    pub fn get_all_settings(&self) -> Result<HashMap<String, Value>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT key, value_json FROM settings")
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], |row| {
                    let key: String = row.get(0)?;
                    let val_json: String = row.get(1)?;
                    Ok((key, val_json))
                })
                .map_err(|e| AppError::Database(e.to_string()))?;

            let mut out = HashMap::new();
            for row in rows {
                let (key, val_json) = row.map_err(|e| AppError::Database(e.to_string()))?;
                let val: Value = serde_json::from_str(&val_json).unwrap_or(Value::Null);
                out.insert(key, val);
            }
            Ok(out)
        })
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<Value>, AppError> {
        self.with_conn(|conn| {
            let val_json: Option<String> = conn
                .query_row(
                    "SELECT value_json FROM settings WHERE key = ?1",
                    [key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(val_json.and_then(|s| serde_json::from_str(&s).ok()))
        })
    }

    pub fn set_setting(&self, key: &str, value: &Value) -> Result<(), AppError> {
        let value_json =
            serde_json::to_string(value).map_err(|e| AppError::Internal(e.to_string()))?;
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value_json, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                rusqlite::params![key, value_json, now],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn get_gateway_config(&self) -> Result<(u16, Option<String>, u32), AppError> {
        let port = self
            .get_setting("gateway_port")?
            .and_then(|v| v.as_u64())
            .map(|p| p.clamp(1024, 65535) as u16)
            .unwrap_or(11435);
        let api_key = self
            .get_setting("gateway_api_key")?
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.trim().is_empty());
        let idle_unload_minutes = self
            .get_setting("idle_unload_minutes")?
            .and_then(|v| v.as_u64())
            .map(|m| m as u32)
            .unwrap_or(10);
        Ok((port, api_key, idle_unload_minutes))
    }

    pub fn get_managed_models_dir(&self) -> Result<PathBuf, AppError> {
        let path = self
            .get_setting("managed_models_dir")?
            .and_then(|v| v.as_str().map(PathBuf::from))
            .unwrap_or_else(resolve_managed_models_dir);
        Ok(path)
    }

    pub fn get_gateway_auto_load(&self) -> bool {
        self.get_setting("gateway_auto_load")
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    pub fn get_hf_token(&self) -> Option<String> {
        self.get_setting("hf_token")
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
    }

    pub fn get_download_concurrency(&self) -> usize {
        self.get_setting("download_concurrency")
            .ok()
            .flatten()
            .and_then(|v| v.as_u64())
            .map(|n| (n as usize).clamp(1, 12))
            .unwrap_or(crate::hub::chunked::DEFAULT_DOWNLOAD_CONCURRENCY)
    }
}
