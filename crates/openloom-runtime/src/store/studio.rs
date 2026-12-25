use openloom_core::{
    AppError, StudioAsset, StudioCollection, StudioEngineKind, StudioMediaType,
    StudioModelRecord, StudioModelRole, StudioModelSource, StudioOperation,
};
use rusqlite::{params, OptionalExtension, Row};
use uuid::Uuid;

use crate::hardware::current_timestamp_ms;
use crate::store::Store;

#[derive(Debug, Clone, Default)]
pub struct StudioAssetFilter {
    pub collection_id: Option<String>,
    pub inbox_only: bool,
    pub media_type: Option<StudioMediaType>,
    pub favorite_only: bool,
    pub query: Option<String>,
    pub tag: Option<String>,
}

fn map_collection(row: &Row<'_>) -> rusqlite::Result<StudioCollection> {
    Ok(StudioCollection {
        id: row.get(0)?,
        name: row.get(1)?,
        folder_name: row.get(2)?,
        sort_order: row.get(3)?,
        asset_count: row.get::<_, i64>(4)?.max(0) as u64,
        created_at_ms: row.get(5)?,
        updated_at_ms: row.get(6)?,
    })
}

fn map_model(row: &Row<'_>) -> rusqlite::Result<StudioModelRecord> {
    let role_s: String = row.get(3)?;
    let engine_s: String = row.get(4)?;
    let source_s: String = row.get(5)?;
    Ok(StudioModelRecord {
        id: row.get(0)?,
        display_name: row.get(1)?,
        family: row.get(2)?,
        role: StudioModelRole::from_db(&role_s),
        engine_kind: StudioEngineKind::from_db(&engine_s),
        source_type: StudioModelSource::from_db(&source_s),
        primary_path: row.get(6)?,
        components_json: row.get(7)?,
        total_size_bytes: row.get::<_, i64>(8)?.max(0) as u64,
        quant_label: row.get(9)?,
        created_at_ms: row.get(10)?,
    })
}

fn map_asset(row: &Row<'_>) -> rusqlite::Result<StudioAsset> {
    let media_s: String = row.get(2)?;
    let op_s: String = row.get(6)?;
    let tags_json: String = row.get(21)?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    Ok(StudioAsset {
        id: row.get(0)?,
        collection_id: row.get(1)?,
        media_type: StudioMediaType::from_db(&media_s),
        root_asset_id: row.get(3)?,
        parent_asset_id: row.get(4)?,
        version_index: row.get(5)?,
        operation: StudioOperation::from_db(&op_s),
        file_path: row.get(7)?,
        thumb_path: row.get(8)?,
        mime_type: row.get(9)?,
        width: row.get::<_, i64>(10)?.max(0) as u32,
        height: row.get::<_, i64>(11)?.max(0) as u32,
        duration_ms: row.get(12)?,
        file_size_bytes: row.get::<_, i64>(13)?.max(0) as u64,
        model_id: row.get(14)?,
        prompt: row.get(15)?,
        enhanced_prompt: row.get(16)?,
        negative_prompt: row.get(17)?,
        params_json: row.get(18)?,
        elapsed_ms: row.get(19)?,
        is_favorite: row.get::<_, i64>(20)? != 0,
        tags,
        created_at_ms: row.get(22)?,
    })
}

const ASSET_SELECT: &str = "
    SELECT id, collection_id, media_type, root_asset_id, parent_asset_id, version_index,
           operation, file_path, thumb_path, mime_type, width, height, duration_ms,
           file_size_bytes, model_id, prompt, enhanced_prompt, negative_prompt,
           params_json, elapsed_ms, is_favorite, tags_json, created_at
    FROM studio_assets
";

impl Store {
    // ── Collections ──────────────────────────────────────────────────────────

    pub fn list_studio_collections(&self) -> Result<Vec<StudioCollection>, AppError> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT c.id, c.name, c.folder_name, c.sort_order,
                            (SELECT COUNT(1) FROM studio_assets a WHERE a.collection_id = c.id),
                            c.created_at, c.updated_at
                     FROM studio_collections c
                     ORDER BY c.sort_order ASC, c.created_at ASC",
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([], map_collection)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| AppError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn get_studio_collection(&self, collection_id: &str) -> Result<StudioCollection, AppError> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT c.id, c.name, c.folder_name, c.sort_order,
                        (SELECT COUNT(1) FROM studio_assets a WHERE a.collection_id = c.id),
                        c.created_at, c.updated_at
                 FROM studio_collections c
                 WHERE c.id = ?1",
                [collection_id],
                map_collection,
            )
            .optional()
            .map_err(|e| AppError::Database(e.to_string()))?
            .ok_or_else(|| AppError::NotFound(format!("Studio collection not found: {collection_id}")))
        })
    }

    pub fn create_studio_collection(
        &self,
        name: &str,
        folder_name: &str,
    ) -> Result<StudioCollection, AppError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidArgument("Collection name cannot be empty".to_string()));
        }
        let id = Uuid::new_v4().to_string();
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            let next_order: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM studio_collections",
                    [],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            conn.execute(
                "INSERT INTO studio_collections (id, name, folder_name, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, trimmed, folder_name, next_order, now, now],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_studio_collection(&id)
    }

    pub fn rename_studio_collection(
        &self,
        collection_id: &str,
        new_name: &str,
        new_folder_name: &str,
    ) -> Result<StudioCollection, AppError> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(AppError::InvalidArgument("Collection name cannot be empty".to_string()));
        }
        let now = current_timestamp_ms();
        self.with_conn(|conn| {
            let changed = conn
                .execute(
                    "UPDATE studio_collections SET name = ?2, folder_name = ?3, updated_at = ?4 WHERE id = ?1",
                    params![collection_id, trimmed, new_folder_name, now],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            if changed == 0 {
                return Err(AppError::NotFound(format!("Studio collection not found: {collection_id}")));
            }
            Ok(())
        })?;
        self.get_studio_collection(collection_id)
    }

    pub fn delete_studio_collection(&self, collection_id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            let changed = conn
                .execute("DELETE FROM studio_collections WHERE id = ?1", [collection_id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            if changed == 0 {
                return Err(AppError::NotFound(format!("Studio collection not found: {collection_id}")));
            }
            Ok(())
        })
    }

    // ── Studio Models ────────────────────────────────────────────────────────

    pub fn list_studio_models(
        &self,
        role: Option<StudioModelRole>,
    ) -> Result<Vec<StudioModelRecord>, AppError> {
        self.with_conn(|conn| {
            let mut out = Vec::new();
            if let Some(r) = role {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, display_name, family, role, engine_kind, source_type,
                                primary_path, components_json, total_size_bytes, quant_label, created_at
                         FROM studio_models
                         WHERE role = ?1
                         ORDER BY created_at DESC",
                    )
                    .map_err(|e| AppError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map([r.as_str()], map_model)
                    .map_err(|e| AppError::Database(e.to_string()))?;
                for row in rows {
                    out.push(row.map_err(|e| AppError::Database(e.to_string()))?);
                }
            } else {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, display_name, family, role, engine_kind, source_type,
                                primary_path, components_json, total_size_bytes, quant_label, created_at
                         FROM studio_models
                         ORDER BY created_at DESC",
                    )
                    .map_err(|e| AppError::Database(e.to_string()))?;
                let rows = stmt
                    .query_map([], map_model)
                    .map_err(|e| AppError::Database(e.to_string()))?;
                for row in rows {
                    out.push(row.map_err(|e| AppError::Database(e.to_string()))?);
                }
            }
            Ok(out)
        })
    }

    pub fn upsert_studio_model(&self, model: &StudioModelRecord) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO studio_models (
                    id, display_name, family, role, engine_kind, source_type,
                    primary_path, components_json, total_size_bytes, quant_label, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT(id) DO UPDATE SET
                    display_name = excluded.display_name,
                    family = excluded.family,
                    role = excluded.role,
                    engine_kind = excluded.engine_kind,
                    source_type = excluded.source_type,
                    primary_path = excluded.primary_path,
                    components_json = excluded.components_json,
                    total_size_bytes = excluded.total_size_bytes,
                    quant_label = excluded.quant_label",
                params![
                    model.id,
                    model.display_name,
                    model.family,
                    model.role.as_str(),
                    model.engine_kind.as_str(),
                    model.source_type.as_str(),
                    model.primary_path,
                    model.components_json,
                    model.total_size_bytes as i64,
                    model.quant_label,
                    model.created_at_ms,
                ],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn delete_studio_model(&self, model_id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM studio_models WHERE id = ?1", [model_id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    // ── Assets & Version Lineage ─────────────────────────────────────────────

    pub fn insert_studio_asset(&self, asset: &StudioAsset) -> Result<(), AppError> {
        let tags_json = serde_json::to_string(&asset.tags)
            .map_err(|e| AppError::Internal(e.to_string()))?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO studio_assets (
                    id, collection_id, media_type, root_asset_id, parent_asset_id, version_index,
                    operation, file_path, thumb_path, mime_type, width, height, duration_ms,
                    file_size_bytes, model_id, prompt, enhanced_prompt, negative_prompt,
                    params_json, elapsed_ms, is_favorite, tags_json, created_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18,
                    ?19, ?20, ?21, ?22, ?23
                 )",
                params![
                    asset.id,
                    asset.collection_id,
                    asset.media_type.as_str(),
                    asset.root_asset_id,
                    asset.parent_asset_id,
                    asset.version_index,
                    asset.operation.as_str(),
                    asset.file_path,
                    asset.thumb_path,
                    asset.mime_type,
                    asset.width as i64,
                    asset.height as i64,
                    asset.duration_ms,
                    asset.file_size_bytes as i64,
                    asset.model_id,
                    asset.prompt,
                    asset.enhanced_prompt,
                    asset.negative_prompt,
                    asset.params_json,
                    asset.elapsed_ms,
                    if asset.is_favorite { 1i64 } else { 0i64 },
                    tags_json,
                    asset.created_at_ms,
                ],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })
    }

    pub fn get_studio_asset(&self, asset_id: &str) -> Result<StudioAsset, AppError> {
        self.with_conn(|conn| {
            let sql = format!("{ASSET_SELECT} WHERE id = ?1");
            conn.query_row(&sql, [asset_id], map_asset)
                .optional()
                .map_err(|e| AppError::Database(e.to_string()))?
                .ok_or_else(|| AppError::NotFound(format!("Studio asset not found: {asset_id}")))
        })
    }

    pub fn list_studio_assets(
        &self,
        filter: &StudioAssetFilter,
    ) -> Result<Vec<StudioAsset>, AppError> {
        self.with_conn(|conn| {
            let mut clauses: Vec<String> = Vec::new();
            let mut bind: Vec<rusqlite::types::Value> = Vec::new();

            if filter.inbox_only {
                clauses.push("collection_id IS NULL".to_string());
            } else if let Some(cid) = &filter.collection_id {
                bind.push(cid.clone().into());
                clauses.push(format!("collection_id = ?{}", bind.len()));
            }
            if let Some(mt) = filter.media_type {
                bind.push(mt.as_str().to_string().into());
                clauses.push(format!("media_type = ?{}", bind.len()));
            }
            if filter.favorite_only {
                clauses.push("is_favorite = 1".to_string());
            }
            if let Some(q) = filter.query.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let like = format!("%{q}%");
                bind.push(like.clone().into());
                let p1 = bind.len();
                bind.push(like.clone().into());
                let p2 = bind.len();
                bind.push(like.into());
                let p3 = bind.len();
                clauses.push(format!(
                    "(COALESCE(prompt, '') LIKE ?{p1} OR COALESCE(enhanced_prompt, '') LIKE ?{p2} OR tags_json LIKE ?{p3})"
                ));
            }
            if let Some(tag) = filter.tag.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let pattern = format!("%\"{tag}\"%");
                bind.push(pattern.into());
                clauses.push(format!("tags_json LIKE ?{}", bind.len()));
            }

            let mut sql = String::from(ASSET_SELECT);
            if !clauses.is_empty() {
                sql.push_str(" WHERE ");
                sql.push_str(&clauses.join(" AND "));
            }
            sql.push_str(" ORDER BY created_at DESC");

            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(bind.iter()), map_asset)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| AppError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn get_studio_lineage(&self, root_asset_id: &str) -> Result<Vec<StudioAsset>, AppError> {
        self.with_conn(|conn| {
            let sql = format!(
                "{ASSET_SELECT} WHERE root_asset_id = ?1 ORDER BY version_index ASC, created_at ASC"
            );
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let rows = stmt
                .query_map([root_asset_id], map_asset)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| AppError::Database(e.to_string()))?);
            }
            Ok(out)
        })
    }

    pub fn next_studio_version_index(&self, root_asset_id: &str) -> Result<i64, AppError> {
        self.with_conn(|conn| {
            let next: i64 = conn
                .query_row(
                    "SELECT COALESCE(MAX(version_index), 0) + 1 FROM studio_assets WHERE root_asset_id = ?1",
                    [root_asset_id],
                    |r| r.get(0),
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(next)
        })
    }

    pub fn move_studio_asset(
        &self,
        asset_id: &str,
        collection_id: Option<&str>,
        new_file_path: &str,
    ) -> Result<StudioAsset, AppError> {
        self.with_conn(|conn| {
            let changed = conn
                .execute(
                    "UPDATE studio_assets SET collection_id = ?2, file_path = ?3 WHERE id = ?1",
                    params![asset_id, collection_id, new_file_path],
                )
                .map_err(|e| AppError::Database(e.to_string()))?;
            if changed == 0 {
                return Err(AppError::NotFound(format!("Studio asset not found: {asset_id}")));
            }
            Ok(())
        })?;
        self.get_studio_asset(asset_id)
    }

    pub fn update_studio_asset_meta(
        &self,
        asset_id: &str,
        is_favorite: Option<bool>,
        tags: Option<&[String]>,
    ) -> Result<StudioAsset, AppError> {
        let current = self.get_studio_asset(asset_id)?;
        let fav = is_favorite.unwrap_or(current.is_favorite);
        let tags_json = match tags {
            Some(list) => serde_json::to_string(list).map_err(|e| AppError::Internal(e.to_string()))?,
            None => serde_json::to_string(&current.tags).map_err(|e| AppError::Internal(e.to_string()))?,
        };
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE studio_assets SET is_favorite = ?2, tags_json = ?3 WHERE id = ?1",
                params![asset_id, if fav { 1i64 } else { 0i64 }, tags_json],
            )
            .map_err(|e| AppError::Database(e.to_string()))?;
            Ok(())
        })?;
        self.get_studio_asset(asset_id)
    }

    pub fn delete_studio_asset(&self, asset_id: &str) -> Result<(), AppError> {
        self.with_conn(|conn| {
            let changed = conn
                .execute("DELETE FROM studio_assets WHERE id = ?1", [asset_id])
                .map_err(|e| AppError::Database(e.to_string()))?;
            if changed == 0 {
                return Err(AppError::NotFound(format!("Studio asset not found: {asset_id}")));
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_asset(
        id: &str,
        root_id: &str,
        parent_id: Option<&str>,
        version: i64,
        op: StudioOperation,
        collection_id: Option<&str>,
        path: &str,
        ts: i64,
    ) -> StudioAsset {
        StudioAsset {
            id: id.to_string(),
            collection_id: collection_id.map(str::to_string),
            media_type: StudioMediaType::Image,
            root_asset_id: root_id.to_string(),
            parent_asset_id: parent_id.map(str::to_string),
            version_index: version,
            operation: op,
            file_path: path.to_string(),
            thumb_path: None,
            mime_type: "image/png".to_string(),
            width: 1024,
            height: 1024,
            duration_ms: None,
            file_size_bytes: 123_456,
            model_id: None,
            prompt: Some("minimal studio coffee cup".to_string()),
            enhanced_prompt: None,
            negative_prompt: None,
            params_json: "{}".to_string(),
            elapsed_ms: Some(1200),
            is_favorite: false,
            tags: vec![],
            created_at_ms: ts,
        }
    }

    #[test]
    fn studio_collections_models_and_lineage_roundtrip() {
        let store = Store::open_in_memory().unwrap();
        assert_eq!(
            store.get_setting("studio_auto_unload_llm").unwrap(),
            Some(serde_json::json!(true))
        );
        assert_eq!(
            store.get_setting("studio_default_feather_px").unwrap(),
            Some(serde_json::json!(16))
        );

        let col = store.create_studio_collection("新品海報", "新品海報").unwrap();
        assert_eq!(col.asset_count, 0);

        let model = StudioModelRecord {
            id: "sm1".to_string(),
            display_name: "Qwen-Image-Edit".to_string(),
            family: "qwen-image-edit".to_string(),
            role: StudioModelRole::Edit,
            engine_kind: StudioEngineKind::SdCpp,
            source_type: StudioModelSource::Downloaded,
            primary_path: "C:/models/qwen-edit.gguf".to_string(),
            components_json: "{}".to_string(),
            total_size_bytes: 8_000_000_000,
            quant_label: Some("Q4_K_M".to_string()),
            created_at_ms: 1000,
        };
        store.upsert_studio_model(&model).unwrap();
        assert_eq!(store.list_studio_models(Some(StudioModelRole::Edit)).unwrap().len(), 1);
        assert!(store.list_studio_models(Some(StudioModelRole::Upscale)).unwrap().is_empty());

        // V1 -> V2 -> V3 lineage, plus V2 branch -> V4.
        let v1 = sample_asset("a1", "a1", None, 1, StudioOperation::T2i, Some(&col.id), "C:/s/v1.png", 10);
        store.insert_studio_asset(&v1).unwrap();
        let next = store.next_studio_version_index("a1").unwrap();
        assert_eq!(next, 2);
        let v2 = sample_asset("a2", "a1", Some("a1"), next, StudioOperation::Inpaint, Some(&col.id), "C:/s/v2.png", 20);
        store.insert_studio_asset(&v2).unwrap();
        let v3 = sample_asset("a3", "a1", Some("a2"), 3, StudioOperation::Outpaint, Some(&col.id), "C:/s/v3.png", 30);
        store.insert_studio_asset(&v3).unwrap();
        let v4_branch = sample_asset("a4", "a1", Some("a2"), 4, StudioOperation::BgRemove, None, "C:/s/v4.png", 40);
        store.insert_studio_asset(&v4_branch).unwrap();

        let lineage = store.get_studio_lineage("a1").unwrap();
        assert_eq!(lineage.len(), 4);
        assert_eq!(lineage[0].id, "a1");
        assert_eq!(lineage[3].parent_asset_id.as_deref(), Some("a2"));

        // Collection count reflects 3 assets in col.
        assert_eq!(store.get_studio_collection(&col.id).unwrap().asset_count, 3);

        // Favorite + tag filtering.
        let tags = vec!["banner".to_string(), "coffee".to_string()];
        store.update_studio_asset_meta("a3", Some(true), Some(&tags)).unwrap();
        let favs = store
            .list_studio_assets(&StudioAssetFilter {
                favorite_only: true,
                tag: Some("banner".to_string()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(favs.len(), 1);
        assert_eq!(favs[0].id, "a3");

        // Move asset to collection.
        let moved = store.move_studio_asset("a4", Some(&col.id), "C:/s/col/v4.png").unwrap();
        assert_eq!(moved.collection_id.as_deref(), Some(col.id.as_str()));
        assert_eq!(store.get_studio_collection(&col.id).unwrap().asset_count, 4);

        // Deleting collection keeps assets in inbox (ON DELETE SET NULL).
        store.delete_studio_collection(&col.id).unwrap();
        let inbox = store
            .list_studio_assets(&StudioAssetFilter {
                inbox_only: true,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(inbox.len(), 4);
    }
}
