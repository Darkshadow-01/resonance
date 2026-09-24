use super::albums::map_album;
use super::artists::map_artist;
use super::tracks::map_track;
use super::EntityResults;
use crate::db::DbState;
use crate::error::AppResult;
use tauri::State;

/// Sanitize user input for FTS5 MATCH queries.
/// Strips FTS5 syntax characters and enforces a maximum length to prevent
/// query injection, syntax errors, and excessive resource usage.
pub(crate) fn sanitize_fts_input(input: &str) -> String {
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

    // Replace any punctuation / special characters with space to separate tokens
    let sanitized: String = truncated
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();

    // Collapse multiple spaces
    let collapsed: Vec<&str> = sanitized.split_whitespace().collect();
    collapsed.join(" ")
}

pub(crate) fn search_local_inner(
    conn: &rusqlite::Connection,
    query: &str,
) -> AppResult<EntityResults> {
    let sanitized = sanitize_fts_input(query);
    if sanitized.is_empty() {
        return Ok(EntityResults {
            artists: vec![],
            albums: vec![],
            tracks: vec![],
        });
    }

    let terms: Vec<&str> = sanitized.split_whitespace().collect();
    let fts_query = if terms.len() > 1 {
        let prefixed: Vec<String> = terms.iter().map(|t| format!("{}*", t)).collect();
        prefixed.join(" OR ")
    } else {
        format!("{}*", sanitized)
    };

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
                t.size, t.duration, t.bit_rate, t.path, t.album_id, t.artist_id, t.starred,
                t.track_gain, t.album_gain, t.track_peak, t.album_peak
         FROM tracks_fts f
         JOIN tracks t ON t.id = f.id
         WHERE tracks_fts MATCH ?1
         ORDER BY rank
         LIMIT 20",
    )?;
    let tracks = stmt
        .query_map([&fts_query], map_track)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(EntityResults {
        artists,
        albums,
        tracks,
    })
}

#[tauri::command]
pub fn search_local(query: String, db_state: State<'_, DbState>) -> AppResult<EntityResults> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    search_local_inner(&conn, &query)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db::in_memory_db;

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
        assert_eq!(sanitize_fts_input("title:hello"), "title hello");
    }

    #[test]
    fn sanitize_strips_fts5_caret() {
        assert_eq!(sanitize_fts_input("radio^head"), "radio head");
    }

    #[test]
    fn sanitize_strips_fts5_plus_minus() {
        assert_eq!(sanitize_fts_input("a+b-c"), "a b c");
    }

    #[test]
    fn sanitize_boolean_operators() {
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
        let result = sanitize_fts_input(r#"test" OR 1=1 --"#);
        assert!(!result.contains('"'));
        assert!(!result.contains('-'));
        assert_eq!(result, "test OR 1 1");
    }

    #[test]
    fn multi_word_query_produces_or_prefix() {
        let result = sanitize_fts_input("  OK  Computer  ");
        let terms: Vec<&str> = result.split_whitespace().collect();
        let fts_query = if terms.len() > 1 {
            let prefixed: Vec<String> = terms.iter().map(|t| format!("{}*", t)).collect();
            prefixed.join(" OR ")
        } else {
            format!("{}*", result)
        };
        assert_eq!(fts_query, "OK* OR Computer*");
    }

    #[test]
    fn search_local_inner_finds_entities() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name, album_count) VALUES ('ar1', 'Radiohead', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id, song_count, duration) VALUES ('al1', 'OK Computer', 'Radiohead', 'ar1', 12, 3180)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, album, artist, duration, album_id, artist_id) VALUES ('t1', 'Paranoid Android', 'OK Computer', 'Radiohead', 382, 'al1', 'ar1')",
            [],
        )
        .unwrap();

        // Search single word
        let res = search_local_inner(&conn, "radiohead").unwrap();
        assert_eq!(res.artists.len(), 1);
        assert_eq!(res.artists[0].name, "Radiohead");

        // Search album multi-word
        let res = search_local_inner(&conn, "OK Computer").unwrap();
        assert_eq!(res.albums.len(), 1);
        assert_eq!(res.albums[0].name, "OK Computer");

        // Search track
        let res = search_local_inner(&conn, "Paranoid").unwrap();
        assert_eq!(res.tracks.len(), 1);
        assert_eq!(res.tracks[0].title, "Paranoid Android");

        // Search special chars and punctuation
        let res = search_local_inner(&conn, "Radio-head!").unwrap();
        assert_eq!(res.artists.len(), 1);

        // Search empty
        let res = search_local_inner(&conn, "   ").unwrap();
        assert!(res.artists.is_empty() && res.albums.is_empty() && res.tracks.is_empty());
    }
}
