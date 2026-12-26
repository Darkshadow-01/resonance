use crate::db::map_db_err;
use resonance_domain::AppResult;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutboxOp {
    pub seq: i64,
    pub idempotency_key: String,
    pub server_id: String,
    pub op_kind: String,
    pub payload_json: String,
    pub attempts: u32,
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
                "INSERT INTO outbox (idempotency_key, server_id, op_kind, payload_json, next_retry_ms, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![key, server_id, op_kind, payload_json, now_ms],
            )
            .map_err(map_db_err)?;
        Ok(key)
    }

    pub fn fetch_due(&self, server_id: &str, now_ms: i64, limit: usize) -> AppResult<Vec<OutboxOp>> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT seq, idempotency_key, server_id, op_kind, payload_json, attempts
                 FROM outbox
                 WHERE server_id = ?1 AND next_retry_ms <= ?2
                 ORDER BY seq ASC
                 LIMIT ?3",
            )
            .map_err(map_db_err)?;
        let rows = stmt
            .query_map(params![server_id, now_ms, limit as i64], |r| {
                Ok(OutboxOp {
                    seq: r.get(0)?,
                    idempotency_key: r.get(1)?,
                    server_id: r.get(2)?,
                    op_kind: r.get(3)?,
                    payload_json: r.get(4)?,
                    attempts: r.get::<_, i64>(5)? as u32,
                })
            })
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
}
