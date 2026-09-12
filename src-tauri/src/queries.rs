use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Row;
use serde::Serialize;
use tauri::State;

#[derive(Serialize, Debug)]
pub struct ArtistRow {
    pub id: String,
    pub name: String,
    pub album_count: Option<i32>,
    pub cover_art: Option<String>,
    pub starred: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct AlbumRow {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artist_id: String,
    pub song_count: Option<i32>,
    pub duration: Option<i32>,
    pub created: Option<String>,
    pub cover_art: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub starred: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct TrackRow {
    pub id: String,
    pub title: String,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub track: Option<i32>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub cover_art: Option<String>,
    pub size: Option<i32>,
    pub duration: i32,
    pub bit_rate: Option<i32>,
    pub path: Option<String>,
    pub album_id: Option<String>,
    pub artist_id: Option<String>,
    pub starred: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct PlaylistRow {
    pub id: String,
    pub name: String,
    pub comment: Option<String>,
    pub owner: Option<String>,
    pub song_count: Option<i32>,
    pub duration: Option<i32>,
    pub created: Option<String>,
    pub cover_art: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct SearchResults {
    pub artists: Vec<ArtistRow>,
    pub albums: Vec<AlbumRow>,
    pub tracks: Vec<TrackRow>,
}

#[derive(Serialize, Debug)]
pub struct StarredResults {
    pub artists: Vec<ArtistRow>,
    pub albums: Vec<AlbumRow>,
    pub tracks: Vec<TrackRow>,
}

fn map_artist(row: &Row) -> rusqlite::Result<ArtistRow> {
    Ok(ArtistRow {
        id: row.get(0)?,
        name: row.get(1)?,
        album_count: row.get(2)?,
        cover_art: row.get(3)?,
        starred: row.get(4)?,
    })
}

fn map_album(row: &Row) -> rusqlite::Result<AlbumRow> {
    Ok(AlbumRow {
        id: row.get(0)?,
        name: row.get(1)?,
        artist: row.get(2)?,
        artist_id: row.get(3)?,
        song_count: row.get(4)?,
        duration: row.get(5)?,
        created: row.get(6)?,
        cover_art: row.get(7)?,
        year: row.get(8)?,
        genre: row.get(9)?,
        starred: row.get(10)?,
    })
}

fn map_track(row: &Row) -> rusqlite::Result<TrackRow> {
    Ok(TrackRow {
        id: row.get(0)?,
        title: row.get(1)?,
        album: row.get(2)?,
        artist: row.get(3)?,
        track: row.get(4)?,
        year: row.get(5)?,
        genre: row.get(6)?,
        cover_art: row.get(7)?,
        size: row.get(8)?,
        duration: row.get(9)?,
        bit_rate: row.get(10)?,
        path: row.get(11)?,
        album_id: row.get(12)?,
        artist_id: row.get(13)?,
        starred: row.get(14)?,
    })
}

fn map_playlist(row: &Row) -> rusqlite::Result<PlaylistRow> {
    Ok(PlaylistRow {
        id: row.get(0)?,
        name: row.get(1)?,
        comment: row.get(2)?,
        owner: row.get(3)?,
        song_count: row.get(4)?,
        duration: row.get(5)?,
        created: row.get(6)?,
        cover_art: row.get(7)?,
    })
}

#[tauri::command]
pub fn get_all_artists(db_state: State<'_, DbState>) -> AppResult<Vec<ArtistRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, album_count, cover_art, starred FROM artists ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], map_artist)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_artist(artist_id: String, db_state: State<'_, DbState>) -> AppResult<Option<ArtistRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn
        .prepare("SELECT id, name, album_count, cover_art, starred FROM artists WHERE id = ?1")?;
    let mut rows = stmt.query_map([&artist_id], map_artist)?;
    if let Some(row) = rows.next() {
        Ok(Some(row?))
    } else {
        Ok(None)
    }
}

#[tauri::command]
pub fn get_all_albums(db_state: State<'_, DbState>) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums ORDER BY created DESC",
    )?;
    let rows = stmt
        .query_map([], map_album)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_albums_by_artist(
    artist_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums WHERE artist_id = ?1 ORDER BY year DESC",
    )?;
    let rows = stmt
        .query_map([&artist_id], map_album)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_tracks_by_album(
    album_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<TrackRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred
         FROM tracks WHERE album_id = ?1 ORDER BY track ASC",
    )?;
    let rows = stmt
        .query_map([&album_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Sanitize user input for FTS5 MATCH queries.
/// Strips FTS5 syntax characters and enforces a maximum length to prevent
/// query injection, syntax errors, and excessive resource usage.
fn sanitize_fts_input(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    // Enforce maximum length
    let max_len = 200;
    let truncated = if trimmed.len() > max_len {
        &trimmed[..max_len]
    } else {
        trimmed
    };

    // Strip FTS5 special characters that could manipulate query syntax
    let sanitized: String = truncated
        .chars()
        .filter(|c| !matches!(c, '"' | '*' | '(' | ')' | '-' | '+' | ':' | '^'))
        .collect();

    // Collapse multiple spaces
    let collapsed: Vec<&str> = sanitized.split_whitespace().collect();
    collapsed.join(" ")
}

#[tauri::command]
pub fn search_local(query: String, db_state: State<'_, DbState>) -> AppResult<SearchResults> {
    let sanitized = sanitize_fts_input(&query);
    if sanitized.is_empty() {
        return Ok(SearchResults {
            artists: vec![],
            albums: vec![],
            tracks: vec![],
        });
    }

    let fts_query = format!("\"{}\"*", sanitized);
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.album_count, a.cover_art, a.starred
         FROM artists_fts f
         JOIN artists a ON a.id = f.id
         WHERE artists_fts MATCH ?1
         ORDER BY rank
         LIMIT 10",
    )?;
    let artists = stmt
        .query_map([&fts_query], map_artist)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.artist, a.artist_id, a.song_count, a.duration,
                a.created, a.cover_art, a.year, a.genre, a.starred
         FROM albums_fts f
         JOIN albums a ON a.id = f.id
         WHERE albums_fts MATCH ?1
         ORDER BY rank
         LIMIT 10",
    )?;
    let albums = stmt
        .query_map([&fts_query], map_album)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut stmt = conn.prepare(
        "SELECT t.id, t.title, t.album, t.artist, t.track, t.year, t.genre, t.cover_art,
                t.size, t.duration, t.bit_rate, t.path, t.album_id, t.artist_id, t.starred
         FROM tracks_fts f
         JOIN tracks t ON t.id = f.id
         WHERE tracks_fts MATCH ?1
         ORDER BY rank
         LIMIT 20",
    )?;
    let tracks = stmt
        .query_map([&fts_query], map_track)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(SearchResults {
        artists,
        albums,
        tracks,
    })
}

#[tauri::command]
pub fn get_starred(db_state: State<'_, DbState>) -> AppResult<StarredResults> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let mut stmt = conn.prepare(
        "SELECT id, name, album_count, cover_art, starred FROM artists WHERE starred IS NOT NULL ORDER BY starred DESC",
    )?;
    let artists = stmt
        .query_map([], map_artist)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums WHERE starred IS NOT NULL ORDER BY starred DESC",
    )?;
    let albums = stmt
        .query_map([], map_album)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut stmt = conn.prepare(
        "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred
         FROM tracks WHERE starred IS NOT NULL ORDER BY starred DESC",
    )?;
    let tracks = stmt
        .query_map([], map_track)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(StarredResults {
        artists,
        albums,
        tracks,
    })
}

#[tauri::command]
pub fn get_playlists(db_state: State<'_, DbState>) -> AppResult<Vec<PlaylistRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, comment, owner, song_count, duration, created, cover_art FROM playlists ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], map_playlist)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_playlist_tracks(
    playlist_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<TrackRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT t.id, t.title, t.album, t.artist, t.track, t.year, t.genre, t.cover_art,
                t.size, t.duration, t.bit_rate, t.path, t.album_id, t.artist_id, t.starred
         FROM playlist_tracks pt
         JOIN tracks t ON t.id = pt.track_id
         WHERE pt.playlist_id = ?1
         ORDER BY pt.position ASC",
    )?;
    let rows = stmt
        .query_map([&playlist_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;
    use rusqlite::Connection;

    fn test_db() -> Connection {
        db::in_memory_db()
    }

    fn seed_artists(conn: &Connection) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-2', 'Björk', 5);",
        ).unwrap();
    }

    fn seed_albums(conn: &Connection) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-2', 'Björk', 5);
             INSERT INTO albums (id, name, artist, artist_id, song_count, year, genre, created, starred)
             VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1', 12, 1997, 'Alt Rock', '2024-01-01', '2024-01-01');
             INSERT INTO albums (id, name, artist, artist_id, song_count, year, created)
             VALUES ('al-2', 'Homogenic', 'Björk', 'ar-2', 10, 1997, '2024-06-01');",
        ).unwrap();
    }

    fn seed_tracks(conn: &Connection) {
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
    fn map_artist_reads_fields() {
        let conn = test_db();
        seed_artists(&conn);
        let mut stmt = conn
            .prepare(
                "SELECT id, name, album_count, cover_art, starred FROM artists WHERE id = 'ar-1'",
            )
            .unwrap();
        let row = stmt.query_row([], map_artist).unwrap();
        assert_eq!(row.id, "ar-1");
        assert_eq!(row.name, "Radiohead");
        assert_eq!(row.album_count, Some(9));
        assert_eq!(row.starred, Some("2024-01-01".into()));
    }

    #[test]
    fn map_album_reads_fields() {
        let conn = test_db();
        seed_albums(&conn);
        let mut stmt = conn
            .prepare("SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred FROM albums WHERE id = 'al-1'")
            .unwrap();
        let row = stmt.query_row([], map_album).unwrap();
        assert_eq!(row.id, "al-1");
        assert_eq!(row.name, "OK Computer");
        assert_eq!(row.artist, "Radiohead");
        assert_eq!(row.year, Some(1997));
        assert_eq!(row.genre, Some("Alt Rock".into()));
    }

    #[test]
    fn map_track_reads_fields() {
        let conn = test_db();
        seed_tracks(&conn);
        let mut stmt = conn
            .prepare("SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred FROM tracks WHERE id = 'tr-1'")
            .unwrap();
        let row = stmt.query_row([], map_track).unwrap();
        assert_eq!(row.id, "tr-1");
        assert_eq!(row.title, "Paranoid Android");
        assert_eq!(row.duration, 382);
        assert_eq!(row.track, Some(2));
    }

    #[test]
    fn map_playlist_reads_fields() {
        let conn = test_db();
        conn.execute(
            "INSERT INTO playlists (id, name, comment, owner, song_count) VALUES ('pl-1', 'Favorites', 'My songs', 'admin', 25)",
            [],
        ).unwrap();
        let mut stmt = conn
            .prepare("SELECT id, name, comment, owner, song_count, duration, created, cover_art FROM playlists WHERE id = 'pl-1'")
            .unwrap();
        let row = stmt.query_row([], map_playlist).unwrap();
        assert_eq!(row.id, "pl-1");
        assert_eq!(row.name, "Favorites");
        assert_eq!(row.comment, Some("My songs".into()));
        assert_eq!(row.song_count, Some(25));
    }

    #[test]
    fn get_all_artists_ordered_by_name() {
        let conn = test_db();
        seed_artists(&conn);
        let mut stmt = conn
            .prepare("SELECT id, name, album_count, cover_art, starred FROM artists ORDER BY name COLLATE NOCASE")
            .unwrap();
        let rows: Vec<ArtistRow> = stmt
            .query_map([], map_artist)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Björk");
        assert_eq!(rows[1].name, "Radiohead");
    }

    #[test]
    fn get_tracks_by_album_ordered_by_track() {
        let conn = test_db();
        seed_albums(&conn);
        seed_tracks(&conn);
        let mut stmt = conn
            .prepare("SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred FROM tracks WHERE album_id = 'al-1' ORDER BY track ASC")
            .unwrap();
        let rows: Vec<TrackRow> = stmt
            .query_map([], map_track)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Paranoid Android");
        assert_eq!(rows[1].title, "Let Down");
    }

    #[test]
    fn get_starred_returns_only_starred() {
        let conn = test_db();
        seed_artists(&conn);
        seed_albums(&conn);
        seed_tracks(&conn);
        let mut stmt = conn
            .prepare("SELECT id, name, album_count, cover_art, starred FROM artists WHERE starred IS NOT NULL ORDER BY starred DESC")
            .unwrap();
        let rows: Vec<ArtistRow> = stmt
            .query_map([], map_artist)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "ar-1");
    }

    #[test]
    fn get_playlist_tracks_ordered_by_position() {
        let conn = test_db();
        seed_tracks(&conn);
        conn.execute_batch(
            "INSERT INTO playlists (id, name) VALUES ('pl-1', 'Favorites');
             INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'tr-2', 0);
             INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'tr-1', 1);",
        ).unwrap();
        let mut stmt = conn
            .prepare("SELECT t.id, t.title, t.album, t.artist, t.track, t.year, t.genre, t.cover_art, t.size, t.duration, t.bit_rate, t.path, t.album_id, t.artist_id, t.starred FROM playlist_tracks pt JOIN tracks t ON t.id = pt.track_id WHERE pt.playlist_id = 'pl-1' ORDER BY pt.position ASC")
            .unwrap();
        let rows: Vec<TrackRow> = stmt
            .query_map([], map_track)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Let Down");
        assert_eq!(rows[1].title, "Paranoid Android");
    }

    // --- FTS5 sanitization tests ---

    #[test]
    fn sanitize_empty_input() {
        assert_eq!(sanitize_fts_input(""), "");
    }

    #[test]
    fn sanitize_whitespace_only() {
        assert_eq!(sanitize_fts_input("   "), "");
    }

    #[test]
    fn sanitize_normal_words() {
        assert_eq!(sanitize_fts_input("radiohead"), "radiohead");
        assert_eq!(sanitize_fts_input("OK Computer"), "OK Computer");
    }

    #[test]
    fn sanitize_unicode() {
        assert_eq!(sanitize_fts_input("Björk"), "Björk");
        assert_eq!(sanitize_fts_input("日本語テスト"), "日本語テスト");
    }

    #[test]
    fn sanitize_strips_fts5_quotes() {
        assert_eq!(sanitize_fts_input(r#"he said "hello""#), "he said hello");
    }

    #[test]
    fn sanitize_strips_fts5_asterisk() {
        assert_eq!(sanitize_fts_input("radio*"), "radio");
    }

    #[test]
    fn sanitize_strips_fts5_parentheses() {
        assert_eq!(sanitize_fts_input("(rock)"), "rock");
    }

    #[test]
    fn sanitize_strips_fts5_colon() {
        assert_eq!(sanitize_fts_input("title:hello"), "titlehello");
    }

    #[test]
    fn sanitize_strips_fts5_caret() {
        assert_eq!(sanitize_fts_input("radio^head"), "radiohead");
    }

    #[test]
    fn sanitize_strips_fts5_plus_minus() {
        assert_eq!(sanitize_fts_input("a+b-c"), "abc");
    }

    #[test]
    fn sanitize_boolean_operators() {
        // FTS5 boolean operators like AND, OR, NOT should be stripped of special chars
        // but the words themselves remain
        assert_eq!(sanitize_fts_input("rock AND roll"), "rock AND roll");
    }

    #[test]
    fn sanitize_collapses_whitespace() {
        assert_eq!(sanitize_fts_input("  hello   world  "), "hello world");
    }

    #[test]
    fn sanitize_long_input_truncated() {
        let long = "a".repeat(300);
        let result = sanitize_fts_input(&long);
        assert!(result.len() <= 200);
        assert_eq!(result.len(), 200);
    }

    #[test]
    fn sanitize_repeated_special_chars() {
        assert_eq!(sanitize_fts_input("***+++---"), "");
    }

    #[test]
    fn sanitize_fts_injection_attempt() {
        // Attempt to inject FTS5 syntax
        let result = sanitize_fts_input(r#"test" OR 1=1 --"#);
        // Should strip quotes and special chars, leaving safe text
        assert!(!result.contains('"'));
        assert!(!result.contains('-'));
    }

    #[test]
    fn sanitize_preserves_search_after_cleaning() {
        let result = sanitize_fts_input("  Radiohead  ");
        assert_eq!(result, "Radiohead");
        // Verify it produces valid FTS5 query
        let fts_query = format!("\"{}\"*", result);
        assert_eq!(fts_query, "\"Radiohead\"*");
    }
}
