CREATE TABLE IF NOT EXISTS settings (
    key         TEXT PRIMARY KEY,
    value_json  TEXT NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS model_directories (
    id          TEXT PRIMARY KEY,
    path        TEXT NOT NULL UNIQUE,
    source_type TEXT NOT NULL CHECK (source_type IN ('custom', 'ollama', 'lmstudio', 'managed')),
    read_only   INTEGER NOT NULL DEFAULT 1,
    enabled     INTEGER NOT NULL DEFAULT 1,
    created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS models (
    id                TEXT PRIMARY KEY,
    display_name      TEXT NOT NULL,
    path              TEXT NOT NULL UNIQUE,
    source_type       TEXT NOT NULL CHECK (source_type IN ('custom', 'ollama', 'lmstudio', 'downloaded')),
    directory_id      TEXT REFERENCES model_directories(id) ON DELETE SET NULL,
    architecture      TEXT,
    quant_label       TEXT,
    file_size_bytes   INTEGER NOT NULL,
    shard_count       INTEGER NOT NULL DEFAULT 1,
    is_moe            INTEGER NOT NULL DEFAULT 0,
    block_count       INTEGER,
    expert_count      INTEGER,
    max_context_len   INTEGER,
    metadata_json     TEXT,
    last_used_at      INTEGER,
    created_at        INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS engines (
    id              TEXT PRIMARY KEY,
    kind            TEXT NOT NULL,
    version         TEXT NOT NULL,
    backend         TEXT NOT NULL CHECK (backend IN ('cuda', 'vulkan', 'cpu')),
    binary_path     TEXT NOT NULL,
    sha256          TEXT,
    is_active       INTEGER NOT NULL DEFAULT 0,
    installed_at    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS conversations (
    id            TEXT PRIMARY KEY,
    title         TEXT NOT NULL,
    model_id      TEXT REFERENCES models(id) ON DELETE SET NULL,
    system_prompt TEXT,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS messages (
    id                  TEXT PRIMARY KEY,
    conversation_id     TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    role                TEXT NOT NULL CHECK (role IN ('system', 'user', 'assistant')),
    content             TEXT NOT NULL,
    thinking_content    TEXT,
    model_id            TEXT,
    ttft_ms             INTEGER,
    duration_ms         INTEGER,
    prompt_tokens       INTEGER,
    completion_tokens   INTEGER,
    tokens_per_sec      REAL,
    peak_vram_mb        INTEGER,
    peak_ram_mb         INTEGER,
    created_at          INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, created_at);
CREATE INDEX IF NOT EXISTS idx_models_last_used ON models(last_used_at DESC);
