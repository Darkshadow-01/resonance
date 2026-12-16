use std::collections::HashSet;

use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection};
use serde::{Deserialize, Serialize};

use super::albums::{map_album, AlbumRow};
use super::artists::map_artist;
use super::search::{
    build_fts_query, clamp_search_page, sanitize_fts_input, HasMoreFlags, SearchResultsPage,
    SearchSection,
};
use super::tracks::{map_track, TrackRow};
use crate::db::DbState;
use crate::error::{AppError, AppResult};

/// Lossless codecs/extensions matching `parseTrackAudioFormat` in
/// `src/lib/services/audioQuality.ts` (path extension, OpenSubsonic `suffix`, or
/// declared >16-bit / >48 kHz master depth).
const LOSSLESS_PATH_SQL: &str = "(
    LOWER(COALESCE(t.path, '')) LIKE '%.flac'
    OR LOWER(COALESCE(t.path, '')) LIKE '%.wav'
    OR LOWER(COALESCE(t.path, '')) LIKE '%.aiff'
    OR LOWER(COALESCE(t.path, '')) LIKE '%.aif'
    OR LOWER(COALESCE(t.path, '')) LIKE '%.alac'
    OR LOWER(COALESCE(t.path, '')) LIKE '%.dsf'
    OR LOWER(COALESCE(t.path, '')) LIKE '%.dff'
    OR LOWER(COALESCE(t.suffix, '')) IN ('flac', 'wav', 'aiff', 'aif', 'alac', 'dsf', 'dff', 'dsd')
    OR COALESCE(t.bit_depth, 0) > 16
)";

const DOWNLOADED_TRACK_SQL: &str = "EXISTS (
    SELECT 1 FROM track_downloads td
    WHERE td.server_id = t.server_id
      AND td.track_id = t.id
      AND td.status = 'completed'
)";

const TRACK_SELECT_JOINED: &str = "SELECT t.id, t.title, t.album, t.artist, t.track,
    COALESCE(t.year, al.year), t.genre, t.cover_art, t.size, t.duration, t.bit_rate,
    t.path, t.album_id, t.artist_id, t.starred, t.track_gain, t.album_gain,
    t.track_peak, t.album_peak, t.rating, t.bit_depth, t.sampling_rate,
    t.channel_count, t.suffix
    FROM tracks t
    LEFT JOIN albums al ON al.server_id = t.server_id AND al.id = t.album_id";

#[derive(Clone, Serialize, Debug)]
pub struct LocalMixDto {
    pub id: String,
    pub title: String,
    pub rule: String,
    pub tracks: Vec<TrackRow>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct DecadeCountDto {
    pub decade: i64,
    pub album_count: i64,
    pub cover_art: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct DiscoveryGenreDto {
    pub genre: String,
    pub album_count: i64,
    pub cover_art: Option<String>,
}

#[derive(Clone, Serialize, Debug)]
pub struct LocalDiscoveryDto {
    pub mixes: Vec<LocalMixDto>,
    pub forgotten_albums: Vec<AlbumRow>,
    pub decades: Vec<DecadeCountDto>,
    pub top_genres: Vec<DiscoveryGenreDto>,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct SmartFilterQueryDto {
    pub genre: Option<String>,
    pub min_year: Option<i32>,
    pub max_year: Option<i32>,
    #[serde(default)]
    pub favorites_only: bool,
    #[serde(default)]
    pub downloaded_only: bool,
    #[serde(default)]
    pub lossless_only: bool,
    pub limit: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct BrowseFacetsQueryDto {
    pub query: Option<String>,
    pub section: Option<String>,
    pub genre: Option<String>,
    pub decade: Option<i32>,
    #[serde(default)]
    pub lossless_only: bool,
    #[serde(default)]
    pub downloaded_only: bool,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

/// Full-library SQLite discovery payload (Rank 2): replaces client-side
/// N-album sampling so mixes, forgotten albums, decades, and top genres
/// reflect 100% of synced tracks and albums.
pub async fn get_local_discovery(db_state: &DbState) -> AppResult<LocalDiscoveryDto> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_local_discovery_inner(&conn, &sid)
}

pub(crate) fn get_local_discovery_inner(
    conn: &Connection,
    server_id: &str,
) -> AppResult<LocalDiscoveryDto> {
    let mut mixes = Vec::new();

    // 1. On Repeat: highest local play counts across the whole tracks table.
    let on_repeat_sql = format!(
        "{TRACK_SELECT_JOINED}
         WHERE t.server_id = ?1 AND t.play_count > 0
         ORDER BY t.play_count DESC, COALESCE(t.last_played_at, '') DESC, t.rowid DESC
         LIMIT 20"
    );
    let mut stmt = conn.prepare(&on_repeat_sql)?;
    let on_repeat: Vec<TrackRow> = stmt
        .query_map(rusqlite::params![server_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    if !on_repeat.is_empty() {
        mixes.push(LocalMixDto {
            id: "on_repeat".to_string(),
            title: "On Repeat".to_string(),
            rule: "Ranked from your highest local play counts".to_string(),
            tracks: on_repeat,
        });
    }

    // 2. Deep Cuts & Rediscover: favorites not in the 10 most recent plays,
    // falling back to unplayed tracks across the full synced library.
    let forgotten_favs_sql = format!(
        "{TRACK_SELECT_JOINED}
         WHERE t.server_id = ?1
           AND t.starred IS NOT NULL
           AND t.id NOT IN (
               SELECT id FROM tracks
               WHERE server_id = ?1 AND last_played_at IS NOT NULL
               ORDER BY last_played_at DESC, rowid DESC
               LIMIT 10
           )
         ORDER BY COALESCE(t.play_count, 0) ASC, RANDOM()
         LIMIT 20"
    );
    let mut stmt = conn.prepare(&forgotten_favs_sql)?;
    let forgotten_favs: Vec<TrackRow> = stmt
        .query_map(rusqlite::params![server_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;

    let (forgotten_tracks, forgotten_rule) = if forgotten_favs.len() >= 3 {
        (
            forgotten_favs,
            "Favorites you have not played recently".to_string(),
        )
    } else {
        let mut combined = forgotten_favs;
        let seen: HashSet<String> = combined.iter().map(|t| t.id.clone()).collect();
        let remaining = 20usize.saturating_sub(combined.len());
        if remaining > 0 {
            let unplayed_sql = format!(
                "{TRACK_SELECT_JOINED}
                 WHERE t.server_id = ?1 AND t.play_count = 0
                 ORDER BY RANDOM()
                 LIMIT ?2"
            );
            let mut stmt = conn.prepare(&unplayed_sql)?;
            let extra = stmt
                .query_map(
                    rusqlite::params![server_id, (remaining + seen.len()) as i64],
                    map_track,
                )?
                .collect::<Result<Vec<_>, _>>()?;
            for tr in extra {
                if !seen.contains(&tr.id) && combined.len() < 20 {
                    combined.push(tr);
                }
            }
        }
        (
            combined,
            "Unplayed tracks resting in your synced library".to_string(),
        )
    };
    if !forgotten_tracks.is_empty() {
        mixes.push(LocalMixDto {
            id: "forgotten_favorites".to_string(),
            title: "Deep Cuts & Rediscover".to_string(),
            rule: forgotten_rule,
            tracks: forgotten_tracks,
        });
    }

    // 3. Library Shuffle: full-catalog random sample + real distinct album count.
    let album_count: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT album_id) FROM tracks WHERE server_id = ?1 AND album_id IS NOT NULL",
        rusqlite::params![server_id],
        |r| r.get(0),
    )?;
    let shuffle_sql = format!(
        "{TRACK_SELECT_JOINED}
         WHERE t.server_id = ?1
         ORDER BY RANDOM()
         LIMIT 25"
    );
    let mut stmt = conn.prepare(&shuffle_sql)?;
    let shuffle_tracks: Vec<TrackRow> = stmt
        .query_map(rusqlite::params![server_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    if !shuffle_tracks.is_empty() {
        let count_display = album_count.max(1);
        mixes.push(LocalMixDto {
            id: "library_shuffle".to_string(),
            title: "Library Shuffle".to_string(),
            rule: format!("Sampled across {count_display} synced albums"),
            tracks: shuffle_tracks,
        });
    }

    // 4. Forgotten Albums: albums played longest ago or completely unplayed.
    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.artist, a.artist_id, a.song_count, a.duration,
                a.created, a.cover_art, a.year, a.genre, a.starred, a.rating
         FROM albums a
         LEFT JOIN (
             SELECT album_id, MAX(last_played_at) AS lp
             FROM tracks
             WHERE server_id = ?1
             GROUP BY album_id
         ) p ON p.album_id = a.id
         WHERE a.server_id = ?1
         ORDER BY CASE WHEN p.lp IS NULL THEN 0 ELSE 1 END ASC, p.lp ASC, a.created ASC, a.rowid ASC
         LIMIT 12",
    )?;
    let forgotten_albums: Vec<AlbumRow> = stmt
        .query_map(rusqlite::params![server_id], map_album)?
        .collect::<Result<Vec<_>, _>>()?;

    // 5. Decades across all albums in library.
    let mut stmt = conn.prepare(
        "SELECT (year / 10) * 10 AS decade, COUNT(*) AS album_count, MAX(cover_art)
         FROM albums
         WHERE server_id = ?1 AND year IS NOT NULL AND year >= 1900
         GROUP BY decade
         ORDER BY decade DESC",
    )?;
    let decades: Vec<DecadeCountDto> = stmt
        .query_map(rusqlite::params![server_id], |row| {
            Ok(DecadeCountDto {
                decade: row.get(0)?,
                album_count: row.get(1)?,
                cover_art: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // 6. Top Genres across all albums in library.
    let mut stmt = conn.prepare(
        "SELECT genre, COUNT(*) AS album_count, MAX(cover_art)
         FROM albums
         WHERE server_id = ?1 AND genre IS NOT NULL AND TRIM(genre) != ''
         GROUP BY genre
         ORDER BY album_count DESC, genre COLLATE NOCASE ASC
         LIMIT 12",
    )?;
    let top_genres: Vec<DiscoveryGenreDto> = stmt
        .query_map(rusqlite::params![server_id], |row| {
            Ok(DiscoveryGenreDto {
                genre: row.get(0)?,
                album_count: row.get(1)?,
                cover_art: row.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(LocalDiscoveryDto {
        mixes,
        forgotten_albums,
        decades,
        top_genres,
    })
}

/// Evaluate a Smart Filter directly in SQLite over 100% of synced tracks.
pub async fn query_smart_filter_tracks(
    filter: SmartFilterQueryDto,
    db_state: &DbState,
) -> AppResult<Vec<TrackRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    query_smart_filter_tracks_inner(&conn, &sid, &filter)
}

pub(crate) fn query_smart_filter_tracks_inner(
    conn: &Connection,
    server_id: &str,
    filter: &SmartFilterQueryDto,
) -> AppResult<Vec<TrackRow>> {
    let mut clauses: Vec<String> = vec!["t.server_id = ?".to_string()];
    let mut params: Vec<Value> = vec![Value::Text(server_id.to_string())];

    if let Some(genre) = filter
        .genre
        .as_deref()
        .map(str::trim)
        .filter(|g| !g.is_empty())
    {
        clauses.push("LOWER(COALESCE(t.genre, al.genre, '')) LIKE ?".to_string());
        params.push(Value::Text(format!("%{}%", genre.to_lowercase())));
    }
    if let Some(min_year) = filter.min_year {
        clauses.push("COALESCE(t.year, al.year) >= ?".to_string());
        params.push(Value::Integer(i64::from(min_year)));
    }
    if let Some(max_year) = filter.max_year {
        clauses.push("COALESCE(t.year, al.year) <= ?".to_string());
        params.push(Value::Integer(i64::from(max_year)));
    }
    if filter.favorites_only {
        clauses.push("t.starred IS NOT NULL".to_string());
    }
    if filter.downloaded_only {
        clauses.push(DOWNLOADED_TRACK_SQL.to_string());
    }
    if filter.lossless_only {
        clauses.push(LOSSLESS_PATH_SQL.to_string());
    }

    let limit = filter.limit.unwrap_or(50).clamp(1, 200) as i64;
    params.push(Value::Integer(limit));

    let sql = format!(
        "{TRACK_SELECT_JOINED}
         WHERE {}
         ORDER BY CASE WHEN t.starred IS NOT NULL THEN 0 ELSE 1 END ASC,
                  t.play_count DESC,
                  COALESCE(t.album, '') COLLATE NOCASE ASC,
                  COALESCE(t.track, 0) ASC,
                  t.title COLLATE NOCASE ASC
         LIMIT ?",
        clauses.join(" AND ")
    );

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params_from_iter(params), map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Distinct decades `(year / 10) * 10` across all synced albums and tracks,
/// sorted newest decade first.
pub async fn get_library_decades(db_state: &DbState) -> AppResult<Vec<i64>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_library_decades_inner(&conn, &sid)
}

pub(crate) fn get_library_decades_inner(conn: &Connection, server_id: &str) -> AppResult<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT (y / 10) * 10 AS decade FROM (
             SELECT year AS y FROM albums WHERE server_id = ?1 AND year IS NOT NULL AND year >= 1900
             UNION
             SELECT COALESCE(t.year, al.year) AS y
             FROM tracks t
             LEFT JOIN albums al ON al.server_id = t.server_id AND al.id = t.album_id
             WHERE t.server_id = ?1 AND COALESCE(t.year, al.year) IS NOT NULL AND COALESCE(t.year, al.year) >= 1900
         )
         ORDER BY decade DESC",
    )?;
    let decades = stmt
        .query_map(rusqlite::params![server_id], |r| r.get(0))?
        .collect::<Result<Vec<i64>, _>>()?;
    Ok(decades)
}

fn fetch_facet_page<T>(
    conn: &Connection,
    sql: &str,
    params: Vec<Value>,
    map: fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    page_limit: u64,
) -> AppResult<(Vec<T>, bool)> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows: Vec<T> = stmt
        .query_map(params_from_iter(params), map)?
        .collect::<Result<Vec<_>, _>>()?;
    let has_more = rows.len() as u64 > page_limit;
    if has_more {
        rows.truncate(page_limit as usize);
    }
    Ok((rows, has_more))
}

/// Full-library faceted search & empty-query browsing across all synced
/// artists, albums, and tracks with exact `limit + 1` pagination.
pub fn browse_library_facets(
    params: BrowseFacetsQueryDto,
    db_state: &DbState,
) -> AppResult<SearchResultsPage> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    browse_library_facets_inner(&conn, &sid, &params)
}

/// The SQL facet rules, exposed for the cross-language conformance test in
/// `tests/facet_conformance.rs`. Shell callers go through
/// `browse_library_facets`, which adds the reader lock and server id.
pub fn browse_library_facets_inner(
    conn: &Connection,
    server_id: &str,
    params: &BrowseFacetsQueryDto,
) -> AppResult<SearchResultsPage> {
    let section = match params.section.as_deref() {
        None => SearchSection::All,
        Some(value) => SearchSection::parse(value)?,
    };
    let (page_limit, offset) = clamp_search_page(params.limit, params.offset);
    let fetch = (page_limit + 1) as i64;
    let offset = offset as i64;

    let raw_query = params.query.as_deref().unwrap_or("");
    let sanitized = sanitize_fts_input(raw_query);
    let has_query = !sanitized.is_empty();
    let genre = params
        .genre
        .as_deref()
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(str::to_lowercase);
    let decade_bounds = params.decade.map(|d| {
        let start = i64::from((d / 10) * 10);
        (start, start + 9)
    });

    if !has_query
        && genre.is_none()
        && decade_bounds.is_none()
        && !params.lossless_only
        && !params.downloaded_only
    {
        return Ok(SearchResultsPage::empty());
    }

    let fts_pair = has_query.then(|| build_fts_query(&sanitized));

    // Helper for shared track existence predicates used on Artist & Album filtering.
    let push_track_facets =
        |clauses: &mut Vec<String>, bind: &mut Vec<Value>, include_genre: bool| {
            if include_genre {
                if let Some(ref g) = genre {
                    clauses.push("LOWER(COALESCE(t.genre, al.genre, '')) = ?".to_string());
                    bind.push(Value::Text(g.clone()));
                }
            }
            if let Some((min_y, max_y)) = decade_bounds {
                clauses.push("COALESCE(t.year, al.year) BETWEEN ? AND ?".to_string());
                bind.push(Value::Integer(min_y));
                bind.push(Value::Integer(max_y));
            }
            if params.downloaded_only {
                clauses.push(DOWNLOADED_TRACK_SQL.to_string());
            }
            if params.lossless_only {
                clauses.push(LOSSLESS_PATH_SQL.to_string());
            }
        };

    // --- Artists ---
    let (artists, has_more_artists) = if section.wants(SearchSection::Artists) {
        let mut bind: Vec<Value> = vec![Value::Text(server_id.to_string())];
        let mut clauses: Vec<String> = vec!["a.server_id = ?".to_string()];

        let from = if let Some((ref match_expr, _)) = fts_pair {
            clauses.push("artists_fts MATCH ?".to_string());
            bind.push(Value::Text(match_expr.clone()));
            "FROM artists_fts f JOIN artists a ON a.server_id = f.server_id AND a.id = f.id"
        } else {
            "FROM artists a"
        };

        if genre.is_some()
            || decade_bounds.is_some()
            || params.downloaded_only
            || params.lossless_only
        {
            let mut sub_clauses: Vec<String> = vec![
                "t.server_id = a.server_id".to_string(),
                "t.artist_id = a.id".to_string(),
            ];
            push_track_facets(&mut sub_clauses, &mut bind, true);
            clauses.push(format!(
                "EXISTS (
                    SELECT 1 FROM tracks t
                    LEFT JOIN albums al ON al.server_id = t.server_id AND al.id = t.album_id
                    WHERE {}
                )",
                sub_clauses.join(" AND ")
            ));
        }

        let order = if let Some((_, ref boost_expr)) = fts_pair {
            bind.push(Value::Text(boost_expr.clone()));
            "ORDER BY (f.rowid IN (SELECT rowid FROM artists_fts WHERE artists_fts MATCH ?)) DESC,
                      bm25(artists_fts, 1.0, 1.0, 10.0) ASC,
                      f.rowid ASC"
        } else {
            "ORDER BY a.name COLLATE NOCASE ASC, a.rowid ASC"
        };

        bind.push(Value::Integer(fetch));
        bind.push(Value::Integer(offset));

        let sql = format!(
            "SELECT a.id, a.name, a.album_count, a.cover_art, a.starred
             {from}
             WHERE {}
             {order}
             LIMIT ? OFFSET ?",
            clauses.join(" AND ")
        );
        fetch_facet_page(conn, &sql, bind, map_artist, page_limit)?
    } else {
        (Vec::new(), false)
    };

    // --- Albums ---
    let (albums, has_more_albums) = if section.wants(SearchSection::Albums) {
        let mut bind: Vec<Value> = vec![Value::Text(server_id.to_string())];
        let mut clauses: Vec<String> = vec!["a.server_id = ?".to_string()];

        let from = if let Some((ref match_expr, _)) = fts_pair {
            clauses.push("albums_fts MATCH ?".to_string());
            bind.push(Value::Text(match_expr.clone()));
            "FROM albums_fts f JOIN albums a ON a.server_id = f.server_id AND a.id = f.id"
        } else {
            "FROM albums a"
        };

        if let Some(ref g) = genre {
            clauses.push("LOWER(COALESCE(a.genre, '')) = ?".to_string());
            bind.push(Value::Text(g.clone()));
        }
        if let Some((min_y, max_y)) = decade_bounds {
            clauses.push("a.year BETWEEN ? AND ?".to_string());
            bind.push(Value::Integer(min_y));
            bind.push(Value::Integer(max_y));
        }
        if params.downloaded_only || params.lossless_only {
            let mut sub_clauses: Vec<String> = vec![
                "t.server_id = a.server_id".to_string(),
                "t.album_id = a.id".to_string(),
            ];
            if params.downloaded_only {
                sub_clauses.push(DOWNLOADED_TRACK_SQL.to_string());
            }
            if params.lossless_only {
                sub_clauses.push(LOSSLESS_PATH_SQL.to_string());
            }
            clauses.push(format!(
                "EXISTS (SELECT 1 FROM tracks t WHERE {})",
                sub_clauses.join(" AND ")
            ));
        }

        let order = if let Some((_, ref boost_expr)) = fts_pair {
            bind.push(Value::Text(boost_expr.clone()));
            "ORDER BY (f.rowid IN (SELECT rowid FROM albums_fts WHERE albums_fts MATCH ?)) DESC,
                      bm25(albums_fts, 1.0, 1.0, 10.0, 5.0, 2.0) ASC,
                      f.rowid ASC"
        } else {
            "ORDER BY a.created DESC, a.rowid DESC"
        };

        bind.push(Value::Integer(fetch));
        bind.push(Value::Integer(offset));

        let sql = format!(
            "SELECT a.id, a.name, a.artist, a.artist_id, a.song_count, a.duration,
                    a.created, a.cover_art, a.year, a.genre, a.starred, a.rating
             {from}
             WHERE {}
             {order}
             LIMIT ? OFFSET ?",
            clauses.join(" AND ")
        );
        fetch_facet_page(conn, &sql, bind, map_album, page_limit)?
    } else {
        (Vec::new(), false)
    };

    // --- Tracks ---
    let (tracks, has_more_tracks) = if section.wants(SearchSection::Tracks) {
        let mut bind: Vec<Value> = vec![Value::Text(server_id.to_string())];
        let mut clauses: Vec<String> = vec!["t.server_id = ?".to_string()];

        let from = if let Some((ref match_expr, _)) = fts_pair {
            clauses.push("tracks_fts MATCH ?".to_string());
            bind.push(Value::Text(match_expr.clone()));
            "FROM tracks_fts f
             JOIN tracks t ON t.server_id = f.server_id AND t.id = f.id
             LEFT JOIN albums al ON al.server_id = t.server_id AND al.id = t.album_id"
        } else {
            "FROM tracks t
             LEFT JOIN albums al ON al.server_id = t.server_id AND al.id = t.album_id"
        };

        push_track_facets(&mut clauses, &mut bind, true);

        let order = if let Some((_, ref boost_expr)) = fts_pair {
            bind.push(Value::Text(boost_expr.clone()));
            "ORDER BY (f.rowid IN (SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?)) DESC,
                      bm25(tracks_fts, 1.0, 1.0, 10.0, 5.0, 3.0, 1.0) ASC,
                      f.rowid ASC"
        } else {
            "ORDER BY COALESCE(t.album, '') COLLATE NOCASE ASC, COALESCE(t.track, 0) ASC, t.title COLLATE NOCASE ASC, t.rowid ASC"
        };

        bind.push(Value::Integer(fetch));
        bind.push(Value::Integer(offset));

        let sql = format!(
            "SELECT t.id, t.title, t.album, t.artist, t.track,
                    COALESCE(t.year, al.year), t.genre, t.cover_art, t.size,
                    t.duration, t.bit_rate, t.path, t.album_id, t.artist_id,
                    t.starred, t.track_gain, t.album_gain, t.track_peak,
                    t.album_peak, t.rating, t.bit_depth, t.sampling_rate,
                    t.channel_count, t.suffix
             {from}
             WHERE {}
             {order}
             LIMIT ? OFFSET ?",
            clauses.join(" AND ")
        );
        fetch_facet_page(conn, &sql, bind, map_track, page_limit)?
    } else {
        (Vec::new(), false)
    };

    Ok(SearchResultsPage {
        artists,
        albums,
        tracks,
        has_more: HasMoreFlags {
            artists: has_more_artists,
            albums: has_more_albums,
            tracks: has_more_tracks,
        },
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db::in_memory_db;

    fn seed_catalog(conn: &Connection) {
        conn.execute_batch(
            "INSERT INTO artists (server_id, id, name, album_count) VALUES
                ('srv', 'ar-1', 'Tidal Echoes', 1),
                ('srv', 'ar-2', 'Neon Drift', 1),
                ('srv', 'ar-3', 'Oak & String', 1);
             INSERT INTO albums (server_id, id, name, artist, artist_id, song_count, duration, created, year, genre, cover_art) VALUES
                ('srv', 'al-1', 'Low Tide', 'Tidal Echoes', 'ar-1', 2, 420, '2024-01-01', 2021, 'Ambient', 'ca-1'),
                ('srv', 'al-2', 'VHS Rain', 'Neon Drift', 'ar-2', 1, 210, '2019-06-01', 1998, 'Electronic', 'ca-2'),
                ('srv', 'al-3', 'Winter Hearth', 'Oak & String', 'ar-3', 1, 240, '2020-02-01', 2015, 'Folk', 'ca-3');
             INSERT INTO tracks (server_id, id, title, album, artist, track, year, genre, duration, path, album_id, artist_id, starred, play_count, last_played_at) VALUES
                ('srv', 'tr-1', 'Driftwood', 'Low Tide', 'Tidal Echoes', 1, 2021, 'Ambient', 210, '/music/driftwood.flac', 'al-1', 'ar-1', '2025-01-01', 5, '2026-01-01 10:00:00'),
                ('srv', 'tr-2', 'Harbor Fog', 'Low Tide', 'Tidal Echoes', 2, NULL, 'Ambient', 210, '/music/harbor.flac', 'al-1', 'ar-1', '2025-01-01', 0, NULL),
                ('srv', 'tr-3', 'Neon Dusk', 'VHS Rain', 'Neon Drift', 1, 1998, 'Electronic', 210, '/music/neon.m4a', 'al-2', 'ar-2', NULL, 2, '2026-01-02 10:00:00'),
                ('srv', 'tr-4', 'Cedar Smoke', 'Winter Hearth', 'Oak & String', 1, 2015, 'Folk', 240, '/music/cedar.ogg', 'al-3', 'ar-3', '2024-01-01', 0, NULL);
             INSERT INTO track_downloads (server_id, track_id, file_path, file_size, downloaded_at, status) VALUES
                ('srv', 'tr-1', '/dl/tr-1.flac', 2048, '2026-01-01', 'completed');",
        )
        .unwrap();
    }

    #[test]
    fn local_discovery_aggregates_full_catalog_without_album_cap() {
        let conn = in_memory_db();
        seed_catalog(&conn);
        // Add 25 extra albums + tracks beyond any client 10-album cap.
        for i in 10..35 {
            conn.execute(
                "INSERT INTO albums (server_id, id, name, artist, artist_id, song_count, duration, created, year, genre)
                 VALUES ('srv', ?1, ?2, 'Oak & String', 'ar-3', 1, 180, '2024-05-01', 2022, 'Ambient')",
                rusqlite::params![format!("al-{i}"), format!("Extra {i}")],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO tracks (server_id, id, title, album, artist, track, year, genre, duration, path, album_id, artist_id)
                 VALUES ('srv', ?1, ?2, ?3, 'Oak & String', 1, 2022, 'Ambient', 180, '/music/ex.flac', ?4, 'ar-3')",
                rusqlite::params![format!("tr-{i}"), format!("Song {i}"), format!("Extra {i}"), format!("al-{i}")],
            )
            .unwrap();
        }

        let disc = get_local_discovery_inner(&conn, "srv").unwrap();
        let on_repeat = disc.mixes.iter().find(|m| m.id == "on_repeat").unwrap();
        assert_eq!(on_repeat.tracks[0].id, "tr-1");
        let shuffle = disc
            .mixes
            .iter()
            .find(|m| m.id == "library_shuffle")
            .unwrap();
        assert!(shuffle.rule.contains("28 synced albums"));
        assert!(!disc.forgotten_albums.is_empty());
        assert_eq!(disc.decades[0].decade, 2020);
        assert_eq!(disc.top_genres[0].genre, "Ambient");
    }

    #[test]
    fn smart_filter_evaluates_lossless_downloaded_year_and_favorites_in_sql() {
        let conn = in_memory_db();
        seed_catalog(&conn);

        let all_lossless = query_smart_filter_tracks_inner(
            &conn,
            "srv",
            &SmartFilterQueryDto {
                lossless_only: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(all_lossless.len(), 2);
        assert!(all_lossless
            .iter()
            .all(|t| t.path.as_deref().unwrap().ends_with(".flac")));

        let downloaded_ambient = query_smart_filter_tracks_inner(
            &conn,
            "srv",
            &SmartFilterQueryDto {
                genre: Some("Ambient".into()),
                min_year: Some(2020),
                downloaded_only: true,
                favorites_only: true,
                lossless_only: true,
                limit: Some(20),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(downloaded_ambient.len(), 1);
        assert_eq!(downloaded_ambient[0].id, "tr-1");

        // Inherits album year via COALESCE(t.year, al.year)
        let yr_2021 = query_smart_filter_tracks_inner(
            &conn,
            "srv",
            &SmartFilterQueryDto {
                min_year: Some(2021),
                max_year: Some(2021),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(yr_2021.len(), 2);
    }

    #[test]
    fn browse_facets_works_with_empty_query_and_combined_search() {
        let conn = in_memory_db();
        seed_catalog(&conn);

        // Empty query + empty facets -> empty result page
        let idle =
            browse_library_facets_inner(&conn, "srv", &BrowseFacetsQueryDto::default()).unwrap();
        assert!(idle.tracks.is_empty() && idle.albums.is_empty() && idle.artists.is_empty());

        // Empty query + losslessOnly -> lossless tracks + albums + artists across whole library
        let lossless = browse_library_facets_inner(
            &conn,
            "srv",
            &BrowseFacetsQueryDto {
                lossless_only: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(lossless.tracks.len(), 2);
        assert_eq!(lossless.albums.len(), 1);
        assert_eq!(lossless.albums[0].id, "al-1");
        assert_eq!(lossless.artists.len(), 1);
        assert_eq!(lossless.artists[0].id, "ar-1");

        // Empty query + decade 1990s -> Electronic 1998 album + track
        let nineties = browse_library_facets_inner(
            &conn,
            "srv",
            &BrowseFacetsQueryDto {
                decade: Some(1990),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(nineties.albums.len(), 1);
        assert_eq!(nineties.albums[0].id, "al-2");
        assert_eq!(nineties.tracks.len(), 1);
        assert_eq!(nineties.tracks[0].id, "tr-3");
    }
}
