use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::queries::tracks::{map_track, TrackRow};
use crate::subsonic_client::LyricsLine;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const MAX_PINNED_COMFORTS: i64 = 5;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct PinnedComfortRow {
    pub kind: String,
    pub entity_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub cover_art: Option<String>,
    pub sort_order: i32,
    pub created_at: String,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EqProfileDto {
    pub preset_id: String,
    pub bands: Vec<f32>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputPreferenceDto {
    pub device_id: Option<String>,
    pub device_name: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct CachedLyricsRow {
    pub synced: bool,
    pub lines: Vec<LyricsLine>,
    pub source: String,
}

fn validate_comfort_kind(kind: &str) -> AppResult<&str> {
    match kind {
        "album" | "playlist" | "artist" => Ok(kind),
        _ => Err(AppError::System("Unsupported pinned item type".into())),
    }
}

pub async fn get_pinned_comforts(db_state: &DbState) -> AppResult<Vec<PinnedComfortRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_pinned_comforts_inner(&conn, &sid)
}

pub(crate) fn get_pinned_comforts_inner(
    conn: &Connection,
    server_id: &str,
) -> AppResult<Vec<PinnedComfortRow>> {
    let mut stmt = conn.prepare(
        "SELECT kind, entity_id, title, subtitle, cover_art, sort_order, created_at
         FROM pinned_comforts
         WHERE server_id = ?1
         ORDER BY sort_order ASC, created_at ASC",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![server_id], |row| {
            Ok(PinnedComfortRow {
                kind: row.get(0)?,
                entity_id: row.get(1)?,
                title: row.get(2)?,
                subtitle: row.get(3)?,
                cover_art: row.get(4)?,
                sort_order: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub async fn toggle_pinned_comfort(
    kind: String,
    entity_id: String,
    title: String,
    subtitle: Option<String>,
    cover_art: Option<String>,
    db_state: &DbState,
) -> AppResult<bool> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    toggle_pinned_comfort_inner(
        &conn,
        &sid,
        &kind,
        &entity_id,
        &title,
        subtitle.as_deref(),
        cover_art.as_deref(),
    )
}

pub(crate) fn toggle_pinned_comfort_inner(
    conn: &Connection,
    server_id: &str,
    kind: &str,
    entity_id: &str,
    title: &str,
    subtitle: Option<&str>,
    cover_art: Option<&str>,
) -> AppResult<bool> {
    let kind = validate_comfort_kind(kind)?;
    let entity_id = entity_id.trim();
    let title = title.trim();
    if entity_id.is_empty() || title.is_empty() {
        return Err(AppError::System("Pinned item requires id and title".into()));
    }

    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pinned_comforts
         WHERE server_id = ?1 AND kind = ?2 AND entity_id = ?3",
        rusqlite::params![server_id, kind, entity_id],
        |r| r.get(0),
    )?;
    if exists > 0 {
        conn.execute(
            "DELETE FROM pinned_comforts
             WHERE server_id = ?1 AND kind = ?2 AND entity_id = ?3",
            rusqlite::params![server_id, kind, entity_id],
        )?;
        return Ok(false);
    }

    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pinned_comforts WHERE server_id = ?1",
        rusqlite::params![server_id],
        |r| r.get(0),
    )?;
    if count >= MAX_PINNED_COMFORTS {
        return Err(AppError::System("Up to 5 pinned comforts supported".into()));
    }

    let next_order: i32 = conn.query_row(
        "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM pinned_comforts WHERE server_id = ?1",
        rusqlite::params![server_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO pinned_comforts (server_id, kind, entity_id, title, subtitle, cover_art, sort_order)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![server_id, kind, entity_id, title, subtitle, cover_art, next_order],
    )?;
    Ok(true)
}

pub async fn reorder_pinned_comforts(
    items: Vec<(String, String)>,
    db_state: &DbState,
) -> AppResult<()> {
    let mut conn = db_state
        .conn
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    reorder_pinned_comforts_inner(&mut conn, &sid, &items)
}

pub(crate) fn reorder_pinned_comforts_inner(
    conn: &mut Connection,
    server_id: &str,
    items: &[(String, String)],
) -> AppResult<()> {
    let tx = conn.transaction()?;
    for (idx, (kind, entity_id)) in items.iter().enumerate() {
        let kind = validate_comfort_kind(kind)?;
        tx.execute(
            "UPDATE pinned_comforts
             SET sort_order = ?1
             WHERE server_id = ?2 AND kind = ?3 AND entity_id = ?4",
            rusqlite::params![idx as i32, server_id, kind, entity_id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub async fn get_quiet_ritual_tracks(
    ritual_kind: String,
    limit: Option<u64>,
    db_state: &DbState,
) -> AppResult<Vec<TrackRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_quiet_ritual_tracks_inner(&conn, &sid, &ritual_kind, limit)
}

pub(crate) fn get_quiet_ritual_tracks_inner(
    conn: &Connection,
    server_id: &str,
    ritual_kind: &str,
    limit: Option<u64>,
) -> AppResult<Vec<TrackRow>> {
    let limit = limit.unwrap_or(25).clamp(1, 50) as i64;
    let sql = match ritual_kind {
        "unwind" => {
            "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix
             FROM tracks
             WHERE server_id = ?1
             ORDER BY
               CASE
                 WHEN LOWER(COALESCE(genre, '')) IN ('ambient', 'acoustic', 'jazz', 'classical', 'folk', 'chill', 'lo-fi', 'downtempo') THEN 0
                 WHEN starred IS NOT NULL THEN 1
                 ELSE 2
               END ASC,
               COALESCE(duration, 0) DESC,
               rowid ASC
             LIMIT ?2"
        }
        "focus" => {
            "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix
             FROM tracks
             WHERE server_id = ?1
             ORDER BY
               CASE
                 WHEN LOWER(COALESCE(genre, '')) IN ('ambient', 'electronic', 'classical', 'instrumental', 'jazz', 'post-rock') THEN 0
                 ELSE 1
               END ASC,
               COALESCE(duration, 0) DESC,
               COALESCE(album_id, '') ASC,
               COALESCE(track, 0) ASC
             LIMIT ?2"
        }
        "night_revisit" => {
            "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix
             FROM tracks
             WHERE server_id = ?1
             ORDER BY
               CASE WHEN starred IS NOT NULL THEN 0 ELSE 1 END ASC,
               COALESCE(play_count, 0) DESC,
               COALESCE(last_played_at, '') ASC,
               rowid DESC
             LIMIT ?2"
        }
        _ => return Err(AppError::System("Unsupported ritual type".into())),
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt
        .query_map(rusqlite::params![server_id, limit], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub async fn get_eq_profile(db_state: &DbState) -> AppResult<Option<EqProfileDto>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_eq_profile_inner(&conn, &sid)
}

pub(crate) fn get_eq_profile_inner(
    conn: &Connection,
    server_id: &str,
) -> AppResult<Option<EqProfileDto>> {
    let row: Option<(String, String)> = conn
        .query_row(
            "SELECT preset_id, bands_json FROM eq_profiles WHERE server_id = ?1",
            rusqlite::params![server_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((preset_id, bands_json)) = row else {
        return Ok(None);
    };
    let bands: Vec<f32> = serde_json::from_str(&bands_json).unwrap_or_else(|_| vec![0.0; 10]);
    if bands.len() != 10 {
        return Ok(None);
    }
    Ok(Some(EqProfileDto { preset_id, bands }))
}

pub async fn save_eq_profile(
    preset_id: String,
    bands: Vec<f32>,
    db_state: &DbState,
) -> AppResult<()> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    save_eq_profile_inner(&conn, &sid, &preset_id, &bands)
}

pub(crate) fn save_eq_profile_inner(
    conn: &Connection,
    server_id: &str,
    preset_id: &str,
    bands: &[f32],
) -> AppResult<()> {
    if bands.len() != 10 {
        return Err(AppError::System("EQ profile requires 10 bands".into()));
    }
    let clamped: Vec<f32> = bands
        .iter()
        .map(|g| {
            if g.is_finite() {
                g.clamp(-12.0, 12.0)
            } else {
                0.0
            }
        })
        .collect();
    let preset = if preset_id.trim().is_empty() {
        "custom"
    } else {
        preset_id.trim()
    };
    let json = serde_json::to_string(&clamped)
        .map_err(|e| AppError::System(format!("serialize eq: {e}")))?;
    conn.execute(
        "INSERT INTO eq_profiles (server_id, preset_id, bands_json, updated_at)
         VALUES (?1, ?2, ?3, datetime('now'))
         ON CONFLICT(server_id) DO UPDATE SET
           preset_id = excluded.preset_id,
           bands_json = excluded.bands_json,
           updated_at = datetime('now')",
        rusqlite::params![server_id, preset, json],
    )?;
    Ok(())
}

pub async fn get_audio_output_preference(
    db_state: &DbState,
) -> AppResult<Option<AudioOutputPreferenceDto>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_audio_output_preference_inner(&conn, &sid)
}

pub(crate) fn get_audio_output_preference_inner(
    conn: &Connection,
    server_id: &str,
) -> AppResult<Option<AudioOutputPreferenceDto>> {
    let row: Option<(Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT device_id, device_name FROM audio_output_preferences WHERE server_id = ?1",
            rusqlite::params![server_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((device_id, device_name)) = row else {
        return Ok(None);
    };
    let device_id = device_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"));
    if device_id.is_none() {
        return Ok(None);
    }
    let device_name = device_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Ok(Some(AudioOutputPreferenceDto {
        device_id,
        device_name,
    }))
}

pub async fn save_audio_output_preference(
    device_id: Option<String>,
    device_name: Option<String>,
    db_state: &DbState,
) -> AppResult<()> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    save_audio_output_preference_inner(&conn, &sid, device_id.as_deref(), device_name.as_deref())
}

pub(crate) fn save_audio_output_preference_inner(
    conn: &Connection,
    server_id: &str,
    device_id: Option<&str>,
    device_name: Option<&str>,
) -> AppResult<()> {
    let normalized_id = device_id
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"));
    let Some(id) = normalized_id else {
        conn.execute(
            "DELETE FROM audio_output_preferences WHERE server_id = ?1",
            rusqlite::params![server_id],
        )?;
        return Ok(());
    };
    let normalized_name = device_name.map(str::trim).filter(|s| !s.is_empty());
    conn.execute(
        "INSERT INTO audio_output_preferences (server_id, device_id, device_name, updated_at)
         VALUES (?1, ?2, ?3, datetime('now'))
         ON CONFLICT(server_id) DO UPDATE SET
           device_id = excluded.device_id,
           device_name = excluded.device_name,
           updated_at = datetime('now')",
        rusqlite::params![server_id, id, normalized_name],
    )?;
    Ok(())
}

pub fn get_cached_lyrics_inner(
    conn: &Connection,
    server_id: &str,
    track_id: &str,
) -> AppResult<Option<CachedLyricsRow>> {
    let row: Option<(i64, String, String)> = conn
        .query_row(
            "SELECT synced, lines_json, source FROM lyrics_cache
             WHERE server_id = ?1 AND track_id = ?2",
            rusqlite::params![server_id, track_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((synced, lines_json, source)) = row else {
        return Ok(None);
    };
    let lines: Vec<LyricsLine> = serde_json::from_str(&lines_json).unwrap_or_default();
    if lines.is_empty() {
        return Ok(None);
    }
    Ok(Some(CachedLyricsRow {
        synced: synced != 0,
        lines,
        source,
    }))
}

pub fn put_cached_lyrics_inner(
    conn: &Connection,
    server_id: &str,
    track_id: &str,
    synced: bool,
    lines: &[LyricsLine],
    source: &str,
) -> AppResult<()> {
    let json = serde_json::to_string(lines)
        .map_err(|e| AppError::System(format!("serialize lyrics: {e}")))?;
    conn.execute(
        "INSERT INTO lyrics_cache (server_id, track_id, synced, lines_json, source, fetched_at)
         VALUES (?1, ?2, ?3, ?4, ?5, datetime('now'))
         ON CONFLICT(server_id, track_id) DO UPDATE SET
           synced = excluded.synced,
           lines_json = excluded.lines_json,
           source = excluded.source,
           fetched_at = datetime('now')",
        rusqlite::params![
            server_id,
            track_id,
            if synced { 1 } else { 0 },
            json,
            source
        ],
    )?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn toggle_pinned_comfort_enforces_limit_of_five() {
        let conn = db::in_memory_db();
        for i in 0..5 {
            let pinned = toggle_pinned_comfort_inner(
                &conn,
                "srv-1",
                "album",
                &format!("al-{i}"),
                &format!("Album {i}"),
                Some("Artist"),
                None,
            )
            .unwrap();
            assert!(pinned);
        }
        let err = toggle_pinned_comfort_inner(
            &conn,
            "srv-1",
            "album",
            "al-5",
            "Album 5",
            Some("Artist"),
            None,
        )
        .unwrap_err();
        assert!(err.to_string().contains("5"));

        // Toggling an existing pin removes it cleanly.
        let unpinned = toggle_pinned_comfort_inner(
            &conn,
            "srv-1",
            "album",
            "al-2",
            "Album 2",
            Some("Artist"),
            None,
        )
        .unwrap();
        assert!(!unpinned);
        assert_eq!(get_pinned_comforts_inner(&conn, "srv-1").unwrap().len(), 4);
    }

    #[test]
    fn eq_profile_roundtrip_clamps_values() {
        let conn = db::in_memory_db();
        save_eq_profile_inner(
            &conn,
            "srv-1",
            "warm_velvet",
            &[15.0, -15.0, 2.5, 1.0, 0.0, 0.0, -1.0, -1.5, -2.0, -2.0],
        )
        .unwrap();
        let loaded = get_eq_profile_inner(&conn, "srv-1").unwrap().unwrap();
        assert_eq!(loaded.preset_id, "warm_velvet");
        assert_eq!(loaded.bands[0], 12.0);
        assert_eq!(loaded.bands[1], -12.0);
    }

    #[test]
    fn quiet_rituals_are_server_scoped() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, genre, duration) VALUES ('srv-1', 't1', 'Still', 'Ambient', 320)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, genre, duration) VALUES ('srv-2', 't2', 'Noise', 'Ambient', 320)",
            [],
        )
        .unwrap();
        let rows = get_quiet_ritual_tracks_inner(&conn, "srv-1", "unwind", Some(10)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "t1");
    }

    #[test]
    fn audio_output_preference_is_server_scoped_and_clearable() {
        let conn = db::in_memory_db();
        save_audio_output_preference_inner(
            &conn,
            "srv-1",
            Some("wasapi:Speakers (USB DAC)"),
            Some("Speakers (USB DAC)"),
        )
        .unwrap();
        save_audio_output_preference_inner(
            &conn,
            "srv-2",
            Some("coreaudio:MacBook Pro Speakers"),
            Some("MacBook Pro Speakers"),
        )
        .unwrap();

        let p1 = get_audio_output_preference_inner(&conn, "srv-1")
            .unwrap()
            .unwrap();
        assert_eq!(p1.device_id.as_deref(), Some("wasapi:Speakers (USB DAC)"));
        assert_eq!(p1.device_name.as_deref(), Some("Speakers (USB DAC)"));

        let p2 = get_audio_output_preference_inner(&conn, "srv-2")
            .unwrap()
            .unwrap();
        assert_eq!(
            p2.device_id.as_deref(),
            Some("coreaudio:MacBook Pro Speakers")
        );

        save_audio_output_preference_inner(&conn, "srv-1", Some("default"), None).unwrap();
        assert!(get_audio_output_preference_inner(&conn, "srv-1")
            .unwrap()
            .is_none());
        assert!(get_audio_output_preference_inner(&conn, "srv-2")
            .unwrap()
            .is_some());
    }
}
