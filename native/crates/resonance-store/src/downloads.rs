use crate::db::map_db_err;
use resonance_domain::{AppResult, PinKind};
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Queued,
    Downloading,
    Complete,
    Failed,
}

#[derive(Debug, Clone)]
pub struct DownloadEntry {
    pub server_id: String,
    pub track_id: String,
    pub state: DownloadState,
    pub part_path: String,
    pub final_path: Option<String>,
    pub expected_bytes: Option<u64>,
    pub downloaded_bytes: u64,
    pub sha256_hex: Option<String>,
}

pub struct DownloadsRepo<'a> {
    conn: &'a Connection,
}

impl<'a> DownloadsRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Always prefer local completed original over remote streaming.
    pub fn completed_local_path(&self, server_id: &str, track_id: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT final_path FROM downloads
                 WHERE server_id = ?1 AND track_id = ?2 AND state = 'complete' AND final_path IS NOT NULL",
                params![server_id, track_id],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(map_db_err)
    }

    pub fn add_pin(
        &self,
        server_id: &str,
        track_id: &str,
        kind: PinKind,
        entity_id: &str,
        now_ms: i64,
    ) -> AppResult<()> {
        let kind_s = match kind {
            PinKind::Track => "track",
            PinKind::Album => "album",
            PinKind::Playlist => "playlist",
        };
        self.conn
            .execute(
                "INSERT OR IGNORE INTO download_pins (server_id, track_id, pin_kind, pin_entity_id, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![server_id, track_id, kind_s, entity_id, now_ms],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn mark_complete(
        &self,
        server_id: &str,
        track_id: &str,
        final_path: &str,
        bytes: u64,
        sha256_hex: &str,
        now_ms: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE downloads
                 SET state = 'complete', final_path = ?3, downloaded_bytes = ?4,
                     sha256_hex = ?5, completed_at_ms = ?6, last_accessed_ms = ?6
                 WHERE server_id = ?1 AND track_id = ?2",
                params![server_id, track_id, final_path, bytes as i64, sha256_hex, now_ms],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    /// Returns eviction candidates strictly excluding tracks with any active pin.
    pub fn unpinned_lru_candidates(&self, limit: usize) -> AppResult<Vec<(String, String, String, u64)>> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT d.server_id, d.track_id, d.final_path, d.downloaded_bytes
                 FROM downloads d
                 WHERE d.state = 'complete'
                   AND d.final_path IS NOT NULL
                   AND NOT EXISTS (
                       SELECT 1 FROM download_pins p
                       WHERE p.server_id = d.server_id AND p.track_id = d.track_id
                   )
                 ORDER BY d.last_accessed_ms ASC
                 LIMIT ?1",
            )
            .map_err(map_db_err)?;
        let rows = stmt
            .query_map([limit as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? as u64,
                ))
            })
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        Ok(rows)
    }
}
