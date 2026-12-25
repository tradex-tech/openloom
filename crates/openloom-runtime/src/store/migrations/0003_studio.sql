CREATE TABLE IF NOT EXISTS studio_collections (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    folder_name TEXT NOT NULL UNIQUE,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS studio_models (
    id               TEXT PRIMARY KEY,
    display_name     TEXT NOT NULL,
    family           TEXT NOT NULL,
    role             TEXT NOT NULL CHECK (role IN ('t2i', 'edit', 'inpaint', 'bg_remove', 'erase', 'upscale', 'video')),
    engine_kind      TEXT NOT NULL CHECK (engine_kind IN ('sd.cpp', 'onnx', 'realesrgan')),
    source_type      TEXT NOT NULL CHECK (source_type IN ('downloaded', 'custom', 'imported')),
    primary_path     TEXT NOT NULL UNIQUE,
    components_json  TEXT NOT NULL DEFAULT '{}',
    total_size_bytes INTEGER NOT NULL,
    quant_label      TEXT,
    created_at       INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS studio_assets (
    id              TEXT PRIMARY KEY,
    collection_id   TEXT REFERENCES studio_collections(id) ON DELETE SET NULL,
    media_type      TEXT NOT NULL DEFAULT 'image' CHECK (media_type IN ('image', 'video')),
    root_asset_id   TEXT NOT NULL,
    parent_asset_id TEXT REFERENCES studio_assets(id) ON DELETE SET NULL,
    version_index   INTEGER NOT NULL DEFAULT 1,
    operation       TEXT NOT NULL CHECK (operation IN (
                        'import', 't2i', 'i2i', 'edit', 'inpaint',
                        'erase', 'outpaint', 'bg_remove', 'upscale', 'quick_edit', 'video'
                    )),
    file_path       TEXT NOT NULL UNIQUE,
    thumb_path      TEXT,
    mime_type       TEXT NOT NULL,
    width           INTEGER NOT NULL,
    height          INTEGER NOT NULL,
    duration_ms     INTEGER,
    file_size_bytes INTEGER NOT NULL,
    model_id        TEXT REFERENCES studio_models(id) ON DELETE SET NULL,
    prompt          TEXT,
    enhanced_prompt TEXT,
    negative_prompt TEXT,
    params_json     TEXT NOT NULL DEFAULT '{}',
    elapsed_ms      INTEGER,
    is_favorite     INTEGER NOT NULL DEFAULT 0,
    tags_json       TEXT NOT NULL DEFAULT '[]',
    created_at      INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_studio_assets_collection ON studio_assets(collection_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_studio_assets_root ON studio_assets(root_asset_id, version_index ASC);
CREATE INDEX IF NOT EXISTS idx_studio_assets_media ON studio_assets(media_type, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_studio_assets_fav ON studio_assets(is_favorite, created_at DESC);
