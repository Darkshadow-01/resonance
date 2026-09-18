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
pub fn search_local(query: String, db_state: State<'_, DbState>) -> AppResult<EntityResults> {
    let sanitized = sanitize_fts_input(&query);
    if sanitized.is_empty() {
        return Ok(EntityResults {
            artists: vec![],
            albums: vec![],
            tracks: vec![],
        });
    }

    let terms: Vec<&str> = sanitized.split_whitespace().collect();
    let fts_query = if terms.len() > 1 {
        let prefixed: Vec<String> = terms.iter().map(|t| format!("\"{}\"*", t)).collect();
        prefixed.join(" OR ")
    } else {
        format!("{}*", sanitized)
    };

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
        // Verify it produces valid FTS5 query (single term uses prefix query)
        let fts_query = format!("{}*", result);
        assert_eq!(fts_query, "Radiohead*");
    }

    #[test]
    fn multi_word_query_produces_or_prefix() {
        let result = sanitize_fts_input("  OK  Computer  ");
        let terms: Vec<&str> = result.split_whitespace().collect();
        let fts_query = if terms.len() > 1 {
            let prefixed: Vec<String> = terms.iter().map(|t| format!("\"{}\"*", t)).collect();
            prefixed.join(" OR ")
        } else {
            format!("{}*", result)
        };
        assert_eq!(fts_query, "\"OK\"* OR \"Computer\"*");
    }
}
