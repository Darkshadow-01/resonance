//! Allowlisted SQL sort parameters (ticket 31).
//!
//! `sort_by` / `sort_dir` arrive as free-form strings over IPC and must never
//! reach a SQL string. Each entity publishes an allowlist of [`SortKey`]s: a
//! key expands to a *pre-authored* expression, a direction to the literal
//! `ASC`/`DESC`. Anything else is rejected with [`AppError::System`] before a
//! statement is built, so the only user-influenced bytes in the final SQL are
//! ones the allowlist itself wrote.
//!
//! Expressions carry their own tie-breakers (`rowid`, `created`) so offset
//! paging cannot dup/skip rows, and are worded to ride the composite indexes
//! from ticket 12 where one exists (asserted by the EXPLAIN tests). Where no
//! covering index exists (`title`/`artist`/`albums` count sorts) SQLite sorts
//! the server partition in a temp b-tree — bounded by the caller's `LIMIT`,
//! same as any other non-indexed order.
//!
//! Deliberate omission: `get_albums_by_genre` / `get_albums_by_year` take no
//! sort params. Their pages are keyed by an opaque `(created, rowid)` cursor;
//! a caller-chosen order would have to be encoded into that cursor (and re-
//! validated on every page) to stay consistent. Those surfaces keep sorting
//! client-side over what is loaded.

use crate::error::{AppError, AppResult};

/// Sort direction. Accepted case-insensitively as `asc` / `desc` only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SortDir {
    Asc,
    Desc,
}

impl SortDir {
    fn sql(self) -> &'static str {
        match self {
            Self::Asc => "ASC",
            Self::Desc => "DESC",
        }
    }

    fn parse(raw: &str) -> AppResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "asc" => Ok(Self::Asc),
            "desc" => Ok(Self::Desc),
            other => Err(AppError::System(format!(
                "invalid sort_dir: {other:?} (expected \"asc\" or \"desc\")"
            ))),
        }
    }
}

/// One caller-facing sort key → the fixed SQL expression it expands to.
/// `default` is the direction applied when the caller omits `sort_dir` (it
/// matches the frontend's `KEY_DEFAULT_DIRS` in `src/lib/services/sort.ts`).
pub(crate) struct SortKey {
    pub key: &'static str,
    pub expr: &'static str,
    pub default: SortDir,
}

const ASC: SortDir = SortDir::Asc;
const DESC: SortDir = SortDir::Desc;

/// Resolve caller sort params against an allowlist into an `ORDER BY` body.
///
/// The direction is applied to **every** term of the expression (a partial
/// `name, rowid DESC` would mean `name ASC, rowid DESC`), so each expression
/// must be a comma-separated list of plain terms — which is also exactly
/// what the index-backed plans in the tests are written against.
///
/// * neither param → `Ok(None)`: caller keeps its default `ORDER BY` text
/// * unknown key → `Err` (never interpolated)
/// * unknown direction → `Err`, even when no key was given
/// * valid `sort_dir` alone → `Ok(None)` (a stored direction with no key)
pub(crate) fn order_by(
    keys: &[SortKey],
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
) -> AppResult<Option<String>> {
    let dir = sort_dir.map(SortDir::parse).transpose()?;
    let Some(raw_key) = sort_by else {
        return Ok(None);
    };
    let key = keys
        .iter()
        .find(|k| k.key == raw_key.trim())
        .ok_or_else(|| AppError::System(format!("invalid sort_by: {raw_key:?}")))?;
    let dir = dir.unwrap_or(key.default);
    let order = key
        .expr
        .split(',')
        .map(|term| format!("{} {}", term.trim(), dir.sql()))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(Some(order))
}

// ---------------------------------------------------------------------------
// Allowlists (keys mirror the SortOption lists in src/lib/services/sort.ts)
// ---------------------------------------------------------------------------

/// Library-wide album grids (`get_all_albums`). `added`/`year`/`genre`/
/// `starred` ride `idx_albums_server_created`, `..._year_created`,
/// `..._genre_created`, `..._starred`.
pub(crate) const ALBUM_KEYS: &[SortKey] = &[
    SortKey {
        key: "added",
        expr: "created, rowid",
        default: DESC,
    },
    SortKey {
        key: "title",
        expr: "name, rowid",
        default: ASC,
    },
    SortKey {
        key: "artist",
        expr: "artist, rowid",
        default: ASC,
    },
    SortKey {
        key: "year",
        expr: "year, created, rowid",
        default: DESC,
    },
    SortKey {
        key: "genre",
        expr: "genre, created, rowid",
        default: ASC,
    },
    SortKey {
        key: "starred",
        expr: "starred, rowid",
        default: DESC,
    },
];

/// Per-artist album list (`get_albums_by_artist`). Same keys as [`ALBUM_KEYS`]
/// but `year` breaks ties with `rowid`, not `created`: the `artist_id`
/// predicate already seeks `idx_albums_server_artist (server_id, artist_id,
/// year)`, whose remaining order is exactly `(year, rowid)` — a `created`
/// term would drop the plan onto a temp b-tree.
pub(crate) const ARTIST_ALBUM_KEYS: &[SortKey] = &[
    SortKey {
        key: "added",
        expr: "created, rowid",
        default: DESC,
    },
    SortKey {
        key: "title",
        expr: "name, rowid",
        default: ASC,
    },
    SortKey {
        key: "artist",
        expr: "artist, rowid",
        default: ASC,
    },
    SortKey {
        key: "year",
        expr: "year, rowid",
        default: DESC,
    },
    SortKey {
        key: "genre",
        expr: "genre, created, rowid",
        default: ASC,
    },
    SortKey {
        key: "starred",
        expr: "starred, rowid",
        default: DESC,
    },
];

/// Artist lists (`get_all_artists`). `name` rides
/// `idx_artists_server_name_nocase`; `starred` rides
/// `idx_artists_server_starred`; `albums` (count) has no index.
pub(crate) const ARTIST_KEYS: &[SortKey] = &[
    SortKey {
        key: "name",
        expr: "name COLLATE NOCASE, rowid",
        default: ASC,
    },
    SortKey {
        key: "albums",
        expr: "album_count, rowid",
        default: DESC,
    },
    SortKey {
        key: "starred",
        expr: "starred, rowid",
        default: DESC,
    },
];

/// Starred track lists (`get_starred`). `starred` rides
/// `idx_tracks_server_starred`; `play_count` exists for the ticket's
/// "play count" sort but has no index.
pub(crate) const TRACK_KEYS: &[SortKey] = &[
    SortKey {
        key: "starred",
        expr: "starred, rowid",
        default: DESC,
    },
    SortKey {
        key: "title",
        expr: "title, rowid",
        default: ASC,
    },
    SortKey {
        key: "artist",
        expr: "artist, rowid",
        default: ASC,
    },
    SortKey {
        key: "year",
        expr: "year, rowid",
        default: DESC,
    },
    SortKey {
        key: "genre",
        expr: "genre, rowid",
        default: ASC,
    },
    SortKey {
        key: "play_count",
        expr: "play_count, rowid",
        default: DESC,
    },
];

/// Playlist lists (`get_playlists`). `name` rides
/// `idx_playlists_server_name_nocase`; `created`/`tracks` have no index.
pub(crate) const PLAYLIST_KEYS: &[SortKey] = &[
    SortKey {
        key: "name",
        expr: "name COLLATE NOCASE, rowid",
        default: ASC,
    },
    SortKey {
        key: "created",
        expr: "created, rowid",
        default: DESC,
    },
    SortKey {
        key: "tracks",
        expr: "song_count, rowid",
        default: DESC,
    },
];

/// Downloads list (`get_downloaded_tracks`). Expressions use the join
/// aliases: `td` = `track_downloads`, `t` = `tracks`. No covering index —
/// the list is bounded by `LIST_PAGE_MAX`, so a sort over it is trivial.
pub(crate) const DOWNLOAD_KEYS: &[SortKey] = &[
    SortKey {
        key: "downloaded",
        expr: "td.downloaded_at, td.rowid",
        default: DESC,
    },
    SortKey {
        key: "title",
        expr: "t.title, td.rowid",
        default: ASC,
    },
    SortKey {
        key: "artist",
        expr: "t.artist, td.rowid",
        default: ASC,
    },
    SortKey {
        key: "album",
        expr: "t.album, td.rowid",
        default: ASC,
    },
];

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    /// Every allowlisted key resolves to exactly its authored expression.
    #[test]
    fn every_allowlisted_key_maps_to_its_expression() {
        for table in [
            ALBUM_KEYS,
            ARTIST_ALBUM_KEYS,
            ARTIST_KEYS,
            TRACK_KEYS,
            PLAYLIST_KEYS,
            DOWNLOAD_KEYS,
        ] {
            for key in table {
                let dir = match key.default {
                    SortDir::Asc => "ASC",
                    SortDir::Desc => "DESC",
                };
                let expected = key
                    .expr
                    .split(',')
                    .map(|t| format!("{} {dir}", t.trim()))
                    .collect::<Vec<_>>()
                    .join(", ");
                assert_eq!(
                    order_by(table, Some(key.key), None).unwrap().as_deref(),
                    Some(expected.as_str()),
                    "key {} expanded wrong",
                    key.key
                );
            }
        }
    }

    /// An explicit direction overrides the key default, case-insensitively.
    #[test]
    fn explicit_direction_overrides_default() {
        assert_eq!(
            order_by(ALBUM_KEYS, Some("title"), Some("DESC"))
                .unwrap()
                .as_deref(),
            Some("name DESC, rowid DESC")
        );
        assert_eq!(
            order_by(ALBUM_KEYS, Some("added"), Some("  asc "))
                .unwrap()
                .as_deref(),
            Some("created ASC, rowid ASC")
        );
    }

    /// No params → `None`: the caller keeps its default ORDER BY text.
    #[test]
    fn absent_params_keep_default_order() {
        assert!(order_by(ALBUM_KEYS, None, None).unwrap().is_none());
        // A stored direction without a key is harmless, not an error.
        assert!(order_by(ALBUM_KEYS, None, Some("desc")).unwrap().is_none());
    }

    /// Ticket 31: an injection attempt is rejected outright — never
    /// interpolated, never partially applied.
    #[test]
    fn injection_attempts_are_rejected() {
        let hostile = [
            "title; DROP TABLE tracks",
            "name) UNION SELECT * FROM tracks--",
            "created DESC; DELETE FROM albums",
            "1",
            "",
            "TITLE, (SELECT 1)",
        ];
        for table in [
            ALBUM_KEYS,
            ARTIST_ALBUM_KEYS,
            ARTIST_KEYS,
            TRACK_KEYS,
            PLAYLIST_KEYS,
            DOWNLOAD_KEYS,
        ] {
            for attempt in hostile {
                assert!(
                    order_by(table, Some(attempt), None).is_err(),
                    "hostile sort_by accepted: {attempt:?}"
                );
            }
        }
        for dir in ["asc; DROP TABLE tracks", "sideways", "1=1", "desc--"] {
            assert!(
                order_by(ALBUM_KEYS, Some("title"), Some(dir)).is_err(),
                "hostile sort_dir accepted: {dir:?}"
            );
        }
    }

    /// The rejection reaches the real query path too: a hostile `sort_by`
    /// fails before `prepare`, and the table it names is untouched.
    #[test]
    fn hostile_sort_by_fails_query_and_leaves_tables_intact() {
        let conn = db::in_memory_db();
        let err = crate::queries::albums::get_all_albums_inner(
            &conn,
            "",
            None,
            None,
            Some("name; DROP TABLE tracks"),
            None,
        )
        .unwrap_err();
        assert!(matches!(err, crate::error::AppError::System(_)));
        let still_there: i64 = conn
            .query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get(0))
            .unwrap();
        let _ = still_there; // table exists ⇒ the DROP never ran
    }
}
