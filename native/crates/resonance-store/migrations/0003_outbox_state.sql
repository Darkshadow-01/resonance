-- Outbox retry/conflict visibility for durable offline mutations.
ALTER TABLE outbox ADD COLUMN status TEXT NOT NULL DEFAULT 'pending';
ALTER TABLE outbox ADD COLUMN last_error TEXT;
ALTER TABLE outbox ADD COLUMN failed_at_ms INTEGER;

CREATE INDEX IF NOT EXISTS idx_outbox_status ON outbox(server_id, status, next_retry_ms, seq);
