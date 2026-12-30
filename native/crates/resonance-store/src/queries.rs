use crate::db::map_db_err;
use resonance_domain::{
    Album, AppResult, AudioCodec, DetectedCapabilities, Page, PageCursor, ReplayGainMetadata, Track,
};
use rusqlite::{params, Connection, OptionalExtension, Row};

fn codec_from_store_name(name: &str) -> AudioCodec {
    match name {
        "flac" => AudioCodec::Flac,
        "alac" => AudioCodec::Alac,
        "wav" => AudioCodec::Wav,
        "aac" => AudioCodec::Aac,
        "mp3" => AudioCodec::Mp3,
        "oggvorbis" => AudioCodec::OggVorbis,
        "opus" => AudioCodec::Opus,
        _ => AudioCodec::Unknown,
    }
}

const TRACK_SELECT: &str = "SELECT id, server_id, title, artist, artist_id, album, album_id,
        track_number, disc_number, year, genre, duration_ms, cover_art_id,
        codec, bitrate_kbps, sample_rate_hz, bit_depth, channels,
        file_size_bytes, starred_at_ms, rating,
        rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, checksum_sha256
 FROM tracks";

fn row_to_track(r: &Row<'_>) -> rusqlite::Result<Track> {
    let codec_name: String = r.get(13)?;
    Ok(Track {
        id: r.get(0)?,
        server_id: r.get(1)?,
        title: r.get(2)?,
        artist: r.get(3)?,
        artist_id: r.get(4)?,
        album: r.get(5)?,
        album_id: r.get(6)?,
        track_number: r.get::<_, Option<i64>>(7)?.map(|v| v as u32),
        disc_number: r.get::<_, Option<i64>>(8)?.map(|v| v as u32),
        year: r.get(9)?,
        genre: r.get(10)?,
        duration_ms: r.get::<_, i64>(11)?.max(0) as u64,
        cover_art_id: r.get(12)?,
        codec: codec_from_store_name(&codec_name),
        bitrate_kbps: r.get::<_, Option<i64>>(14)?.map(|v| v as u32),
        sample_rate_hz: r.get::<_, Option<i64>>(15)?.map(|v| v as u32),
        bit_depth: r.get::<_, Option<i64>>(16)?.map(|v| v as u8),
        channels: r.get::<_, Option<i64>>(17)?.map(|v| v as u8),
        file_size_bytes: r.get::<_, Option<i64>>(18)?.map(|v| v as u64),
        starred_at_ms: r.get(19)?,
        rating: r.get::<_, Option<i64>>(20)?.map(|v| v as u8),
        replay_gain: ReplayGainMetadata {
            track_gain_db: r.get(21)?,
            track_peak: r.get(22)?,
            album_gain_db: r.get(23)?,
            album_peak: r.get(24)?,
        },
        checksum_sha256: r.get(25)?,
    })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct LibraryCounts {
    pub artists: u64,
    pub albums: u64,
    pub tracks: u64,
    pub playlists: u64,
    pub downloads: u64,
}

pub struct LibraryReader<'a> {
    conn: &'a Connection,
}

impl<'a> LibraryReader<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    pub fn counts(&self, server_id: &str) -> AppResult<LibraryCounts> {
        let count = |table: &str| -> AppResult<u64> {
            let sql = format!("SELECT COUNT(*) FROM {table} WHERE server_id = ?1");
            self.conn
                .query_row(&sql, [server_id], |r| r.get::<_, i64>(0))
                .map(|v| v.max(0) as u64)
                .map_err(map_db_err)
        };
        Ok(LibraryCounts {
            artists: count("artists")?,
            albums: count("albums")?,
            tracks: count("tracks")?,
            playlists: count("playlists")?,
            downloads: self
                .conn
                .query_row(
                    "SELECT COUNT(*) FROM downloads WHERE server_id = ?1 AND state = 'complete'",
                    [server_id],
                    |r| r.get::<_, i64>(0),
                )
                .map(|v| v.max(0) as u64)
                .map_err(map_db_err)?,
        })
    }

    pub fn server_capabilities(&self, server_id: &str) -> AppResult<Option<DetectedCapabilities>> {
        let row: Option<(i64, String)> = self
            .conn
            .query_row(
                "SELECT open_subsonic, capabilities_json FROM servers WHERE id = ?1",
                [server_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(map_db_err)?;
        let Some((open_subsonic, capabilities_json)) = row else {
            return Ok(None);
        };
        let mut caps =
            serde_json::from_str::<DetectedCapabilities>(&capabilities_json).unwrap_or_default();
        caps.open_subsonic = open_subsonic != 0;
        Ok(Some(caps))
    }

    pub fn server_allow_insecure(&self, server_id: &str) -> AppResult<bool> {
        let value: Option<i64> = self
            .conn
            .query_row(
                "SELECT allow_insecure FROM servers WHERE id = ?1",
                [server_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_db_err)?;
        Ok(value.unwrap_or(0) != 0)
    }

    pub fn setting(&self, key: &str) -> AppResult<Option<String>> {
        self.conn
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                [key],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_db_err)
    }

    pub fn track(&self, server_id: &str, track_id: &str) -> AppResult<Option<Track>> {
        let sql = format!("{TRACK_SELECT} WHERE server_id = ?1 AND id = ?2");
        let row = self
            .conn
            .query_row(&sql, params![server_id, track_id], row_to_track)
            .optional()
            .map_err(map_db_err)?;
        Ok(row)
    }

    pub fn album_tracks(&self, server_id: &str, album_id: &str) -> AppResult<Vec<Track>> {
        let sql = format!(
            "{TRACK_SELECT} WHERE server_id = ?1 AND album_id = ?2
             ORDER BY COALESCE(disc_number, 0), COALESCE(track_number, 0), id"
        );
        let mut stmt = self.conn.prepare_cached(&sql).map_err(map_db_err)?;
        let rows = stmt
            .query_map(params![server_id, album_id], row_to_track)
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        Ok(rows)
    }

    pub fn album(&self, server_id: &str, album_id: &str) -> AppResult<Option<Album>> {
        let row = self
            .conn
            .query_row(
                "SELECT id, server_id, name, sort_name, artist, artist_id, year, genre,
                        track_count, duration_ms, cover_art_id, starred_at_ms, created_at_ms
                 FROM albums WHERE server_id = ?1 AND id = ?2",
                params![server_id, album_id],
                |r| {
                    Ok(Album {
                        id: r.get(0)?,
                        server_id: r.get(1)?,
                        name: r.get(2)?,
                        artist: r.get(4)?,
                        artist_id: r.get(5)?,
                        year: r.get(6)?,
                        genre: r.get(7)?,
                        track_count: r.get::<_, i64>(8)? as u32,
                        duration_ms: r.get::<_, i64>(9)? as u64,
                        cover_art_id: r.get(10)?,
                        starred_at_ms: r.get(11)?,
                        created_at_ms: r.get(12)?,
                    })
                },
            )
            .optional()
            .map_err(map_db_err)?;
        Ok(row)
    }

    /// Keyset-paginated albums query. Never loads giant catalogs into memory.
    pub fn albums_page(
        &self,
        server_id: &str,
        limit: usize,
        cursor: Option<&PageCursor>,
    ) -> AppResult<Page<Album>> {
        let fetch = limit.clamp(1, 200) + 1;
        let (after_name, after_id) = match cursor {
            Some(c) => (c.sort_value.as_str(), c.tie_breaker_id.as_str()),
            None => ("", ""),
        };

        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT id, server_id, name, sort_name, artist, artist_id, year, genre,
                        track_count, duration_ms, cover_art_id, starred_at_ms, created_at_ms
                 FROM albums
                 WHERE server_id = ?1
                   AND (sort_name > ?2 OR (sort_name = ?2 AND id > ?3))
                 ORDER BY sort_name ASC, id ASC
                 LIMIT ?4",
            )
            .map_err(map_db_err)?;

        let mut rows = stmt
            .query_map(
                params![server_id, after_name, after_id, fetch as i64],
                |r| {
                    let sort_name: String = r.get(3)?;
                    Ok((
                        sort_name,
                        Album {
                            id: r.get(0)?,
                            server_id: r.get(1)?,
                            name: r.get(2)?,
                            artist: r.get(4)?,
                            artist_id: r.get(5)?,
                            year: r.get(6)?,
                            genre: r.get(7)?,
                            track_count: r.get::<_, i64>(8)? as u32,
                            duration_ms: r.get::<_, i64>(9)? as u64,
                            cover_art_id: r.get(10)?,
                            starred_at_ms: r.get(11)?,
                            created_at_ms: r.get(12)?,
                        },
                    ))
                },
            )
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;

        let has_more = rows.len() > limit.clamp(1, 200);
        if has_more {
            rows.pop();
        }
        let next_cursor = if has_more {
            rows.last().map(|(sort_name, al)| PageCursor {
                sort_value: sort_name.clone(),
                tie_breaker_id: al.id.clone(),
            })
        } else {
            None
        };

        Ok(Page {
            items: rows.into_iter().map(|(_, al)| al).collect(),
            next_cursor,
            total_estimate: None,
        })
    }

    /// FTS5 prefix search across artists, albums, tracks, and playlists.
    pub fn search_ids(
        &self,
        server_id: &str,
        query: &str,
        limit: usize,
    ) -> AppResult<Vec<(String, String)>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        // Safe FTS5 prefix query: strip quotes to prevent syntax injection.
        let escaped = trimmed.replace('"', "");
        let fts_query = format!("\"{escaped}\"*");
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT entity_kind, entity_id FROM fts_library
                 WHERE server_id = ?1 AND fts_library MATCH ?2
                 ORDER BY rank
                 LIMIT ?3",
            )
            .map_err(map_db_err)?;
        let rows = stmt
            .query_map(
                params![server_id, fts_query, limit.clamp(1, 100) as i64],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .map_err(map_db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        Ok(rows)
    }
}
