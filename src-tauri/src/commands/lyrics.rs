use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::subsonic_client::{LyricsApiClient, StructuredLyrics, SubsonicClient};
use rusqlite::OptionalExtension;
use tauri::State;

/// Prefer synced lyrics, then main-lang, then first available.
pub fn pick_best_lyrics(entries: &[StructuredLyrics]) -> Option<&StructuredLyrics> {
    if entries.is_empty() {
        return None;
    }
    entries
        .iter()
        .find(|l| l.synced.unwrap_or(false))
        .or_else(|| entries.iter().find(|l| l.lang.as_deref() != Some("xxx")))
        .or(entries.first())
}

/// Resolve legacy `getLyrics` hints (artist, title) for a track from the
/// local row. No row → `(None, None)`; missing/blank artist disables the
/// fallback (both hints are required). Pure over the connection so it's
/// testable without Tauri state.
fn track_hint_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    song_id: &str,
) -> AppResult<(Option<String>, Option<String>)> {
    let row: Option<(Option<String>, String)> = conn
        .query_row(
            "SELECT artist, title FROM tracks WHERE server_id = ?1 AND id = ?2",
            rusqlite::params![server_id, song_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match row {
        Some((artist, title)) => (
            artist.filter(|a| !a.trim().is_empty()),
            Some(title).filter(|t| !t.trim().is_empty()),
        ),
        // Not synced locally → no hints → primary path only.
        None => (None, None),
    })
}

/// Structured lyrics for the player. OpenSubsonic `getLyricsBySongId` first;
/// when the server doesn't implement it, fall back to legacy `getLyrics`
/// using artist/title resolved from the local track row (ticket 37).
/// Response shape is unchanged: an empty array means "no lyrics".
#[tauri::command]
pub async fn get_lyrics(
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, SubsonicClient>,
    song_id: String,
) -> AppResult<Vec<StructuredLyrics>> {
    let auth = auth_state.get()?;
    let hint = {
        let conn = db_state
            .conn
            .lock()
            .map_err(|e| AppError::System(e.to_string()))?;
        let sid = db_state.active_server_id()?;
        track_hint_inner(&conn, &sid, &song_id)?
    };
    client
        .get_lyrics_with_fallback(&auth, &song_id, hint.0.as_deref(), hint.1.as_deref())
        .await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;
    use crate::test_helpers::shared::test_auth;

    fn line(start: Option<i64>, value: &str) -> crate::subsonic_client::LyricsLine {
        crate::subsonic_client::LyricsLine {
            start,
            value: value.into(),
        }
    }

    #[test]
    fn empty_returns_none() {
        assert!(pick_best_lyrics(&[]).is_none());
    }

    #[test]
    fn prefers_synced() {
        let entries = vec![
            StructuredLyrics {
                synced: Some(false),
                lang: Some("eng".into()),
                line: vec![line(None, "plain")],
                ..Default::default()
            },
            StructuredLyrics {
                synced: Some(true),
                lang: Some("eng".into()),
                line: vec![line(Some(0), "synced")],
                ..Default::default()
            },
        ];
        let best = pick_best_lyrics(&entries).unwrap();
        assert!(best.synced.unwrap_or(false));
        assert_eq!(best.line[0].value, "synced");
    }

    #[test]
    fn falls_back_to_first_when_none_synced() {
        let entries = vec![StructuredLyrics {
            synced: Some(false),
            lang: Some("eng".into()),
            line: vec![line(None, "plain")],
            ..Default::default()
        }];
        let best = pick_best_lyrics(&entries).unwrap();
        assert_eq!(best.line[0].value, "plain");
    }

    #[test]
    fn skips_xxx_lang_when_possible() {
        let entries = vec![
            StructuredLyrics {
                synced: Some(false),
                lang: Some("xxx".into()),
                line: vec![line(None, "unknown-lang")],
                ..Default::default()
            },
            StructuredLyrics {
                synced: Some(false),
                lang: Some("eng".into()),
                line: vec![line(None, "eng-lang")],
                ..Default::default()
            },
        ];
        let best = pick_best_lyrics(&entries).unwrap();
        assert_eq!(best.line[0].value, "eng-lang");
    }

    /// Rows must live under the test auth's server id (scoped queries).
    fn sid() -> String {
        test_auth().server_id()
    }

    #[test]
    fn track_hint_resolves_artist_and_title() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, artist, duration)
             VALUES (?1, 'tr-1', 'Song Name', 'Artist Name', 180)",
            rusqlite::params![sid()],
        )
        .unwrap();
        let (artist, title) = track_hint_inner(&conn, &sid(), "tr-1").unwrap();
        assert_eq!(artist.as_deref(), Some("Artist Name"));
        assert_eq!(title.as_deref(), Some("Song Name"));
        // Unknown song → no hints at all (fallback disabled).
        let (artist, title) = track_hint_inner(&conn, &sid(), "missing").unwrap();
        assert!(artist.is_none() && title.is_none());
    }

    #[test]
    fn track_hint_missing_artist_disables_fallback() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration)
             VALUES (?1, 'tr-1', 'Song Name', 180)",
            rusqlite::params![sid()],
        )
        .unwrap();
        // Legacy `getLyrics` needs BOTH hints — no artist → (None, _).
        let (artist, _) = track_hint_inner(&conn, &sid(), "tr-1").unwrap();
        assert!(artist.is_none());
    }
}
