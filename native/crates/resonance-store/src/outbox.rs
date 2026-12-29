use crate::db::map_db_err;
use resonance_domain::{AppError, AppResult, ErrorCode};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// Local mutation applied optimistically and persisted to the outbox atomically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreMutation {
    SetStarred {
        track_id: String,
        starred: bool,
    },
    SetRating {
        track_id: String,
        rating: u8,
    },
    Scrobble {
        track_id: String,
        played_at_ms: i64,
    },
    CreatePlaylist {
        name: String,
        track_ids: Vec<String>,
    },
    AddPlaylistTrack {
        playlist_id: String,
        track_id: String,
    },
    RemovePlaylistTrack {
        playlist_id: String,
        index: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboxOp {
    pub seq: i64,
    pub idempotency_key: String,
    pub server_id: String,
    pub op_kind: String,
    pub payload_json: String,
    pub attempts: u32,
    pub next_retry_ms: i64,
    pub status: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutationReceipt {
    pub idempotency_key: String,
    pub playlist_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutboxCounts {
    pub pending: u64,
    pub failed: u64,
}

pub struct OutboxRepo<'a> {
    conn: &'a Connection,
}

impl<'a> OutboxRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    pub fn enqueue(
        &self,
        server_id: &str,
        op_kind: &str,
        payload_json: &str,
        now_ms: i64,
    ) -> AppResult<String> {
        let key = Uuid::new_v4().to_string();
        self.conn
            .execute(
                "INSERT INTO outbox (idempotency_key, server_id, op_kind, payload_json, attempts, next_retry_ms, created_at_ms, status)
                 VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5, 'pending')",
                params![key, server_id, op_kind, payload_json, now_ms],
            )
            .map_err(map_db_err)?;
        Ok(key)
    }

    fn row_to_op(r: &rusqlite::Row<'_>) -> rusqlite::Result<OutboxOp> {
        Ok(OutboxOp {
            seq: r.get(0)?,
            idempotency_key: r.get(1)?,
            server_id: r.get(2)?,
            op_kind: r.get(3)?,
            payload_json: r.get(4)?,
            attempts: r.get::<_, i64>(5)? as u32,
            next_retry_ms: r.get(6)?,
            status: r.get(7)?,
            last_error: r.get(8)?,
        })
    }

    const SELECT_COLS: &'static str =
        "SELECT seq, idempotency_key, server_id, op_kind, payload_json,
        attempts, next_retry_ms, status, last_error FROM outbox";

    pub fn fetch_due(
        &self,
        server_id: &str,
        now_ms: i64,
        limit: usize,
    ) -> AppResult<Vec<OutboxOp>> {
        let sql = format!(
            "{} WHERE server_id = ?1 AND status = 'pending' AND next_retry_ms <= ?2
             ORDER BY seq ASC LIMIT ?3",
            Self::SELECT_COLS
        );
        let mut stmt = self.conn.prepare_cached(&sql).map_err(map_db_err)?;
        let rows = stmt
            .query_map(params![server_id, now_ms, limit as i64], Self::row_to_op)
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        Ok(rows)
    }

    /// Returns the next pending mutation, optionally ignoring the retry backoff timestamp.
    pub fn fetch_next_pending(
        &self,
        server_id: &str,
        now_ms: i64,
        force: bool,
    ) -> AppResult<Option<OutboxOp>> {
        let sql = if force {
            format!(
                "{} WHERE server_id = ?1 AND status = 'pending' ORDER BY seq ASC LIMIT 1",
                Self::SELECT_COLS
            )
        } else {
            format!(
                "{} WHERE server_id = ?1 AND status = 'pending' AND next_retry_ms <= ?2 ORDER BY seq ASC LIMIT 1",
                Self::SELECT_COLS
            )
        };
        let mut stmt = self.conn.prepare_cached(&sql).map_err(map_db_err)?;
        let row = if force {
            stmt.query_row(params![server_id], Self::row_to_op)
                .optional()
                .map_err(map_db_err)?
        } else {
            stmt.query_row(params![server_id, now_ms], Self::row_to_op)
                .optional()
                .map_err(map_db_err)?
        };
        Ok(row)
    }

    pub fn fetch_failed(&self, server_id: &str) -> AppResult<Vec<OutboxOp>> {
        let sql = format!(
            "{} WHERE server_id = ?1 AND status = 'failed' ORDER BY seq ASC",
            Self::SELECT_COLS
        );
        let mut stmt = self.conn.prepare_cached(&sql).map_err(map_db_err)?;
        let rows = stmt
            .query_map(params![server_id], Self::row_to_op)
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        Ok(rows)
    }

    pub fn complete(&self, seq: i64) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM outbox WHERE seq = ?1", [seq])
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn reschedule(&self, seq: i64, attempts: u32, next_retry_ms: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE outbox SET attempts = ?2, next_retry_ms = ?3 WHERE seq = ?1",
                params![seq, attempts as i64, next_retry_ms],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    /// Marks a permanently rejected mutation as failed while keeping its payload for inspection.
    pub fn fail(&self, seq: i64, error: &str, failed_at_ms: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE outbox SET status = 'failed', last_error = ?2, failed_at_ms = ?3 WHERE seq = ?1",
                params![seq, error, failed_at_ms],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn retry_failed(&self, server_id: &str, now_ms: i64) -> AppResult<u32> {
        let updated = self
            .conn
            .execute(
                "UPDATE outbox
                 SET status = 'pending', attempts = 0, next_retry_ms = ?2,
                     last_error = NULL, failed_at_ms = NULL
                 WHERE server_id = ?1 AND status = 'failed'",
                params![server_id, now_ms],
            )
            .map_err(map_db_err)?;
        Ok(updated as u32)
    }

    pub fn counts(&self, server_id: &str) -> AppResult<OutboxCounts> {
        let pending = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM outbox WHERE server_id = ?1 AND status = 'pending'",
                [server_id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(map_db_err)?
            .max(0) as u64;
        let failed = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM outbox WHERE server_id = ?1 AND status = 'failed'",
                [server_id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(map_db_err)?
            .max(0) as u64;
        Ok(OutboxCounts { pending, failed })
    }

    pub fn last_failed_error(&self, server_id: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT last_error FROM outbox
                 WHERE server_id = ?1 AND status = 'failed' AND last_error IS NOT NULL
                 ORDER BY COALESCE(failed_at_ms, 0) DESC, seq DESC LIMIT 1",
                [server_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_db_err)
    }

    /// Rewrites queued mutations from a local placeholder playlist id to the server-assigned id.
    pub fn rewrite_playlist_id(
        &self,
        server_id: &str,
        old_id: &str,
        new_id: &str,
    ) -> AppResult<()> {
        fn replace_strings(value: &mut Value, old_id: &str, new_id: &str) -> bool {
            match value {
                Value::String(s) if s == old_id => {
                    *s = new_id.to_string();
                    true
                }
                Value::String(_) => false,
                Value::Array(items) => {
                    let mut changed = false;
                    for item in items {
                        changed |= replace_strings(item, old_id, new_id);
                    }
                    changed
                }
                Value::Object(map) => {
                    let mut changed = false;
                    for item in map.values_mut() {
                        changed |= replace_strings(item, old_id, new_id);
                    }
                    changed
                }
                _ => false,
            }
        }

        let mut stmt = self
            .conn
            .prepare("SELECT seq, payload_json FROM outbox WHERE server_id = ?1")
            .map_err(map_db_err)?;
        let rows = stmt
            .query_map([server_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        drop(stmt);
        for (seq, payload_json) in rows {
            let mut value: Value = serde_json::from_str(&payload_json).map_err(|e| {
                AppError::new(
                    ErrorCode::Storage,
                    format!("invalid outbox payload: {e}"),
                    false,
                )
            })?;
            if replace_strings(&mut value, old_id, new_id) {
                let updated = serde_json::to_string(&value).map_err(|e| {
                    AppError::new(
                        ErrorCode::Storage,
                        format!("serialize outbox payload: {e}"),
                        false,
                    )
                })?;
                self.conn
                    .execute(
                        "UPDATE outbox SET payload_json = ?2 WHERE seq = ?1",
                        params![seq, updated],
                    )
                    .map_err(map_db_err)?;
            }
        }
        Ok(())
    }
}
