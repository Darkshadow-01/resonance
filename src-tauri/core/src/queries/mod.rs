mod albums;
mod artists;
mod comforts;
mod discovery;
mod playlists;
mod search;
pub mod sort;
mod tracks;

pub use albums::*;
pub use artists::*;
pub use comforts::*;
pub use discovery::*;
pub use playlists::*;
pub use search::*;
pub use tracks::*;

use crate::db::DbState;
use crate::error::AppResult;
use serde::Serialize;

use self::albums::map_album;
use self::artists::map_artist;
use self::tracks::map_track;

/// Bound for list commands whose callers cannot page (no args over IPC):
/// generous, but never "the whole library".
pub(crate) const LIST_PAGE_MAX: u64 = 500;
/// Default page for callers that *can* page (they pass `limit`/`offset`).
pub(crate) const LIST_PAGE_DEFAULT: u64 = 100;

#[derive(Serialize, Debug)]
pub struct EntityResults {
    pub artists: Vec<artists::ArtistRow>,
    pub albums: Vec<albums::AlbumRow>,
    pub tracks: Vec<tracks::TrackRow>,
}

/// `SELECT … WHERE` fragments for the starred lists. [`starred_sql`]
/// appends the allowlisted `ORDER BY` + bound, so the default path and every
/// explicitly-sorted path share one statement shape.
pub(crate) const STARRED_ARTISTS_FROM: &str = "SELECT id, name, album_count, cover_art, starred FROM artists WHERE server_id = ?1 AND starred IS NOT NULL";

pub(crate) const STARRED_ALBUMS_FROM: &str = "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred, rating FROM albums WHERE server_id = ?1 AND starred IS NOT NULL";

pub(crate) const STARRED_TRACKS_FROM: &str = "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix FROM tracks WHERE server_id = ?1 AND starred IS NOT NULL";

/// Default starred order for every entity: newest favorite first (matches
/// the frontend's `*_STARRED_SORT_DEFAULT`, `starred desc`) and rides the
/// `(server_id, starred)` composites from ticket 12.
pub(crate) const STARRED_DEFAULT_ORDER: &str = "starred DESC";

/// `FROM` fragment + allowlisted `ORDER BY` body → one prepared statement.
pub(crate) fn starred_sql(from: &str, order: &str) -> String {
    format!("{from} ORDER BY {order} LIMIT ?2")
}

/// Per-entity sort args for `get_starred`: the three lists have independent
/// sort controls and independently persisted prefs on the frontend, so they
/// cannot share a single `(sort_by, sort_dir)` pair.
#[derive(Default)]
pub(crate) struct StarredSorts<'a> {
    pub artist_by: Option<&'a str>,
    pub artist_dir: Option<&'a str>,
    pub album_by: Option<&'a str>,
    pub album_dir: Option<&'a str>,
    pub track_by: Option<&'a str>,
    pub track_dir: Option<&'a str>,
}

pub async fn get_starred(
    artist_sort_by: Option<String>,
    artist_sort_dir: Option<String>,
    album_sort_by: Option<String>,
    album_sort_dir: Option<String>,
    track_sort_by: Option<String>,
    track_sort_dir: Option<String>,
    db_state: &DbState,
) -> AppResult<EntityResults> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    let sorts = StarredSorts {
        artist_by: artist_sort_by.as_deref(),
        artist_dir: artist_sort_dir.as_deref(),
        album_by: album_sort_by.as_deref(),
        album_dir: album_sort_dir.as_deref(),
        track_by: track_sort_by.as_deref(),
        track_dir: track_sort_dir.as_deref(),
    };
    get_starred_inner(&conn, &sid, &sorts)
}

/// Favorites are bounded: `LIST_PAGE_MAX` per entity list. The frontend has
/// no cursor for this command yet, so the default *is* the cap — still an
/// upper bound, never the whole library.
///
/// `sorts` are allowlisted server-side (ticket 31): an unknown key or
/// direction fails the command before any SQL is built.
pub(crate) fn get_starred_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    sorts: &StarredSorts<'_>,
) -> AppResult<EntityResults> {
    use sort::{order_by, ALBUM_KEYS, ARTIST_KEYS, TRACK_KEYS};

    let limit = LIST_PAGE_MAX as i64;

    let order = order_by(ARTIST_KEYS, sorts.artist_by, sorts.artist_dir)?
        .unwrap_or_else(|| STARRED_DEFAULT_ORDER.into());
    let mut stmt = conn.prepare(&starred_sql(STARRED_ARTISTS_FROM, &order))?;
    let artists = stmt
        .query_map(rusqlite::params![server_id, limit], map_artist)?
        .collect::<Result<Vec<_>, _>>()?;

    let order = order_by(ALBUM_KEYS, sorts.album_by, sorts.album_dir)?
        .unwrap_or_else(|| STARRED_DEFAULT_ORDER.into());
    let mut stmt = conn.prepare(&starred_sql(STARRED_ALBUMS_FROM, &order))?;
    let albums = stmt
        .query_map(rusqlite::params![server_id, limit], map_album)?
        .collect::<Result<Vec<_>, _>>()?;

    let order = order_by(TRACK_KEYS, sorts.track_by, sorts.track_dir)?
        .unwrap_or_else(|| STARRED_DEFAULT_ORDER.into());
    let mut stmt = conn.prepare(&starred_sql(STARRED_TRACKS_FROM, &order))?;
    let tracks = stmt
        .query_map(rusqlite::params![server_id, limit], map_track)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(EntityResults {
        artists,
        albums,
        tracks,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    fn seed_all(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-2', 'Björk', 5);
             INSERT OR IGNORE INTO albums (id, name, artist, artist_id, song_count, year, genre, created, starred)
             VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1', 12, 1997, 'Alt Rock', '2024-01-01', '2024-01-01');
             INSERT INTO tracks (id, title, album, artist, track, duration, album_id, artist_id, starred)
             VALUES ('tr-1', 'Paranoid Android', 'OK Computer', 'Radiohead', 2, 382, 'al-1', 'ar-1', '2024-01-01');
             INSERT INTO tracks (id, title, album, artist, track, duration, album_id, artist_id)
             VALUES ('tr-2', 'Let Down', 'OK Computer', 'Radiohead', 5, 298, 'al-1', 'ar-1');",
        ).unwrap();
    }

    #[test]
    fn get_starred_returns_only_starred() {
        let conn = db::in_memory_db();
        seed_all(&conn);
        let result = get_starred_inner(&conn, "", &StarredSorts::default()).unwrap();
        assert_eq!(result.artists.len(), 1);
        assert_eq!(result.artists[0].id, "ar-1");
        assert_eq!(result.albums.len(), 1);
        assert_eq!(result.tracks.len(), 1);
    }

    /// EXPLAIN QUERY PLAN detail column, newline-joined for assertion output.
    fn explain(conn: &rusqlite::Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> String {
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows: Vec<String> = stmt
            .query_map(params, |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        rows.join(" | ")
    }

    /// Bulk-seed starred rows so the planner measures against real cardinality.
    fn seed_starred_bulk(conn: &rusqlite::Connection, n: usize) {
        for i in 0..n {
            let ar = format!("ar-{i:04}");
            let al = format!("al-{i:04}");
            conn.execute(
                "INSERT INTO artists (id, name, album_count, starred) VALUES (?1, ?2, 1, '2024-01-01')",
                rusqlite::params![ar, format!("Artist {i}")],
            ).unwrap();
            conn.execute(
                "INSERT INTO albums (id, name, artist, artist_id, created, starred)
                 VALUES (?1, ?2, 'A', ?3, ?4, '2024-01-01')",
                rusqlite::params![
                    al,
                    format!("Album {i}"),
                    ar,
                    format!("2024-01-01T{:02}:00:00Z", i % 24)
                ],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id, starred)
                 VALUES (?1, ?2, ?3, 'A', 100, ?3, ?4, '2024-01-01')",
                rusqlite::params![format!("tr-{i:04}"), format!("Track {i}"), al, ar],
            ).unwrap();
        }
    }

    /// Ticket 12: the favorites (`starred IS NOT NULL`) reads must seek the
    /// `(server_id, starred)` composites, never scan each table.
    #[test]
    fn starred_query_plans_use_starred_indexes() {
        let conn = db::in_memory_db();
        seed_starred_bulk(&conn, 150);
        let limit = &10i64;

        // Print every plan first so one failure never hides the others.
        let artists_plan = explain(
            &conn,
            &starred_sql(STARRED_ARTISTS_FROM, STARRED_DEFAULT_ORDER),
            &[&"", limit],
        );
        let albums_plan = explain(
            &conn,
            &starred_sql(STARRED_ALBUMS_FROM, STARRED_DEFAULT_ORDER),
            &[&"", limit],
        );
        let tracks_plan = explain(
            &conn,
            &starred_sql(STARRED_TRACKS_FROM, STARRED_DEFAULT_ORDER),
            &[&"", limit],
        );
        eprintln!("AFTER[starred-artists]: {artists_plan}");
        eprintln!("AFTER[starred-albums]: {albums_plan}");
        eprintln!("AFTER[starred-tracks]: {tracks_plan}");

        assert!(
            artists_plan.contains("idx_artists_server_starred"),
            "starred artists miss idx_artists_server_starred: {artists_plan}"
        );
        assert!(
            !artists_plan.contains("SCAN artists"),
            "starred artists full-scan: {artists_plan}"
        );
        assert!(
            albums_plan.contains("idx_albums_server_starred"),
            "starred albums miss idx_albums_server_starred: {albums_plan}"
        );
        assert!(
            !albums_plan.contains("SCAN albums"),
            "starred albums full-scan: {albums_plan}"
        );
        assert!(
            tracks_plan.contains("idx_tracks_server_starred"),
            "starred tracks miss idx_tracks_server_starred: {tracks_plan}"
        );
        assert!(
            !tracks_plan.contains("SCAN tracks"),
            "starred tracks full-scan: {tracks_plan}"
        );
    }

    // --- Ticket 31: SQL-backed sort params --------------------------------

    /// Each starred list re-sorts independently — one entity's sort never
    /// leaks into another's.
    #[test]
    fn starred_sorts_are_independent_per_entity() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Zulu', 1, '2024-01-01');
             INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-2', 'Alpha', 9, '2024-01-02');
             INSERT OR IGNORE INTO albums (id, name, artist, artist_id, created, starred)
             VALUES ('al-1', 'ZZZ', 'A', 'ar-1', '2024-01-01', '2024-01-01');
             INSERT OR IGNORE INTO albums (id, name, artist, artist_id, created, starred)
             VALUES ('al-2', 'AAA', 'B', 'ar-2', '2024-01-02', '2024-01-02');
             INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id, starred)
             VALUES ('tr-1', 'Zebra', 'S', 'A', 100, 'al-1', 'ar-1', '2024-01-01');
             INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id, starred)
             VALUES ('tr-2', 'Aardvark', 'S', 'A', 100, 'al-1', 'ar-1', '2024-01-02');",
        ).unwrap();

        let sorts = StarredSorts {
            artist_by: Some("name"),
            artist_dir: Some("asc"),
            track_by: Some("title"),
            track_dir: Some("asc"),
            ..Default::default()
        };
        let result = get_starred_inner(&conn, "", &sorts).unwrap();

        let names: Vec<&str> = result.artists.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Zulu"]);
        let titles: Vec<&str> = result.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Aardvark", "Zebra"]);
        // album sort untouched → default `starred DESC` (al-2 newer).
        let albums: Vec<&str> = result.albums.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(albums, ["AAA", "ZZZ"]);
    }

    /// Unknown keys/directions on any of the three lists fail the command.
    #[test]
    fn starred_unknown_sort_params_are_rejected() {
        let conn = db::in_memory_db();
        seed_all(&conn);
        for sorts in [
            StarredSorts {
                track_by: Some("bogus"),
                ..Default::default()
            },
            StarredSorts {
                album_dir: Some("up"),
                ..Default::default()
            },
            StarredSorts {
                artist_by: Some("name; DROP TABLE artists"),
                ..Default::default()
            },
        ] {
            assert!(get_starred_inner(&conn, "", &sorts).is_err());
        }
        conn.prepare("SELECT id FROM artists").unwrap();
    }

    /// An explicitly re-sorted starred tracks list keeps its index plan when
    /// the sort key is the indexed one (`starred`).
    #[test]
    fn sorted_starred_tracks_plan_stays_on_starred_index() {
        let conn = db::in_memory_db();
        seed_starred_bulk(&conn, 150);
        let mut stmt = conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN {}",
                starred_sql(STARRED_TRACKS_FROM, "starred DESC, rowid DESC")
            ))
            .unwrap();
        let plan: String = stmt
            .query_map(rusqlite::params!["", 10i64], |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("AFTER[starred-tracks-sorted]: {plan}");
        assert!(
            plan.contains("idx_tracks_server_starred"),
            "sorted starred tracks miss index: {plan}"
        );
        assert!(
            !plan.contains("SCAN tracks"),
            "sorted starred tracks full-scan: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "sorted starred tracks temp-sorts: {plan}"
        );
    }
}
