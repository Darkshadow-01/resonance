use crate::db::map_db_err;
use resonance_domain::{AppError, AppResult, ErrorCode, PinKind};
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Queued,
    Downloading,
    Complete,
    Failed,
}

impl DownloadState {
    pub fn parse(value: &str) -> Self {
        match value {
            "queued" => Self::Queued,
            "downloading" => Self::Downloading,
            "complete" => Self::Complete,
            _ => Self::Failed,
        }
    }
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
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EvictionSummary {
    pub removed_tracks: u64,
    pub freed_bytes: u64,
}

fn pin_kind_str(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Track => "track",
        PinKind::Album => "album",
        PinKind::Playlist => "playlist",
    }
}

pub(crate) fn remove_download_files(entry: &DownloadEntry) {
    if let Some(final_path) = entry.final_path.as_deref() {
        let _ = fs::remove_file(final_path);
    }
    let _ = fs::remove_file(&entry.part_path);
}

pub struct DownloadsRepo<'a> {
    conn: &'a Connection,
}

impl<'a> DownloadsRepo<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    /// Always prefer local completed original over remote streaming.
    pub fn completed_local_path(
        &self,
        server_id: &str,
        track_id: &str,
    ) -> AppResult<Option<String>> {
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
        self.conn
            .execute(
                "INSERT OR IGNORE INTO download_pins (server_id, track_id, pin_kind, pin_entity_id, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![server_id, track_id, pin_kind_str(kind), entity_id, now_ms],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn pin_count(&self, server_id: &str, track_id: &str) -> AppResult<u32> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM download_pins WHERE server_id = ?1 AND track_id = ?2",
                params![server_id, track_id],
                |r| r.get::<_, i64>(0),
            )
            .map(|v| v.max(0) as u32)
            .map_err(map_db_err)
    }

    pub fn remove_pin(
        &self,
        server_id: &str,
        track_id: &str,
        kind: PinKind,
        entity_id: &str,
    ) -> AppResult<u32> {
        let changed = self
            .conn
            .execute(
                "DELETE FROM download_pins
                 WHERE server_id = ?1 AND track_id = ?2 AND pin_kind = ?3 AND pin_entity_id = ?4",
                params![server_id, track_id, pin_kind_str(kind), entity_id],
            )
            .map_err(map_db_err)?;
        Ok(changed as u32)
    }

    pub fn upsert_pending(
        &self,
        server_id: &str,
        track_id: &str,
        part_path: &str,
        expected_bytes: Option<u64>,
        downloaded_bytes: u64,
        now_ms: i64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "INSERT INTO downloads (
                    server_id, track_id, state, part_path, final_path, expected_bytes,
                    downloaded_bytes, sha256_hex, last_accessed_ms, completed_at_ms
                 ) VALUES (?1, ?2, 'queued', ?3, NULL, ?4, ?5, NULL, ?6, NULL)
                 ON CONFLICT(server_id, track_id) DO UPDATE SET
                    state = 'queued',
                    part_path = excluded.part_path,
                    final_path = NULL,
                    expected_bytes = excluded.expected_bytes,
                    downloaded_bytes = excluded.downloaded_bytes,
                    sha256_hex = NULL,
                    completed_at_ms = NULL",
                params![
                    server_id,
                    track_id,
                    part_path,
                    expected_bytes.map(|v| v as i64),
                    downloaded_bytes as i64,
                    now_ms
                ],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn mark_downloading(&self, server_id: &str, track_id: &str) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE downloads SET state = 'downloading'
                 WHERE server_id = ?1 AND track_id = ?2",
                params![server_id, track_id],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn update_progress(
        &self,
        server_id: &str,
        track_id: &str,
        downloaded_bytes: u64,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE downloads SET state = 'downloading', downloaded_bytes = ?3
                 WHERE server_id = ?1 AND track_id = ?2",
                params![server_id, track_id, downloaded_bytes as i64],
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
                params![
                    server_id,
                    track_id,
                    final_path,
                    bytes as i64,
                    sha256_hex,
                    now_ms
                ],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn mark_failed(
        &self,
        server_id: &str,
        track_id: &str,
        downloaded_bytes: Option<u64>,
    ) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE downloads
                 SET state = 'failed',
                     downloaded_bytes = COALESCE(?3, downloaded_bytes)
                 WHERE server_id = ?1 AND track_id = ?2",
                params![server_id, track_id, downloaded_bytes.map(|v| v as i64)],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn touch_download(&self, server_id: &str, track_id: &str, now_ms: i64) -> AppResult<()> {
        self.conn
            .execute(
                "UPDATE downloads SET last_accessed_ms = ?3
                 WHERE server_id = ?1 AND track_id = ?2 AND state = 'complete'",
                params![server_id, track_id, now_ms],
            )
            .map_err(map_db_err)?;
        Ok(())
    }

    pub fn list_for_server(&self, server_id: &str) -> AppResult<Vec<DownloadEntry>> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT d.server_id, d.track_id, d.state, d.part_path, d.final_path,
                        d.expected_bytes, d.downloaded_bytes, d.sha256_hex,
                        EXISTS (
                            SELECT 1 FROM download_pins p
                            WHERE p.server_id = d.server_id AND p.track_id = d.track_id
                        )
                 FROM downloads d
                 WHERE d.server_id = ?1
                 ORDER BY d.track_id ASC",
            )
            .map_err(map_db_err)?;
        let rows = stmt
            .query_map([server_id], |r| {
                Ok(DownloadEntry {
                    server_id: r.get(0)?,
                    track_id: r.get(1)?,
                    state: DownloadState::parse(r.get::<_, String>(2)?.as_str()),
                    part_path: r.get(3)?,
                    final_path: r.get(4)?,
                    expected_bytes: r.get::<_, Option<i64>>(5)?.map(|v| v.max(0) as u64),
                    downloaded_bytes: r.get::<_, i64>(6)?.max(0) as u64,
                    sha256_hex: r.get(7)?,
                    pinned: r.get::<_, i64>(8)? != 0,
                })
            })
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        Ok(rows)
    }

    pub fn remove_entry(
        &self,
        server_id: &str,
        track_id: &str,
    ) -> AppResult<Option<DownloadEntry>> {
        let entry = self
            .list_for_server(server_id)?
            .into_iter()
            .find(|entry| entry.track_id == track_id);
        if entry.is_some() {
            self.conn
                .execute(
                    "DELETE FROM downloads WHERE server_id = ?1 AND track_id = ?2",
                    params![server_id, track_id],
                )
                .map_err(map_db_err)?;
        }
        Ok(entry)
    }

    /// Removes every pin of one entity and deletes tracks that no longer have any pin.
    pub fn release_entity_pins(
        &self,
        server_id: &str,
        kind: PinKind,
        entity_id: &str,
    ) -> AppResult<u64> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT DISTINCT track_id FROM download_pins
                 WHERE server_id = ?1 AND pin_kind = ?2 AND pin_entity_id = ?3",
            )
            .map_err(map_db_err)?;
        let track_ids = stmt
            .query_map(params![server_id, pin_kind_str(kind), entity_id], |r| {
                r.get::<_, String>(0)
            })
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        self.conn
            .execute(
                "DELETE FROM download_pins
                 WHERE server_id = ?1 AND pin_kind = ?2 AND pin_entity_id = ?3",
                params![server_id, pin_kind_str(kind), entity_id],
            )
            .map_err(map_db_err)?;
        let mut removed = 0;
        for track_id in track_ids {
            if self.pin_count(server_id, &track_id)? == 0 {
                if let Some(entry) = self.remove_entry(server_id, &track_id)? {
                    remove_download_files(&entry);
                    removed += 1;
                }
            }
        }
        Ok(removed)
    }

    pub fn total_completed_bytes(&self) -> AppResult<u64> {
        self.conn
            .query_row(
                "SELECT COALESCE(SUM(downloaded_bytes), 0) FROM downloads WHERE state = 'complete'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .map(|v| v.max(0) as u64)
            .map_err(map_db_err)
    }

    /// Returns eviction candidates strictly excluding tracks with any active pin.
    pub fn unpinned_lru_candidates(
        &self,
        limit: usize,
    ) -> AppResult<Vec<(String, String, String, u64)>> {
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
                 ORDER BY d.last_accessed_ms ASC, d.track_id ASC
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

    /// Evicts unpinned completed downloads in LRU order until usage is at or below `cap_bytes`.
    pub fn evict_unpinned_to_cap(&self, cap_bytes: u64) -> AppResult<EvictionSummary> {
        let total = self.total_completed_bytes()?;
        if total <= cap_bytes {
            return Ok(EvictionSummary::default());
        }
        let candidates = self.unpinned_lru_candidates(10_000)?;
        let mut summary = EvictionSummary::default();
        let mut remaining = total;
        for (server_id, track_id, _final_path, bytes) in candidates {
            if remaining <= cap_bytes {
                break;
            }
            if let Some(entry) = self.remove_entry(&server_id, &track_id)? {
                remove_download_files(&entry);
                remaining = remaining.saturating_sub(bytes);
                summary.removed_tracks += 1;
                summary.freed_bytes += bytes;
            }
        }
        Ok(summary)
    }
}

impl DownloadEntry {
    pub fn ensure_deletable(&self) -> AppResult<()> {
        if self.pinned {
            return Err(AppError::new(
                ErrorCode::InvalidState,
                "download is pinned by an album or playlist",
                false,
            ));
        }
        Ok(())
    }
}
