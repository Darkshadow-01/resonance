-- Per-server cleartext opt-in plus persisted app settings (storage cap, etc.).
ALTER TABLE servers ADD COLUMN allow_insecure INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS app_settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
