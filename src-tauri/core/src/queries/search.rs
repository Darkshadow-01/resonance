use super::albums::map_album;
use super::artists::map_artist;
use super::tracks::map_track;
use crate::db::DbState;
use crate::error::{AppError, AppResult};

/// Default page for every search section (ticket 16). Replaces the old
/// one-shot 10/10/20 caps: one screenful up front, explicit load-more after.
pub const SEARCH_PAGE_DEFAULT: u64 = 30;
/// Hard upper bound a caller may ask for in one page.
pub const SEARCH_PAGE_MAX: u64 = 100;

/// Sanitize user input for FTS5 MATCH queries.
/// Strips FTS5 syntax characters and enforces a maximum length to prevent
/// query injection, syntax errors, and excessive resource usage.
pub(crate) fn sanitize_fts_input(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    // Enforce maximum length (char-boundary safe — multi-byte UTF-8 must not panic)
    let max_len = 200;
    let truncated = if trimmed.len() > max_len {
        let mut end = max_len;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
        &trimmed[..end]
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

/// Build the FTS5 `MATCH` expression and the ranking-boost expression.
///
/// Returns `(match_expr, boost_expr)`:
///
/// - **Single term or short query (≤ 2 chars)**: prefix only (`term*`). A
///   phrase that short matches noise and buys no ranking signal, so the
///   boost mirrors the match expression — every hit ties, plain bm25 +
///   rowid order decides.
/// - **Multi-word**: `"one two thr"* OR (one* AND two* AND three*)`. The
///   quoted phrase (prefix on the final token) finds *adjacent* matches;
///   the AND-of-prefixes branch keeps the historical recall (every term
///   must appear somewhere). The phrase branch is a strict subset of the
///   AND branch, so recall is unchanged — only ordering improves.
///
/// The boost expression is the bare phrase; it feeds a second MATCH in
/// `ORDER BY` so phrase hits rank above scattered-term hits.
pub(crate) fn build_fts_query(sanitized: &str) -> (String, String) {
    let terms: Vec<&str> = sanitized.split_whitespace().collect();
    if terms.len() < 2 || sanitized.chars().count() <= 2 {
        let prefix = format!("{}*", sanitized);
        return (prefix.clone(), prefix);
    }
    // `sanitize_fts_input` guarantees only alphanumerics and single spaces
    // survive, so the phrase body is always a legal FTS5 string literal.
    let phrase = format!("\"{sanitized}\"*");
    let all_terms: Vec<String> = terms.iter().map(|t| format!("{t}*")).collect();
    (format!("{phrase} OR ({})", all_terms.join(" AND ")), phrase)
}

/// Which sections a `search_local` call populates. `None`/`"all"` = all three;
/// a specific section runs only that one query (the other sections come back
/// empty with `has_more: false` — callers must not clobber state they didn't
/// request).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SearchSection {
    All,
    Artists,
    Albums,
    Tracks,
}

impl SearchSection {
    pub(crate) fn parse(value: &str) -> AppResult<Self> {
        match value {
            "all" => Ok(Self::All),
            "artists" => Ok(Self::Artists),
            "albums" => Ok(Self::Albums),
            "tracks" => Ok(Self::Tracks),
            other => Err(AppError::Storage(format!(
                "Invalid search section: {other}"
            ))),
        }
    }

    pub(crate) fn wants(self, target: Self) -> bool {
        self == Self::All || self == target
    }
}

/// Per-section "there is at least one more row" flags, computed with the
/// `limit + 1` fetch pattern — exact, never inferred from a full page.
#[derive(Clone, serde::Serialize, Debug, Default)]
pub struct HasMoreFlags {
    pub artists: bool,
    pub albums: bool,
    pub tracks: bool,
}

/// Paged local-search response (ticket 16). Arrays keep the shapes the UI
/// already renders; `has_more` drives the per-section load-more buttons.
#[derive(Clone, serde::Serialize, Debug)]
pub struct SearchResultsPage {
    pub artists: Vec<super::artists::ArtistRow>,
    pub albums: Vec<super::albums::AlbumRow>,
    pub tracks: Vec<super::tracks::TrackRow>,
    pub has_more: HasMoreFlags,
}

impl SearchResultsPage {
    pub(crate) fn empty() -> Self {
        Self {
            artists: Vec::new(),
            albums: Vec::new(),
            tracks: Vec::new(),
            has_more: HasMoreFlags::default(),
        }
    }
}

/// Resolve the effective `(limit, offset)` for a search page.
/// `limit` is clamped to `[1, SEARCH_PAGE_MAX]`; `offset` defaults to 0 and
/// is clamped to `i64::MAX` so the bind never wraps negative (SQLite would
/// read a negative `OFFSET` as `OFFSET 0` and silently re-serve page one).
pub(crate) fn clamp_search_page(limit: Option<u64>, offset: Option<u64>) -> (u64, u64) {
    let limit = limit
        .unwrap_or(SEARCH_PAGE_DEFAULT)
        .clamp(1, SEARCH_PAGE_MAX);
    let offset = offset.unwrap_or(0).min(i64::MAX as u64);
    (limit, offset)
}

/// Shared bounded-page reader: `sql` must bind `page_limit + 1` as `?4` and
/// the offset as `?5`; the extra row (when present) is dropped and reported
/// as `has_more`.
fn fetch_page<T, P: rusqlite::Params>(
    conn: &rusqlite::Connection,
    sql: &str,
    params: P,
    map: fn(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
    page_limit: u64,
) -> AppResult<(Vec<T>, bool)> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows: Vec<T> = stmt
        .query_map(params, map)?
        .collect::<Result<Vec<_>, _>>()?;
    let has_more = rows.len() as u64 > page_limit;
    if has_more {
        rows.truncate(page_limit as usize);
    }
    Ok((rows, has_more))
}

// ---------------------------------------------------------------------------
// Page SQL.
//
// Paging choice (ticket 16): bm25 rank is *not* a keyset key — it is
// recomputed per statement and floats are not stable join material — so
// ranked results page by OFFSET with a deterministic tiebreak:
// `phrase_boost DESC, bm25(...) ASC, f.rowid ASC`. The rowid tiebreak makes
// equal-scoring rows a total order, so walking `0, 2·n, …` yields no
// duplicates and no skips while the underlying data is unchanged (the same
// guarantee the album list's `created DESC, rowid DESC` keyset gives).
//
// Boost: for multi-word queries a second `MATCH` on the bare phrase ranks
// adjacent matches (`1`) above scattered-term matches (`0`) — bm25 alone
// cannot see adjacency, both docs contain the same tokens.
//
// Weights (FTS5 `bm25(tbl, w0…)` takes one weight per column, in column
// order; `server_id`/`id` are UNINDEXED so their weights never matter):
// title/name 10 ≫ artist 5 > album 3 > genre 1–2.
// ---------------------------------------------------------------------------

const ARTISTS_PAGE_SQL: &str = "SELECT a.id, a.name, a.album_count, a.cover_art, a.starred
     FROM artists_fts f
     JOIN artists a ON a.server_id = f.server_id AND a.id = f.id
     WHERE a.server_id = ?1 AND artists_fts MATCH ?2
     ORDER BY (f.rowid IN (SELECT rowid FROM artists_fts WHERE artists_fts MATCH ?3)) DESC,
              bm25(artists_fts, 1.0, 1.0, 10.0) ASC,
              f.rowid ASC
     LIMIT ?4 OFFSET ?5";

const ALBUMS_PAGE_SQL: &str =
    "SELECT a.id, a.name, a.artist, a.artist_id, a.song_count, a.duration,
                a.created, a.cover_art, a.year, a.genre, a.starred, a.rating
     FROM albums_fts f
     JOIN albums a ON a.server_id = f.server_id AND a.id = f.id
     WHERE a.server_id = ?1 AND albums_fts MATCH ?2
     ORDER BY (f.rowid IN (SELECT rowid FROM albums_fts WHERE albums_fts MATCH ?3)) DESC,
              bm25(albums_fts, 1.0, 1.0, 10.0, 5.0, 2.0) ASC,
              f.rowid ASC
     LIMIT ?4 OFFSET ?5";

/// Track year falls back to the album's year (`COALESCE` at column 5, the
/// position `map_track` reads): sync often knows the album year while the
/// track row carries none. Join, not schema surgery — both tables already
/// expose `year`.
const TRACKS_PAGE_SQL: &str = "SELECT t.id, t.title, t.album, t.artist, t.track,
                COALESCE(t.year, al.year), t.genre, t.cover_art,
                t.size, t.duration, t.bit_rate, t.path, t.album_id, t.artist_id, t.starred,
                t.track_gain, t.album_gain, t.track_peak, t.album_peak, t.rating,
                t.bit_depth, t.sampling_rate, t.channel_count, t.suffix
     FROM tracks_fts f
     JOIN tracks t ON t.server_id = f.server_id AND t.id = f.id
     LEFT JOIN albums al ON al.server_id = t.server_id AND al.id = t.album_id
     WHERE t.server_id = ?1 AND tracks_fts MATCH ?2
     ORDER BY (f.rowid IN (SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?3)) DESC,
              bm25(tracks_fts, 1.0, 1.0, 10.0, 5.0, 3.0, 1.0) ASC,
              f.rowid ASC
     LIMIT ?4 OFFSET ?5";

/// Paged local FTS5 search (ticket 16). One statement per requested section
/// — no N+1, everything answered from the local index.
pub(crate) fn search_local_paged_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    query: &str,
    section: SearchSection,
    limit: Option<u64>,
    offset: Option<u64>,
) -> AppResult<SearchResultsPage> {
    let (page_limit, offset) = clamp_search_page(limit, offset);
    let fetch = (page_limit + 1) as i64;
    let offset = offset as i64;

    let sanitized = sanitize_fts_input(query);
    if sanitized.is_empty() {
        return Ok(SearchResultsPage::empty());
    }
    let (match_expr, boost_expr) = build_fts_query(&sanitized);

    let (artists, has_more_artists) = if section.wants(SearchSection::Artists) {
        fetch_page(
            conn,
            ARTISTS_PAGE_SQL,
            rusqlite::params![server_id, &match_expr, &boost_expr, fetch, offset],
            map_artist,
            page_limit,
        )?
    } else {
        (Vec::new(), false)
    };

    let (albums, has_more_albums) = if section.wants(SearchSection::Albums) {
        fetch_page(
            conn,
            ALBUMS_PAGE_SQL,
            rusqlite::params![server_id, &match_expr, &boost_expr, fetch, offset],
            map_album,
            page_limit,
        )?
    } else {
        (Vec::new(), false)
    };

    let (tracks, has_more_tracks) = if section.wants(SearchSection::Tracks) {
        fetch_page(
            conn,
            TRACKS_PAGE_SQL,
            rusqlite::params![server_id, &match_expr, &boost_expr, fetch, offset],
            map_track,
            page_limit,
        )?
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

/// Three-argument convenience over `search_local_paged_inner` with default
/// paging across all sections. `cfg(test)`: production callers page through
/// the command below; `db.rs`'s migration tests still use this shape.
#[cfg(test)]
pub fn search_local_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    query: &str,
) -> AppResult<SearchResultsPage> {
    search_local_paged_inner(conn, server_id, query, SearchSection::All, None, None)
}

/// Local-first search: FTS5 over the in-memory index. Optional paging args
/// (all omitted → defaults): `section` scopes which sections are queried,
/// `limit` (default 30, clamped to `[1, 100]`) and `offset` page each
/// section; `has_more` in the response says whether another page exists.
pub fn search_local(
    query: String,
    section: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
    db_state: &DbState,
) -> AppResult<SearchResultsPage> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    let section = match section {
        None => SearchSection::All,
        Some(value) => SearchSection::parse(&value)?,
    };
    search_local_paged_inner(&conn, &sid, &query, section, limit, offset)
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

    /// Multi-word queries keep the AND-of-prefixes recall *and* gain a
    /// quoted phrase branch for ranking.
    #[test]
    fn multi_word_query_produces_phrase_plus_and_prefix() {
        let sanitized = sanitize_fts_input("  OK  Computer  ");
        let (fts_query, boost) = build_fts_query(&sanitized);
        assert_eq!(boost, "\"OK Computer\"*");
        assert_eq!(fts_query, "\"OK Computer\"* OR (OK* AND Computer*)");
    }

    #[test]
    fn sanitize_truncates_multibyte_without_panic() {
        // Each char is 3 bytes in UTF-8; 200-byte cut can land mid-char.
        let long = "日".repeat(100); // 300 bytes
        let result = sanitize_fts_input(&long);
        assert!(result.len() <= 200);
        assert!(!result.is_empty());
    }

    #[test]
    fn search_local_inner_and_requires_all_terms() {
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

        // Both terms in album name → match under AND
        let res = search_local_inner(&conn, "", "OK Computer").unwrap();
        assert_eq!(res.albums.len(), 1);

        // One term present, one absent → AND yields empty (not OR broad match)
        let res = search_local_inner(&conn, "", "OK Kid").unwrap();
        assert!(res.albums.is_empty());

        // Single term still prefix-matches
        let res = search_local_inner(&conn, "", "radio").unwrap();
        assert_eq!(res.artists.len(), 1);
        assert_eq!(res.artists[0].name, "Radiohead");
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
        let res = search_local_inner(&conn, "", "radiohead").unwrap();
        assert_eq!(res.artists.len(), 1);
        assert_eq!(res.artists[0].name, "Radiohead");

        // Search album multi-word (AND — both tokens in name)
        let res = search_local_inner(&conn, "", "OK Computer").unwrap();
        assert_eq!(res.albums.len(), 1);
        assert_eq!(res.albums[0].name, "OK Computer");

        // Search track
        let res = search_local_inner(&conn, "", "Paranoid").unwrap();
        assert_eq!(res.tracks.len(), 1);
        assert_eq!(res.tracks[0].title, "Paranoid Android");

        // Punctuation stripped → single term still matches
        let res = search_local_inner(&conn, "", "Radiohead!").unwrap();
        assert_eq!(res.artists.len(), 1);

        // Search empty
        let res = search_local_inner(&conn, "", "   ").unwrap();
        assert!(res.artists.is_empty() && res.albums.is_empty() && res.tracks.is_empty());
    }

    #[test]
    fn search_scoped_to_server() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES ('srv-a', 'ar-1', 'RadioheadA')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES ('srv-b', 'ar-1', 'RadioheadB')",
            [],
        )
        .unwrap();

        let res = search_local_inner(&conn, "srv-a", "Radiohead").unwrap();
        assert_eq!(res.artists.len(), 1);
        assert_eq!(res.artists[0].name, "RadioheadA");

        let res = search_local_inner(&conn, "srv-b", "Radiohead").unwrap();
        assert_eq!(res.artists.len(), 1);
        assert_eq!(res.artists[0].name, "RadioheadB");

        // Un-scoped ('' = no active server) sees nothing
        let res = search_local_inner(&conn, "", "Radiohead").unwrap();
        assert!(res.artists.is_empty());
    }

    // -----------------------------------------------------------------------
    // Ticket 16: paging
    // -----------------------------------------------------------------------

    /// Seed `n` tracks whose titles all contain `term`.
    fn seed_tracks(conn: &rusqlite::Connection, term: &str, n: usize) {
        for i in 0..n {
            conn.execute(
                "INSERT INTO tracks (server_id, id, title, artist, duration)
                 VALUES ('', ?1, ?2, 'Seeder', 100)",
                rusqlite::params![format!("tr-{i:03}"), format!("{term} track {i}")],
            )
            .unwrap();
        }
    }

    fn paged_tracks(
        conn: &rusqlite::Connection,
        query: &str,
        limit: Option<u64>,
        offset: Option<u64>,
    ) -> SearchResultsPage {
        search_local_paged_inner(conn, "", query, SearchSection::Tracks, limit, offset).unwrap()
    }

    #[test]
    fn paging_walks_pages_without_dupes_or_skips() {
        let conn = in_memory_db();
        seed_tracks(&conn, "pageq", 45);

        let mut seen: Vec<String> = Vec::new();
        let mut offset = 0u64;
        let mut pages = 0;
        loop {
            let page = paged_tracks(&conn, "pageq", Some(10), Some(offset));
            assert!(page.tracks.len() <= 10, "page larger than limit");
            let has_more = page.has_more.tracks;
            if page.tracks.is_empty() {
                break;
            }
            seen.extend(page.tracks.iter().map(|t| t.id.clone()));
            offset += 10;
            pages += 1;
            assert!(pages <= 10, "runaway paging");
            if !has_more {
                break;
            }
        }

        assert_eq!(pages, 5, "45 rows at limit 10 = 5 pages");
        assert_eq!(seen.len(), 45);
        let mut sorted = seen.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 45, "no duplicate rows across pages");
        // No skips either: every seeded id was served exactly once.
        for i in 0..45 {
            assert!(seen.contains(&format!("tr-{i:03}")), "missing tr-{i:03}");
        }
    }

    #[test]
    fn has_more_exact_at_page_boundary() {
        let conn = in_memory_db();
        seed_tracks(&conn, "boundary", 10);
        let page = paged_tracks(&conn, "boundary", Some(10), Some(0));
        assert_eq!(page.tracks.len(), 10);
        assert!(
            !page.has_more.tracks,
            "exactly-limit results must report has_more=false"
        );

        let conn = in_memory_db();
        seed_tracks(&conn, "boundary", 11);
        let page = paged_tracks(&conn, "boundary", Some(10), Some(0));
        assert_eq!(page.tracks.len(), 10, "extra row is dropped, not served");
        assert!(page.has_more.tracks, "an 11th row must signal has_more");

        // Offset past the end → empty page, no more.
        let page = paged_tracks(&conn, "boundary", Some(10), Some(500));
        assert!(page.tracks.is_empty());
        assert!(!page.has_more.tracks);
    }

    #[test]
    fn paging_params_are_clamped_and_validated() {
        let conn = in_memory_db();
        seed_tracks(&conn, "limq", 45);

        // limit below the range → clamped up to 1
        let page = paged_tracks(&conn, "limq", Some(0), Some(0));
        assert_eq!(page.tracks.len(), 1);
        assert!(page.has_more.tracks);

        // limit above the range → clamped to SEARCH_PAGE_MAX (all 45 fit)
        let page = paged_tracks(&conn, "limq", Some(10_000), Some(0));
        assert_eq!(page.tracks.len(), 45);
        assert!(!page.has_more.tracks);

        // Negative-ish offsets are impossible (u64) and the inner clamp
        // caps them at i64::MAX — a huge offset simply returns nothing.
        let page = paged_tracks(&conn, "limq", Some(10), Some(u64::MAX));
        assert!(page.tracks.is_empty());
        assert!(!page.has_more.tracks);
    }

    #[test]
    fn section_scopes_results_and_rejects_unknown_values() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('ar-s', 'Scopect Band')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('ar-seed', 'Seeder')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al-s', 'Scopect Album', 'Scopect Band', 'ar-s')",
            [],
        )
        .unwrap();
        seed_tracks(&conn, "scopect", 3);

        // Tracks section: only tracks populated, others untouched.
        let page =
            search_local_paged_inner(&conn, "", "scopect", SearchSection::Tracks, None, None)
                .unwrap();
        assert_eq!(page.tracks.len(), 3);
        assert!(page.artists.is_empty());
        assert!(page.albums.is_empty());
        assert!(!page.has_more.artists && !page.has_more.albums);

        // Artists section: only artists populated.
        let page =
            search_local_paged_inner(&conn, "", "scopect", SearchSection::Artists, None, None)
                .unwrap();
        assert_eq!(page.artists.len(), 1);
        assert_eq!(page.artists[0].id, "ar-s");
        assert!(page.tracks.is_empty());
        assert!(page.albums.is_empty());

        // Unknown section values are rejected at the boundary.
        assert!(SearchSection::parse("bogus").is_err());
        assert!(SearchSection::parse("").is_err());
        assert_eq!(
            SearchSection::parse("tracks").unwrap(),
            SearchSection::Tracks
        );
        assert_eq!(SearchSection::parse("all").unwrap(), SearchSection::All);
    }

    // -----------------------------------------------------------------------
    // Ticket 16: ranking
    // -----------------------------------------------------------------------

    /// Both titles carry the same tokens (identical bm25) and the scattered
    /// one is inserted first (lower rowid), so only the phrase boost can
    /// put the adjacent match on top.
    #[test]
    fn ranking_phrase_match_outranks_scattered_terms() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO tracks (id, title, artist, duration) VALUES ('t-scatter', 'Beta Gamma Alpha', 'Seeder', 100)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, artist, duration) VALUES ('t-phrase', 'Alpha Beta Gamma', 'Seeder', 100)",
            [],
        )
        .unwrap();

        let page = paged_tracks(&conn, "alpha beta", None, None);
        assert_eq!(page.tracks.len(), 2, "both docs match via the AND branch");
        assert_eq!(
            page.tracks[0].id, "t-phrase",
            "adjacent (phrase) match must rank above scattered terms"
        );
        assert_eq!(page.tracks[1].id, "t-scatter");
    }

    #[test]
    fn ranking_phrase_boost_applies_to_albums_too() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('ar-r', 'Ranks')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al-scatter', 'Beta Gamma Alpha', 'Ranks', 'ar-r')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id) VALUES ('al-phrase', 'Alpha Beta Gamma', 'Ranks', 'ar-r')",
            [],
        )
        .unwrap();

        let page =
            search_local_paged_inner(&conn, "", "alpha beta", SearchSection::Albums, None, None)
                .unwrap();
        assert_eq!(page.albums.len(), 2);
        assert_eq!(page.albums[0].id, "al-phrase");
        assert_eq!(page.albums[1].id, "al-scatter");
    }

    // -----------------------------------------------------------------------
    // Ticket 16: year column + short queries
    // -----------------------------------------------------------------------

    #[test]
    fn year_present_in_album_and_track_results() {
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('ar-y', 'Yearband')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (id, name, artist, artist_id, year)
             VALUES ('al-y', 'Millenium Album', 'Yearband', 'ar-y', 1997)",
            [],
        )
        .unwrap();
        // Track without its own year → derived from the album via the join.
        conn.execute(
            "INSERT INTO tracks (id, title, duration, album_id, artist_id)
             VALUES ('t-derive', 'Millenium Song', 100, 'al-y', 'ar-y')",
            [],
        )
        .unwrap();
        // Track with its own year keeps it.
        conn.execute(
            "INSERT INTO tracks (id, title, year, duration, album_id, artist_id)
             VALUES ('t-own', 'Millenium Other', 2001, 100, 'al-y', 'ar-y')",
            [],
        )
        .unwrap();

        let page = search_local_inner(&conn, "", "millenium").unwrap();
        assert_eq!(page.albums.len(), 1);
        assert_eq!(page.albums[0].year, Some(1997), "album year surfaced");

        assert_eq!(page.tracks.len(), 2);
        let derive = page.tracks.iter().find(|t| t.id == "t-derive").unwrap();
        let own = page.tracks.iter().find(|t| t.id == "t-own").unwrap();
        assert_eq!(
            derive.year,
            Some(1997),
            "track year falls back to the album year"
        );
        assert_eq!(own.year, Some(2001), "explicit track year wins");
    }

    #[test]
    fn short_query_is_prefix_only_without_phrase() {
        let (match_expr, boost) = build_fts_query("ra");
        assert_eq!(match_expr, "ra*");
        assert!(!match_expr.contains('"'), "short query: no phrase");
        assert_eq!(boost, match_expr, "boost mirrors match → pure bm25 order");

        let (multi, multi_boost) = build_fts_query("radiohead karma");
        assert!(multi.contains("\"radiohead karma\"*"));
        assert_eq!(multi_boost, "\"radiohead karma\"*");

        // Functional: two-char prefix still matches through the page query.
        let conn = in_memory_db();
        conn.execute(
            "INSERT INTO artists (id, name) VALUES ('ar1', 'Radiohead')",
            [],
        )
        .unwrap();
        let page = search_local_inner(&conn, "", "ra").unwrap();
        assert_eq!(page.artists.len(), 1);
    }
}
