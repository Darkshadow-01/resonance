//! Durable offline outbox for star/rating/playlist mutations.
//!
//! Enqueue applies the local library change and inserts an `offline_mutations`
//! row in ONE transaction — restart cannot lose the pending op or desync the
//! local view. Flush replays the server call in `created_at` order and deletes
//! the row on success, backs off transient failures, and drops permanent ones.
//! Rows are scoped to a `server_id` and cleared on switch/logout/wipe.
//! No-snapshot adds are mitigated at flush: one fetch, add-if-absent,
//! best-effort; remove/rename/reorder remain best-effort.

use crate::error::{AppError, AppResult};
use crate::queries::refresh_song_count;
use crate::rating::{apply_local_rating, rating_table_name};
use crate::star::{apply_local_star, star_table_name};
use crate::subsonic_client::{
    AuthConfig, PlaylistApiClient, RatingApiClient, Remote, StarApiClient, SubsonicClient,
    SyncApiClient,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Retry backoff window (seconds) for attempt_count 0-2: retry soon.
const BACKOFF_SOON_SEC: i64 = 30;
/// attempt_count 3-5: delay longer.
const BACKOFF_LATER_SEC: i64 = 300;
/// attempt_count beyond this: dead letter, drop the row.
const MAX_ATTEMPT: u32 = 5;

fn now_sec() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Backoff before the next attempt. `None` = dead letter (drop the row).
fn backoff_sec(attempt_count: u32) -> Option<i64> {
    match attempt_count {
        0..=2 => Some(BACKOFF_SOON_SEC),
        3..=MAX_ATTEMPT => Some(BACKOFF_LATER_SEC),
        _ => None,
    }
}

/// Permanent when the server REACHED and REFUSED: `check_status` only builds
/// `"<action> failed: ..."` from a valid Subsonic JSON failure response, so a
/// retry cannot succeed until server-side state changes (deleted playlist,
/// wrong credentials, insufficient permission). Connection/timeout/decode
/// errors carry other messages and stay transient (keep + back off).
fn is_permanent(err: &AppError) -> bool {
    match err {
        AppError::Network(msg) => msg.contains(" failed: "),
        _ => false,
    }
}

// --- Payloads (camelCase JSON produced by the frontend) ------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatePayload {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RenamePayload {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddTracksPayload {
    track_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveTracksPayload {
    indexes: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReorderPayload {
    track_ids: Vec<String>,
}

/// Ticket 35: `set` a rating (`0..=5`, `0` clears).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RatingPayload {
    rating: i32,
}

// --- Validation ----------------------------------------------------------

fn parse_payload<T: for<'de> Deserialize<'de>>(payload: &str, entity_type: &str) -> AppResult<T> {
    serde_json::from_str::<T>(payload)
        .map_err(|e| AppError::System(format!("invalid payload for {entity_type}: {e}")))
}

/// Snapshot of the last known-good server track ids, if the caller had one.
fn snapshot_ids(payload: &str) -> Option<Vec<String>> {
    let value = serde_json::from_str::<serde_json::Value>(payload).ok()?;
    Some(
        value
            .get("baseTrackIds")?
            .as_array()?
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
    )
}

/// Parse + range-check a rating mutation payload (`0..=5`, `0` clears).
fn parse_rating(payload: &str, entity_type: &str) -> AppResult<i32> {
    let p: RatingPayload = parse_payload(payload, entity_type)?;
    crate::rating::checked_rating(p.rating)
}

/// Reject unknown shapes before any SQL or transaction work.
fn validate(entity_type: &str, op_type: &str, entity_id: &str) -> AppResult<()> {
    let known = matches!(
        entity_type,
        "star_artist"
            | "star_album"
            | "star_song"
            | "rating_song"
            | "rating_album"
            | "playlist_create"
            | "playlist_update"
            | "playlist_delete"
            | "playlist_add_tracks"
            | "playlist_remove_tracks"
            | "playlist_reorder_tracks"
    );
    if !known {
        return Err(AppError::System(format!(
            "unknown mutation entity_type: {entity_type}"
        )));
    }
    let star = entity_type.starts_with("star_");
    if star {
        if !matches!(op_type, "star" | "unstar") {
            return Err(AppError::System(format!("invalid star op_type: {op_type}")));
        }
        if star_table_name(entity_type).is_none() {
            return Err(AppError::System(format!(
                "unmappable star entity_type: {entity_type}"
            )));
        }
    }
    let rating = entity_type.starts_with("rating_");
    if rating {
        if op_type != "set" {
            return Err(AppError::System(format!(
                "invalid rating op_type: {op_type}"
            )));
        }
        if rating_table_name(entity_type).is_err() {
            return Err(AppError::System(format!(
                "unmappable rating entity_type: {entity_type}"
            )));
        }
    }
    // create targets a playlist that does not exist yet — id assigned by server.
    if entity_id.is_empty() && entity_type != "playlist_create" {
        return Err(AppError::System(
            "mutation requires a non-empty entity_id".into(),
        ));
    }
    Ok(())
}

// --- Enqueue -------------------------------------------------------------

/// Apply the local library change (no server call) inside `conn`.
fn apply_local_change(
    conn: &Connection,
    server_id: &str,
    entity_type: &str,
    entity_id: &str,
    op_type: &str,
    payload: &str,
) -> AppResult<()> {
    match entity_type {
        "star_artist" | "star_album" | "star_song" => {
            let table = star_table_name(entity_type)
                .ok_or_else(|| AppError::System(format!("unmappable star type: {entity_type}")))?;
            apply_local_star(conn, server_id, table, entity_id, op_type == "star")?;
        }
        "rating_song" | "rating_album" => {
            let table = rating_table_name(entity_type)?;
            let rating = parse_rating(payload, entity_type)?;
            apply_local_rating(conn, server_id, table, entity_id, rating)?;
        }
        "playlist_create" => {
            // No server id yet — local row is inserted at flush success.
        }
        "playlist_update" => {
            let p: RenamePayload = parse_payload(payload, entity_type)?;
            local_rename_playlist(conn, server_id, entity_id, &p.name)?;
        }
        "playlist_delete" => local_delete_playlist(conn, server_id, entity_id)?,
        "playlist_add_tracks" => {
            let p: AddTracksPayload = parse_payload(payload, entity_type)?;
            for tid in &p.track_ids {
                local_add_track(conn, server_id, entity_id, tid)?;
            }
        }
        "playlist_remove_tracks" => {
            let p: RemoveTracksPayload = parse_payload(payload, entity_type)?;
            // Indexes replay in payload order, mirroring sequential enqueue.
            for idx in p.indexes {
                local_remove_track(conn, server_id, entity_id, idx)?;
            }
        }
        "playlist_reorder_tracks" => {
            let p: ReorderPayload = parse_payload(payload, entity_type)?;
            local_reorder_playlist(conn, server_id, entity_id, &p.track_ids)?;
        }
        other => return Err(AppError::System(format!("unknown entity_type: {other}"))),
    }
    Ok(())
}

/// Enqueue: local change + outbox row in one transaction. Returns row id.
pub fn enqueue_mutation_inner(
    conn: &mut Connection,
    server_id: &str,
    entity_type: &str,
    entity_id: &str,
    op_type: &str,
    payload: &str,
) -> AppResult<i64> {
    validate(entity_type, op_type, entity_id)?;
    // Payload must be valid JSON before we touch local state.
    serde_json::from_str::<serde_json::Value>(payload)
        .map_err(|e| AppError::System(format!("invalid mutation payload: {e}")))?;

    let tx = conn.transaction()?;
    apply_local_change(&tx, server_id, entity_type, entity_id, op_type, payload)?;
    tx.execute(
        "INSERT INTO offline_mutations
             (server_id, entity_type, entity_id, op_type, payload, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            server_id,
            entity_type,
            entity_id,
            op_type,
            payload,
            now_sec()
        ],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok(id)
}

pub fn upsert_playlist_row(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist: &crate::subsonic_client::Playlist,
) -> AppResult<()> {
    if playlist.id.is_empty() {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO playlists (server_id, id, name, comment, owner, song_count, duration, created, cover_art, smart)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(server_id, id) DO UPDATE SET
           name = excluded.name,
           comment = excluded.comment,
           owner = excluded.owner,
           song_count = excluded.song_count,
           duration = excluded.duration,
           created = excluded.created,
           cover_art = excluded.cover_art,
           smart = excluded.smart",
        rusqlite::params![
            server_id,
            playlist.id,
            playlist.name,
            playlist.comment,
            playlist.owner,
            playlist.song_count,
            playlist.duration,
            playlist.created,
            playlist.cover_art,
            playlist.is_smart()
        ],
    )?;
    Ok(())
}

/// Rebuild local track positions after a server-side remove (compact positions).
fn compact_positions(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE playlist_tracks SET position = (
             SELECT COUNT(*) FROM playlist_tracks p2
             WHERE p2.server_id = playlist_tracks.server_id
               AND p2.playlist_id = playlist_tracks.playlist_id
               AND p2.position < playlist_tracks.position
         )
         WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    Ok(())
}

// --- Local-only helpers -------------------------------------------------
// Shared by the online command path (server call first, then local) and the
// offline outbox enqueue (local change committed with the queued row, server
// call deferred to flush).

pub fn local_rename_playlist(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    name: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE playlists SET name = ?1 WHERE server_id = ?2 AND id = ?3",
        rusqlite::params![name, server_id, playlist_id],
    )?;
    Ok(())
}

pub fn local_delete_playlist(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    conn.execute(
        "DELETE FROM playlists WHERE server_id = ?1 AND id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    Ok(())
}

pub fn local_add_track(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    track_id: &str,
) -> AppResult<()> {
    // Only append if track exists locally (JOIN in get_playlist_tracks would drop orphans).
    let track_exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM tracks WHERE server_id = ?1 AND id = ?2)",
            rusqlite::params![server_id, track_id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if track_exists {
        let max_pos: Option<i64> = conn
            .query_row(
                "SELECT MAX(position) FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
                rusqlite::params![server_id, playlist_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let next = max_pos.map(|p| p + 1).unwrap_or(0);
        conn.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![server_id, playlist_id, track_id, next],
        )?;
    }
    refresh_song_count(conn, server_id, playlist_id)?;
    Ok(())
}

pub fn local_remove_track(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    index: u32,
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2 AND position = ?3",
        rusqlite::params![server_id, playlist_id, index],
    )?;
    compact_positions(conn, server_id, playlist_id)?;
    refresh_song_count(conn, server_id, playlist_id)?;
    Ok(())
}

pub fn local_reorder_playlist(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    for (i, tid) in track_ids.iter().enumerate() {
        conn.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![server_id, playlist_id, tid, i as i64],
        )?;
    }
    refresh_song_count(conn, server_id, playlist_id)?;
    Ok(())
}

/// Local song count for a playlist (flush reads it before a server reorder).
pub fn local_track_count(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
        |r| r.get::<_, i64>(0),
    )?)
}

/// Drop all queued mutations for one server (switch/logout/remove/wipe).
pub fn clear_for_server(conn: &Connection, server_id: &str) -> AppResult<usize> {
    Ok(conn.execute(
        "DELETE FROM offline_mutations WHERE server_id = ?1",
        params![server_id],
    )?)
}

// --- Flush ---------------------------------------------------------------

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlushReport {
    /// Rows replayed and server-confirmed.
    pub flushed: u32,
    /// Rows kept for retry after a transient failure (flush stops there).
    pub failed: u32,
    /// Rows dropped: permanent server refusal or dead letter.
    pub dropped: u32,
    /// Subset of `dropped` targeting playlists (frontend toasts these).
    pub dropped_playlists: u32,
    /// Rows still inside their backoff window.
    pub skipped: u32,
    /// Playlist ids whose rows were discarded (server changed underneath).
    pub conflicts: Vec<String>,
    /// Playlists whose queued rows were processed — snapshots for these are stale.
    pub touched_playlists: Vec<String>,
}

/// Server surface flush needs. Narrow so tests substitute a mock directly.
#[allow(async_fn_in_trait)]
pub trait OutboxApiClient:
    PlaylistApiClient + StarApiClient + RatingApiClient + Send + Sync
{
    async fn playlist_track_ids(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
    ) -> AppResult<Vec<String>>;
}

impl OutboxApiClient for SubsonicClient {
    async fn playlist_track_ids(
        &self,
        auth: &AuthConfig,
        playlist_id: &str,
    ) -> AppResult<Vec<String>> {
        Ok(self
            .get_playlist(auth, playlist_id)
            .await?
            .into_iter()
            .map(|s| s.id)
            .collect())
    }
}

struct PendingMutation {
    id: i64,
    entity_type: String,
    entity_id: String,
    op_type: String,
    payload: String,
    attempt_count: u32,
    last_attempt_at: Option<i64>,
}

/// Load executable rows for `server_id` in created_at order. Dead letters are
/// deleted here; rows inside their backoff window are skipped (counted).
fn load_pending(
    conn: &Connection,
    server_id: &str,
    now: i64,
) -> AppResult<(Vec<PendingMutation>, u32, u32, u32)> {
    let mut stmt = conn.prepare(
        "SELECT id, entity_type, entity_id, op_type, payload, attempt_count, last_attempt_at
         FROM offline_mutations WHERE server_id = ?1 ORDER BY created_at, id",
    )?;
    let rows = stmt
        .query_map(params![server_id], |row| {
            Ok(PendingMutation {
                id: row.get(0)?,
                entity_type: row.get(1)?,
                entity_id: row.get(2)?,
                op_type: row.get(3)?,
                payload: row.get(4)?,
                attempt_count: row.get(5)?,
                last_attempt_at: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut pending = Vec::new();
    let mut dropped = 0u32;
    let mut dropped_playlists = 0u32;
    let mut skipped = 0u32;
    for row in rows {
        let Some(delay) = backoff_sec(row.attempt_count) else {
            tracing::warn!(
                target: "offline_outbox",
                entity_type = %row.entity_type,
                entity_id = %row.entity_id,
                attempts = row.attempt_count,
                "dropping mutation after max attempts"
            );
            conn.execute(
                "DELETE FROM offline_mutations WHERE id = ?1",
                params![row.id],
            )?;
            dropped += 1;
            if row.entity_type.starts_with("playlist_") {
                dropped_playlists += 1;
            }
            continue;
        };
        if let Some(last) = row.last_attempt_at {
            if now < last + delay {
                skipped += 1;
                continue;
            }
        }
        pending.push(row);
    }
    Ok((pending, dropped, dropped_playlists, skipped))
}

/// Conflict plan computed WITHOUT holding the DB lock across an await.
struct ConflictPlan {
    /// Playlist ids whose queued rows must be discarded (server changed or
    /// playlist unreachable server-side).
    discard: Vec<String>,
    /// False when the probe hit a transient error — abort the flush.
    proceed: bool,
    /// Layer 2: current server ids for a no-snapshot playlist that has at
    /// least one queued add. Used only by the add arm (add-if-absent).
    fetched_add_ids: HashMap<String, Vec<String>>,
}

/// Conflict check: when a snapshot of the last known-good server state exists,
/// the server's current ids must still match before we replay anything.
/// Mismatch ⇒ discard every queued mutation for that playlist (never clobber).
async fn check_conflicts(
    api: &impl OutboxApiClient,
    auth: &AuthConfig,
    pending: &[PendingMutation],
) -> ConflictPlan {
    let mut plan = ConflictPlan {
        discard: Vec::new(),
        proceed: true,
        fetched_add_ids: HashMap::new(),
    };
    // Group first so row order cannot hide a snapshot behind a no-snapshot
    // row for the same playlist (first snapshot wins, like the old check).
    let mut base_by_playlist: HashMap<String, Vec<String>> = HashMap::new();
    let mut add_playlists: HashSet<String> = HashSet::new();
    for row in pending {
        if !row.entity_type.starts_with("playlist_") || row.entity_id.is_empty() {
            continue;
        }
        if let Some(snapshot) = snapshot_ids(&row.payload) {
            base_by_playlist
                .entry(row.entity_id.clone())
                .or_insert(snapshot);
        }
        if row.entity_type == "playlist_add_tracks" {
            add_playlists.insert(row.entity_id.clone());
        }
    }
    let mut playlists: HashSet<&str> = HashSet::new();
    playlists.extend(base_by_playlist.keys().map(String::as_str));
    playlists.extend(add_playlists.iter().map(String::as_str));

    for playlist_id in playlists {
        if let Some(snapshot) = base_by_playlist.get(playlist_id) {
            let server = match api.playlist_track_ids(auth, playlist_id).await {
                Ok(ids) => ids,
                Err(e) if is_permanent(&e) => {
                    // Playlist gone or refused server-side: nothing to replay.
                    tracing::warn!(
                        target: "offline_outbox",
                        playlist_id = %playlist_id,
                        error = %e,
                        "playlist unreachable server-side, discarding queued mutations"
                    );
                    plan.discard.push(playlist_id.to_string());
                    continue;
                }
                Err(e) => {
                    tracing::debug!(
                        target: "offline_outbox",
                        playlist_id = %playlist_id,
                        error = %e,
                        "conflict probe failed transiently, deferring flush"
                    );
                    plan.proceed = false;
                    return plan;
                }
            };
            let same = server.len() == snapshot.len()
                && server.iter().zip(snapshot.iter()).all(|(a, b)| a == b);
            if !same {
                tracing::warn!(
                    target: "offline_outbox",
                    playlist_id = %playlist_id,
                    "playlist changed on server while offline, discarding queued mutations"
                );
                plan.discard.push(playlist_id.to_string());
            }
        } else if add_playlists.contains(playlist_id) {
            // Layer 2 (add-only mitigation): fetch the current server ids once
            // for a no-snapshot add; the add arm skips ids already present.
            // Best-effort: unlike the snapshot probe above, a failure (even a
            // permanent one) only logs and lets the add replay as before.
            match api.playlist_track_ids(auth, playlist_id).await {
                Ok(ids) => {
                    plan.fetched_add_ids.insert(playlist_id.to_string(), ids);
                }
                Err(e) => {
                    tracing::warn!(
                        target: "offline_outbox",
                        playlist_id = %playlist_id,
                        error = %e,
                        "no-snapshot add probe failed, replaying best-effort"
                    );
                }
            }
        }
    }
    plan
}

fn discard_playlist(
    conn: &Connection,
    server_id: &str,
    playlist_id: &str,
    report: &mut FlushReport,
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM offline_mutations
         WHERE server_id = ?1 AND entity_type LIKE 'playlist_%' AND entity_id = ?2",
        params![server_id, playlist_id],
    )?;
    // The baseline no longer describes the server, so the next mutation for
    // this playlist must not claim it does.
    crate::queries::clear_server_snapshot(conn, server_id, playlist_id)?;
    if !report.conflicts.contains(&playlist_id.to_string()) {
        report.conflicts.push(playlist_id.to_string());
    }
    Ok(())
}

/// Ticket 09: advance the persisted baseline after a confirmed server call.
/// Best-effort — a baseline write failure must never re-run a mutation the
/// server already applied. A missing baseline stays missing: replay cannot
/// reconstruct tracks the server never reported.
fn advance_snapshot(
    conn: &Connection,
    server_id: &str,
    playlist_id: &str,
    change: SnapshotChange<'_>,
) -> AppResult<()> {
    let Some(mut ids) = crate::queries::get_server_snapshot(conn, server_id, playlist_id)? else {
        return Ok(());
    };
    match change {
        SnapshotChange::Append(track_id) => ids.push(track_id.to_string()),
        SnapshotChange::Remove(index) => {
            let index = index as usize;
            if index < ids.len() {
                ids.remove(index);
            }
        }
        SnapshotChange::Replace(track_ids) => ids = track_ids.to_vec(),
        SnapshotChange::Clear => ids.clear(),
    }
    crate::queries::replace_server_snapshot(conn, server_id, playlist_id, &ids)
}

enum SnapshotChange<'a> {
    Append(&'a str),
    Remove(u32),
    Replace(&'a [String]),
    Clear,
}

fn log_snapshot_error(playlist_id: &str, e: crate::error::AppError) {
    tracing::warn!(
        target: "offline_outbox",
        playlist_id,
        error = %e,
        "server snapshot advance failed; queued baseline may be stale"
    );
}

/// Replay one row against the server. Local state was already applied at
/// enqueue, so only `playlist_create` writes locally here (needs the id).
async fn execute_mutation(
    api: &impl OutboxApiClient,
    auth: &AuthConfig,
    db: &Mutex<Connection>,
    server_id: &str,
    fetched_add_ids: &HashMap<String, Vec<String>>,
    row: &PendingMutation,
) -> AppResult<()> {
    match row.entity_type.as_str() {
        "star_artist" | "star_album" | "star_song" => {
            if row.op_type == "star" {
                api.star(auth, &row.entity_id).await
            } else {
                api.unstar(auth, &row.entity_id).await
            }
        }
        "rating_song" | "rating_album" => {
            let rating = parse_rating(&row.payload, &row.entity_type)?;
            match api.set_rating(auth, &row.entity_id, rating).await? {
                Remote::Server(()) => Ok(()),
                // Server REACHED and REFUSED the endpoint: retrying can't
                // help, so report a permanent failure → dead letter. (The
                // enqueue-time local write stays; next sync's read-back
                // reconciliation is the documented ceiling here.)
                Remote::Unsupported => Err(AppError::Network(
                    "setRating failed: unsupported by server".into(),
                )),
            }
        }
        "playlist_create" => {
            let p: CreatePayload = parse_payload(&row.payload, &row.entity_type)?;
            let playlist = api.create_playlist(auth, &p.name).await?;
            let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
            upsert_playlist_row(&conn, server_id, &playlist)
        }
        "playlist_update" => {
            let p: RenamePayload = parse_payload(&row.payload, &row.entity_type)?;
            api.rename_playlist(auth, &row.entity_id, &p.name).await
        }
        "playlist_delete" => {
            api.delete_playlist(auth, &row.entity_id).await?;
            let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
            if let Err(e) =
                advance_snapshot(&conn, server_id, &row.entity_id, SnapshotChange::Clear)
            {
                log_snapshot_error(&row.entity_id, e);
            }
            Ok(())
        }
        "playlist_add_tracks" => {
            let p: AddTracksPayload = parse_payload(&row.payload, &row.entity_type)?;
            // Add-only mitigation: when a no-snapshot fetch supplied the
            // server ids, add-if-absent (also dedupes repeated payload ids).
            // Remove is index-based, rename has no pre-image, reorder has no
            // baseline — those stay best-effort.
            // ponytail: current UI enqueues one track per op, so arrays are
            // single-element; multi-element partial-failure replay not tracked.
            let mut known: Option<HashSet<&str>> = fetched_add_ids
                .get(&row.entity_id)
                .map(|ids| ids.iter().map(String::as_str).collect());
            for tid in &p.track_ids {
                if let Some(present) = known.as_mut() {
                    if !present.insert(tid.as_str()) {
                        continue;
                    }
                }
                api.add_track_to_playlist(auth, &row.entity_id, tid).await?;
                let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
                if let Err(e) = advance_snapshot(
                    &conn,
                    server_id,
                    &row.entity_id,
                    SnapshotChange::Append(tid),
                ) {
                    log_snapshot_error(&row.entity_id, e);
                }
            }
            Ok(())
        }
        "playlist_remove_tracks" => {
            let p: RemoveTracksPayload = parse_payload(&row.payload, &row.entity_type)?;
            for idx in p.indexes {
                api.remove_track_from_playlist(auth, &row.entity_id, idx)
                    .await?;
                let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
                if let Err(e) = advance_snapshot(
                    &conn,
                    server_id,
                    &row.entity_id,
                    SnapshotChange::Remove(idx),
                ) {
                    log_snapshot_error(&row.entity_id, e);
                }
            }
            Ok(())
        }
        "playlist_reorder_tracks" => {
            let p: ReorderPayload = parse_payload(&row.payload, &row.entity_type)?;
            // Local count mirrors the expected server count (local change was
            // applied at enqueue; earlier rows in this flush already synced).
            let count = {
                let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
                local_track_count(&conn, server_id, &row.entity_id)?
            };
            api.reorder_playlist(auth, &row.entity_id, count as u32, &p.track_ids)
                .await?;
            let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
            if let Err(e) = advance_snapshot(
                &conn,
                server_id,
                &row.entity_id,
                SnapshotChange::Replace(&p.track_ids),
            ) {
                log_snapshot_error(&row.entity_id, e);
            }
            Ok(())
        }
        other => Err(AppError::System(format!("unknown entity_type: {other}"))),
    }
}

fn record_failure(
    conn: &Connection,
    row: &PendingMutation,
    err: &AppError,
    now: i64,
) -> AppResult<()> {
    conn.execute(
        "UPDATE offline_mutations
         SET attempt_count = attempt_count + 1, last_attempt_at = ?1, last_error = ?2
         WHERE id = ?3",
        params![now, err.to_string(), row.id],
    )?;
    Ok(())
}

/// Flush pending mutations for `auth`'s server. Lock is never held across an
/// await. Stops at the first transient failure (connection is still bad).
pub async fn flush_inner(
    db: &Mutex<Connection>,
    api: &impl OutboxApiClient,
    auth: &AuthConfig,
) -> AppResult<FlushReport> {
    let now = now_sec();
    let sid = auth.server_id();
    let (mut pending, dropped, dropped_playlists, skipped) = {
        let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
        load_pending(&conn, &sid, now)?
    };

    let mut report = FlushReport {
        dropped,
        dropped_playlists,
        skipped,
        ..FlushReport::default()
    };
    if pending.is_empty() {
        return Ok(report);
    }

    // Probe first (no DB lock held across the await), then apply discards.
    let plan = check_conflicts(api, auth, &pending).await;
    if !plan.proceed {
        return Ok(report);
    }
    if !plan.discard.is_empty() {
        let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
        for playlist_id in &plan.discard {
            discard_playlist(&conn, &sid, playlist_id, &mut report)?;
        }
        pending.retain(|r| {
            !(r.entity_type.starts_with("playlist_") && plan.discard.contains(&r.entity_id))
        });
    }

    for row in pending {
        let result = execute_mutation(api, auth, db, &sid, &plan.fetched_add_ids, &row).await;
        let conn = db.lock().map_err(|e| AppError::System(e.to_string()))?;
        match result {
            Ok(()) => {
                conn.execute(
                    "DELETE FROM offline_mutations WHERE id = ?1",
                    params![row.id],
                )?;
                report.flushed += 1;
                if row.entity_type.starts_with("playlist_")
                    && !row.entity_id.is_empty()
                    && !report.touched_playlists.contains(&row.entity_id)
                {
                    report.touched_playlists.push(row.entity_id.clone());
                }
            }
            Err(e) if is_permanent(&e) => {
                tracing::warn!(
                    target: "offline_outbox",
                    entity_type = %row.entity_type,
                    entity_id = %row.entity_id,
                    error = %e,
                    "server refused mutation, dropping"
                );
                conn.execute(
                    "DELETE FROM offline_mutations WHERE id = ?1",
                    params![row.id],
                )?;
                report.dropped += 1;
                if row.entity_type.starts_with("playlist_") {
                    report.dropped_playlists += 1;
                }
                if row.entity_type.starts_with("playlist_")
                    && !row.entity_id.is_empty()
                    && !report.touched_playlists.contains(&row.entity_id)
                {
                    report.touched_playlists.push(row.entity_id.clone());
                }
            }
            Err(e) => {
                tracing::debug!(
                    target: "offline_outbox",
                    entity_type = %row.entity_type,
                    entity_id = %row.entity_id,
                    error = %e,
                    "transient flush failure, backing off"
                );
                record_failure(&conn, &row, &e, now)?;
                report.failed += 1;
                return Ok(report);
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::subsonic_client::Playlist;
    use crate::test_helpers::shared::{in_memory_db, test_auth, test_server_id};
    use crate::test_helpers::sync_mocks::PlaylistMockApi;
    use std::collections::HashMap;

    /// Mock server: records playlist calls, canned playlist track ids,
    /// controllable star/rating failure. Delegates to existing mock recorders.
    struct TestOutboxApi {
        playlists: PlaylistMockApi,
        server_playlist_ids: Mutex<HashMap<String, Vec<String>>>,
        star_error: Mutex<Option<String>>,
        star_calls: std::sync::atomic::AtomicU32,
        rating_calls: std::sync::atomic::AtomicU32,
        rating_unsupported: std::sync::atomic::AtomicBool,
        /// Fail the Nth add call (1-based); 0 = never.
        fail_add_at: std::sync::atomic::AtomicU32,
        add_calls: std::sync::atomic::AtomicU32,
        /// Injected `playlist_track_ids` error (as AppError::Network).
        playlist_ids_error: Mutex<Option<String>>,
        playlist_ids_calls: std::sync::atomic::AtomicU32,
    }

    impl TestOutboxApi {
        fn new() -> Self {
            Self {
                playlists: PlaylistMockApi::new(),
                server_playlist_ids: Mutex::new(HashMap::new()),
                star_error: Mutex::new(None),
                star_calls: std::sync::atomic::AtomicU32::new(0),
                rating_calls: std::sync::atomic::AtomicU32::new(0),
                rating_unsupported: std::sync::atomic::AtomicBool::new(false),
                fail_add_at: std::sync::atomic::AtomicU32::new(0),
                add_calls: std::sync::atomic::AtomicU32::new(0),
                playlist_ids_error: Mutex::new(None),
                playlist_ids_calls: std::sync::atomic::AtomicU32::new(0),
            }
        }
    }

    impl PlaylistApiClient for TestOutboxApi {
        async fn create_playlist(&self, auth: &AuthConfig, name: &str) -> AppResult<Playlist> {
            self.playlists.create_playlist(auth, name).await
        }
        async fn rename_playlist(
            &self,
            auth: &AuthConfig,
            playlist_id: &str,
            name: &str,
        ) -> AppResult<()> {
            self.playlists
                .rename_playlist(auth, playlist_id, name)
                .await
        }
        async fn delete_playlist(&self, auth: &AuthConfig, playlist_id: &str) -> AppResult<()> {
            self.playlists.delete_playlist(auth, playlist_id).await
        }
        async fn add_track_to_playlist(
            &self,
            auth: &AuthConfig,
            playlist_id: &str,
            track_id: &str,
        ) -> AppResult<()> {
            let call = self
                .add_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                + 1;
            let fail_at = self.fail_add_at.load(std::sync::atomic::Ordering::SeqCst);
            if fail_at != 0 && call == fail_at {
                return Err(AppError::Network("add failed".into()));
            }
            self.playlists
                .add_track_to_playlist(auth, playlist_id, track_id)
                .await
        }
        async fn remove_track_from_playlist(
            &self,
            auth: &AuthConfig,
            playlist_id: &str,
            index: u32,
        ) -> AppResult<()> {
            self.playlists
                .remove_track_from_playlist(auth, playlist_id, index)
                .await
        }
        async fn reorder_playlist(
            &self,
            auth: &AuthConfig,
            playlist_id: &str,
            current_count: u32,
            track_ids: &[String],
        ) -> AppResult<()> {
            self.playlists
                .reorder_playlist(auth, playlist_id, current_count, track_ids)
                .await
        }
    }

    impl StarApiClient for TestOutboxApi {
        async fn star(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
            self.star_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(msg) = self.star_error.lock().unwrap().clone() {
                return Err(AppError::Network(msg));
            }
            Ok(())
        }
        async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
            self.star(auth, id).await
        }
    }

    impl RatingApiClient for TestOutboxApi {
        async fn set_rating(
            &self,
            _auth: &AuthConfig,
            _id: &str,
            _rating: i32,
        ) -> AppResult<Remote<()>> {
            self.rating_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self
                .rating_unsupported
                .load(std::sync::atomic::Ordering::SeqCst)
            {
                Ok(Remote::Unsupported)
            } else {
                Ok(Remote::Server(()))
            }
        }
    }

    impl OutboxApiClient for TestOutboxApi {
        async fn playlist_track_ids(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
        ) -> AppResult<Vec<String>> {
            self.playlist_ids_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Some(msg) = self.playlist_ids_error.lock().unwrap().clone() {
                return Err(AppError::Network(msg));
            }
            Ok(self
                .server_playlist_ids
                .lock()
                .unwrap()
                .get(playlist_id)
                .cloned()
                .unwrap_or_default())
        }
    }

    fn sid() -> String {
        test_server_id()
    }

    fn enqueue(conn: &mut Connection, entity_type: &str, entity_id: &str, op: &str, payload: &str) {
        enqueue_mutation_inner(conn, &sid(), entity_type, entity_id, op, payload).unwrap();
    }

    fn row_count(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM offline_mutations", [], |r| r.get(0))
            .unwrap()
    }

    fn snapshot(conn: &Connection, playlist_id: &str) -> Option<Vec<String>> {
        crate::queries::get_server_snapshot(conn, &sid(), playlist_id).unwrap()
    }

    fn seed_track(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration) VALUES (?1, ?2, 'Song', 180)",
            params![sid(), id],
        )
        .unwrap();
    }

    fn seed_playlist(conn: &Connection, id: &str, name: &str) {
        conn.execute(
            "INSERT INTO playlists (server_id, id, name) VALUES (?1, ?2, ?3)",
            params![sid(), id, name],
        )
        .unwrap();
    }

    fn starred(conn: &Connection, id: &str) -> Option<String> {
        conn.query_row(
            "SELECT starred FROM tracks WHERE server_id = ?1 AND id = ?2",
            params![sid(), id],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn local_rating(conn: &Connection, id: &str) -> Option<i32> {
        conn.query_row(
            "SELECT rating FROM tracks WHERE server_id = ?1 AND id = ?2",
            params![sid(), id],
            |r| r.get(0),
        )
        .unwrap()
    }

    // --- schema ---

    #[test]
    fn schema_creates_offline_mutations_table_and_indexes() {
        let conn = crate::db::in_memory_db();
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='offline_mutations')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(exists);
        let idx: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index'
                 AND name IN ('idx_offline_mutations_server', 'idx_offline_mutations_entity')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx, 2);
    }

    #[test]
    fn backoff_windows_match_spec() {
        assert_eq!(backoff_sec(0), Some(BACKOFF_SOON_SEC));
        assert_eq!(backoff_sec(2), Some(BACKOFF_SOON_SEC));
        assert_eq!(backoff_sec(3), Some(BACKOFF_LATER_SEC));
        assert_eq!(backoff_sec(5), Some(BACKOFF_LATER_SEC));
        assert_eq!(backoff_sec(6), None);
    }

    #[test]
    fn permanent_vs_transient_classification() {
        assert!(is_permanent(&AppError::Network(
            "updatePlaylist failed: Server rejected the request.".into()
        )));
        assert!(!is_permanent(&AppError::Network(
            "Connection failed".into()
        )));
        assert!(!is_permanent(&AppError::Network(
            "Request timed out".into()
        )));
        assert!(!is_permanent(&AppError::Authentication("bad".into())));
    }

    // --- enqueue ---

    #[test]
    fn enqueue_star_applies_local_and_inserts_row() {
        let mut conn = crate::db::in_memory_db();
        seed_track(&conn, "tr-1");
        enqueue(&mut conn, "star_song", "tr-1", "star", "{}");
        assert!(starred(&conn, "tr-1").is_some());
        let (eid, etype, op, payload, attempts, last_attempt): (
            String,
            String,
            String,
            String,
            i64,
            Option<i64>,
        ) = conn
            .query_row(
                "SELECT server_id, entity_type, op_type, payload, attempt_count, last_attempt_at
                 FROM offline_mutations",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(eid, sid());
        assert_eq!(etype, "star_song");
        assert_eq!(op, "star");
        assert_eq!(payload, "{}");
        assert_eq!(attempts, 0);
        assert!(last_attempt.is_none());
    }

    #[test]
    fn enqueue_unstar_clears_local_flag() {
        let mut conn = crate::db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration, starred) VALUES (?1, 'tr-1', 'S', 1, '2024-01-01')",
            params![sid()],
        )
        .unwrap();
        enqueue(&mut conn, "star_song", "tr-1", "unstar", "{}");
        assert!(starred(&conn, "tr-1").is_none());
        assert_eq!(row_count(&conn), 1);
    }

    // --- ticket 35: rating enqueue/flush -----------------------------------

    #[test]
    fn enqueue_rating_applies_local_and_inserts_row() {
        let mut conn = crate::db::in_memory_db();
        seed_track(&conn, "tr-1");
        enqueue(&mut conn, "rating_song", "tr-1", "set", r#"{"rating":4}"#);
        assert_eq!(local_rating(&conn, "tr-1"), Some(4));
        let (etype, op, payload): (String, String, String) = conn
            .query_row(
                "SELECT entity_type, op_type, payload FROM offline_mutations",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(etype, "rating_song");
        assert_eq!(op, "set");
        assert_eq!(payload, r#"{"rating":4}"#);
    }

    #[test]
    fn enqueue_rating_zero_clears_local() {
        let mut conn = crate::db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration, rating) VALUES (?1, 'tr-1', 'S', 1, 5)",
            params![sid()],
        )
        .unwrap();
        enqueue(&mut conn, "rating_song", "tr-1", "set", r#"{"rating":0}"#);
        assert_eq!(local_rating(&conn, "tr-1"), None);
        assert_eq!(row_count(&conn), 1);
    }

    #[test]
    fn enqueue_rating_rejects_out_of_range_payload() {
        let mut conn = crate::db::in_memory_db();
        seed_track(&conn, "tr-1");
        for bad in [
            r#"{"rating":6}"#,
            r#"{"rating":-1}"#,
            r#"{"rating":"high"}"#,
        ] {
            let err = enqueue_mutation_inner(&mut conn, &sid(), "rating_song", "tr-1", "set", bad);
            assert!(err.is_err(), "accepted payload {bad}");
        }
        assert_eq!(local_rating(&conn, "tr-1"), None);
        assert_eq!(row_count(&conn), 0);
    }

    #[test]
    fn enqueue_rating_rejects_wrong_op() {
        let mut conn = crate::db::in_memory_db();
        seed_track(&conn, "tr-1");
        let err = enqueue_mutation_inner(&mut conn, &sid(), "rating_song", "tr-1", "star", "{}");
        assert!(err.is_err());
        assert_eq!(row_count(&conn), 0);
    }

    #[test]
    fn flush_rating_replays_and_deletes_row() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            enqueue(&mut conn, "rating_song", "tr-1", "set", r#"{"rating":5}"#);
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(
            api.rating_calls.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_rating_unsupported_dead_letters_row() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            enqueue(&mut conn, "rating_song", "tr-1", "set", r#"{"rating":3}"#);
        }
        let api = TestOutboxApi::new();
        api.rating_unsupported
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        // Permanent refusal → dropped (dead letter), never retried forever.
        assert_eq!(report.dropped, 1);
        assert_eq!(report.flushed, 0);
        assert_eq!(report.failed, 0);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn enqueue_playlist_rename_updates_local_name() {
        let mut conn = crate::db::in_memory_db();
        seed_playlist(&conn, "pl-1", "Old");
        enqueue(
            &mut conn,
            "playlist_update",
            "pl-1",
            "rename",
            r#"{"name":"New"}"#,
        );
        let name: String = conn
            .query_row(
                "SELECT name FROM playlists WHERE server_id = ?1 AND id = 'pl-1'",
                params![sid()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "New");
        assert_eq!(row_count(&conn), 1);
    }

    #[test]
    fn enqueue_playlist_remove_applies_local_and_keeps_order() {
        let mut conn = crate::db::in_memory_db();
        seed_playlist(&conn, "pl-1", "Mix");
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration) VALUES (?1, 'a', 'A', 1)",
            params![sid()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration) VALUES (?1, 'b', 'B', 1)",
            params![sid()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
             VALUES (?1, 'pl-1', 'a', 0), (?1, 'pl-1', 'b', 1)",
            params![sid()],
        )
        .unwrap();
        enqueue(
            &mut conn,
            "playlist_remove_tracks",
            "pl-1",
            "remove",
            r#"{"indexes":[0]}"#,
        );
        let remaining: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = 'pl-1'",
                params![sid()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(remaining, 1);
        let pos: i64 = conn
            .query_row(
                "SELECT position FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = 'pl-1'",
                params![sid()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pos, 0); // compacted
        assert_eq!(row_count(&conn), 1);
    }

    #[test]
    fn enqueue_rejects_unknown_entity_type() {
        let mut conn = crate::db::in_memory_db();
        let err = enqueue_mutation_inner(&mut conn, &sid(), "queue_state", "x", "save", "{}");
        assert!(err.is_err());
        assert_eq!(row_count(&conn), 0);
    }

    #[test]
    fn enqueue_rejects_bad_star_op_type() {
        let mut conn = crate::db::in_memory_db();
        assert!(
            enqueue_mutation_inner(&mut conn, &sid(), "star_song", "tr-1", "toggle", "{}").is_err()
        );
        assert_eq!(row_count(&conn), 0);
    }

    #[test]
    fn enqueue_rejects_empty_entity_id_for_existing_targets() {
        let mut conn = crate::db::in_memory_db();
        assert!(
            enqueue_mutation_inner(&mut conn, &sid(), "playlist_delete", "", "delete", "{}")
                .is_err()
        );
        // create is allowed with an empty id (server assigns it).
        assert!(enqueue_mutation_inner(
            &mut conn,
            &sid(),
            "playlist_create",
            "",
            "create",
            r#"{"name":"New"}"#,
        )
        .is_ok());
        assert_eq!(row_count(&conn), 1);
    }

    #[test]
    fn enqueue_rejects_invalid_json_before_any_write() {
        let mut conn = crate::db::in_memory_db();
        seed_track(&conn, "tr-1");
        assert!(
            enqueue_mutation_inner(&mut conn, &sid(), "star_song", "tr-1", "star", "not-json")
                .is_err()
        );
        assert!(starred(&conn, "tr-1").is_none());
        assert_eq!(row_count(&conn), 0);
    }

    #[test]
    fn enqueue_rolls_back_local_change_on_bad_payload() {
        let mut conn = crate::db::in_memory_db();
        seed_playlist(&conn, "pl-1", "Old");
        // name missing → payload parse fails AFTER tx began → rollback both.
        let result =
            enqueue_mutation_inner(&mut conn, &sid(), "playlist_update", "pl-1", "rename", "{}");
        assert!(result.is_err());
        let name: String = conn
            .query_row(
                "SELECT name FROM playlists WHERE server_id = ?1 AND id = 'pl-1'",
                params![sid()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "Old");
        assert_eq!(row_count(&conn), 0);
    }

    // --- flush ---

    #[test]
    fn flush_empty_outbox_returns_zero_report() {
        let db = in_memory_db();
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 0);
        assert_eq!(report.failed, 0);
        assert_eq!(report.dropped, 0);
        assert_eq!(report.skipped, 0);
    }

    #[test]
    fn flush_success_deletes_row_and_counts_flushed() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            enqueue(&mut conn, "star_song", "tr-1", "star", "{}");
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(api.star_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_transient_failure_keeps_row_with_backoff() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            enqueue(&mut conn, "star_song", "tr-1", "star", "{}");
        }
        let api = TestOutboxApi::new();
        *api.star_error.lock().unwrap() = Some("Connection failed".into());
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.failed, 1);
        assert_eq!(report.flushed, 0);
        let (attempts, last_attempt, last_error): (i64, Option<i64>, Option<String>) = {
            let conn = db.lock().unwrap();
            conn.query_row(
                "SELECT attempt_count, last_attempt_at, last_error FROM offline_mutations",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap()
        };
        assert_eq!(attempts, 1);
        assert!(last_attempt.is_some());
        assert_eq!(
            last_error.as_deref(),
            Some("Network error: Connection failed")
        );
    }

    #[test]
    fn flush_permanent_refusal_drops_row() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            enqueue(&mut conn, "star_song", "tr-1", "star", "{}");
        }
        let api = TestOutboxApi::new();
        *api.star_error.lock().unwrap() = Some("star failed: Server rejected the request.".into());
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.dropped, 1);
        assert_eq!(report.flushed, 0);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_skips_rows_inside_backoff_window() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            enqueue(&mut conn, "star_song", "tr-1", "star", "{}");
            conn.execute(
                "UPDATE offline_mutations SET attempt_count = 1, last_attempt_at = ?1",
                params![now_sec()],
            )
            .unwrap();
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.skipped, 1);
        assert_eq!(report.flushed, 0);
        assert_eq!(api.star_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(row_count(&db.lock().unwrap()), 1);
    }

    #[test]
    fn flush_drops_dead_letter_row_without_calling_server() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            enqueue(&mut conn, "star_song", "tr-1", "star", "{}");
            conn.execute("UPDATE offline_mutations SET attempt_count = 6", [])
                .unwrap();
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.dropped, 1);
        assert_eq!(api.star_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_conflict_discards_playlist_rows_without_server_write() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Old");
            enqueue(
                &mut conn,
                "playlist_update",
                "pl-1",
                "rename",
                r#"{"name":"New","baseTrackIds":["t1","t2"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        // Another client changed the playlist while we were offline.
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["t9".into(), "t1".into(), "t2".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 0);
        assert_eq!(report.conflicts, vec!["pl-1".to_string()]);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
        assert!(api.playlists.renamed.lock().unwrap().is_empty());
    }

    #[test]
    fn flush_matching_snapshot_replays_rename() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "New"); // local rename applied at enqueue
            enqueue(
                &mut conn,
                "playlist_update",
                "pl-1",
                "rename",
                r#"{"name":"New","baseTrackIds":["t1","t2"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["t1".into(), "t2".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(report.conflicts, Vec::<String>::new());
        assert_eq!(report.touched_playlists, vec!["pl-1".to_string()]);
        assert_eq!(
            api.playlists.renamed.lock().unwrap().as_slice(),
            &[("pl-1".into(), "New".into())]
        );
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_without_snapshot_replays_best_effort() {
        // Ticket 07: with no `baseTrackIds` the conflict probe is skipped and the
        // queued change is replayed even though another client changed the
        // playlist. This pins the documented ceiling; a fix must update it.
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "New"); // local rename applied at enqueue
            enqueue(
                &mut conn,
                "playlist_update",
                "pl-1",
                "rename",
                r#"{"name":"New"}"#,
            );
        }
        let api = TestOutboxApi::new();
        // The server changed while we were offline; no snapshot means no probe.
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["t9".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(report.conflicts, Vec::<String>::new());
        assert_eq!(
            api.playlists.renamed.lock().unwrap().as_slice(),
            &[("pl-1".into(), "New".into())]
        );
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_no_snapshot_add_skips_track_already_on_server() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            seed_track(&conn, "t1");
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["t1"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["t1".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert!(api.playlists.added.lock().unwrap().is_empty());
        assert_eq!(report.flushed, 1);
        assert_eq!(report.conflicts, Vec::<String>::new());
        assert_eq!(row_count(&db.lock().unwrap()), 0);
        assert_eq!(
            api.playlist_ids_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }

    #[test]
    fn flush_no_snapshot_add_applies_absent_track() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            seed_track(&conn, "t1");
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["t1"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["t0".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(
            api.playlists.added.lock().unwrap().as_slice(),
            &[("pl-1".into(), "t1".into())]
        );
        assert_eq!(report.flushed, 1);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_no_snapshot_add_dedupes_payload() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            seed_track(&conn, "t1");
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["t1","t1"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(api.playlists.added.lock().unwrap().len(), 1);
        assert_eq!(report.flushed, 1);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_no_snapshot_add_fetches_once_per_playlist() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            seed_track(&conn, "t1");
            seed_track(&conn, "t2");
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["t1"]}"#,
            );
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["t2"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(api.playlists.added.lock().unwrap().len(), 2);
        assert_eq!(
            api.playlist_ids_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
        assert_eq!(report.flushed, 2);
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_no_snapshot_add_fetch_error_falls_back() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            seed_track(&conn, "t1");
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["t1"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        *api.playlist_ids_error.lock().unwrap() = Some("timeout".into());
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(
            api.playlists.added.lock().unwrap().as_slice(),
            &[("pl-1".into(), "t1".into())]
        );
        assert_eq!(report.flushed, 1);
        assert_eq!(report.failed, 0);
        assert_eq!(report.conflicts, Vec::<String>::new());
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_no_snapshot_rename_does_not_fetch() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "New");
            enqueue(
                &mut conn,
                "playlist_update",
                "pl-1",
                "rename",
                r#"{"name":"New"}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["t9".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(
            api.playlist_ids_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            0
        );
        assert_eq!(report.flushed, 1);
        assert_eq!(
            api.playlists.renamed.lock().unwrap().as_slice(),
            &[("pl-1".into(), "New".into())]
        );
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_snapshot_probe_transient_error_aborts() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "New");
            enqueue(
                &mut conn,
                "playlist_update",
                "pl-1",
                "rename",
                r#"{"name":"New","baseTrackIds":["t1"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        *api.playlist_ids_error.lock().unwrap() = Some("timeout".into());
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 0);
        assert_eq!(report.failed, 0);
        assert_eq!(report.conflicts, Vec::<String>::new());
        assert!(api.playlists.renamed.lock().unwrap().is_empty());
        assert_eq!(row_count(&db.lock().unwrap()), 1);
    }

    #[test]
    fn enqueue_does_not_touch_server_snapshot() {
        // Ticket 09 central invariant: `playlist_tracks` is optimistically
        // mutated at enqueue, but it must NEVER feed the conflict baseline.
        let mut conn = crate::db::in_memory_db();
        seed_playlist(&conn, "pl-1", "Mix");
        crate::queries::replace_server_snapshot(
            &conn,
            &sid(),
            "pl-1",
            &["a".to_string(), "b".to_string()],
        )
        .unwrap();
        seed_track(&conn, "c");
        conn.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
             VALUES (?1, 'pl-1', 'a', 0), (?1, 'pl-1', 'b', 1)",
            params![sid()],
        )
        .unwrap();

        enqueue(
            &mut conn,
            "playlist_add_tracks",
            "pl-1",
            "add",
            r#"{"trackIds":["c"]}"#,
        );
        let local: Vec<String> = {
            let mut stmt = conn
                .prepare(
                    "SELECT track_id FROM playlist_tracks
                     WHERE server_id = ?1 AND playlist_id = 'pl-1' ORDER BY position",
                )
                .unwrap();
            stmt.query_map(params![sid()], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(local, vec!["a", "b", "c"]);
        assert_eq!(
            snapshot(&conn, "pl-1"),
            Some(vec!["a".to_string(), "b".to_string()])
        );

        enqueue(
            &mut conn,
            "playlist_remove_tracks",
            "pl-1",
            "remove",
            r#"{"indexes":[2]}"#,
        );
        assert_eq!(
            snapshot(&conn, "pl-1"),
            Some(vec!["a".to_string(), "b".to_string()])
        );

        enqueue(
            &mut conn,
            "playlist_reorder_tracks",
            "pl-1",
            "reorder",
            r#"{"trackIds":["b","a"]}"#,
        );
        let local: Vec<String> = {
            let mut stmt = conn
                .prepare(
                    "SELECT track_id FROM playlist_tracks
                     WHERE server_id = ?1 AND playlist_id = 'pl-1' ORDER BY position",
                )
                .unwrap();
            stmt.query_map(params![sid()], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(local, vec!["b", "a"]);
        assert_eq!(
            snapshot(&conn, "pl-1"),
            Some(vec!["a".to_string(), "b".to_string()])
        );
    }

    #[test]
    fn flush_add_advances_server_snapshot() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            crate::queries::replace_server_snapshot(
                &conn,
                &sid(),
                "pl-1",
                &["a".to_string(), "b".to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
                 VALUES (?1, 'pl-1', 'a', 0), (?1, 'pl-1', 'b', 1)",
                params![sid()],
            )
            .unwrap();
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["c"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["a".into(), "b".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(
            snapshot(&db.lock().unwrap(), "pl-1"),
            Some(vec!["a".to_string(), "b".to_string(), "c".to_string()])
        );
    }

    #[test]
    fn flush_remove_advances_server_snapshot() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            crate::queries::replace_server_snapshot(
                &conn,
                &sid(),
                "pl-1",
                &["a".to_string(), "b".to_string(), "c".to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
                 VALUES (?1, 'pl-1', 'a', 0), (?1, 'pl-1', 'b', 1), (?1, 'pl-1', 'c', 2)",
                params![sid()],
            )
            .unwrap();
            enqueue(
                &mut conn,
                "playlist_remove_tracks",
                "pl-1",
                "remove",
                r#"{"indexes":[1]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["a".into(), "b".into(), "c".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(
            snapshot(&db.lock().unwrap(), "pl-1"),
            Some(vec!["a".to_string(), "c".to_string()])
        );
    }

    #[test]
    fn flush_reorder_advances_server_snapshot() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            crate::queries::replace_server_snapshot(
                &conn,
                &sid(),
                "pl-1",
                &["a".to_string(), "b".to_string()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
                 VALUES (?1, 'pl-1', 'a', 0), (?1, 'pl-1', 'b', 1)",
                params![sid()],
            )
            .unwrap();
            enqueue(
                &mut conn,
                "playlist_reorder_tracks",
                "pl-1",
                "reorder",
                r#"{"trackIds":["b","a"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["a".into(), "b".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(
            snapshot(&db.lock().unwrap(), "pl-1"),
            Some(vec!["b".to_string(), "a".to_string()])
        );
    }

    #[test]
    fn flush_conflict_clears_server_snapshot() {
        // Behaviour distinct from the advance cases: a discarded baseline must
        // not survive, or the next queued op would claim a stale pre-image.
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "New");
            crate::queries::replace_server_snapshot(
                &conn,
                &sid(),
                "pl-1",
                &["a".to_string(), "b".to_string()],
            )
            .unwrap();
            enqueue(
                &mut conn,
                "playlist_update",
                "pl-1",
                "rename",
                r#"{"name":"New","baseTrackIds":["a","b"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["t9".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.conflicts, vec!["pl-1".to_string()]);
        assert_eq!(snapshot(&db.lock().unwrap(), "pl-1"), None);
    }

    #[test]
    fn flush_partial_failure_keeps_last_confirmed_baseline() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            crate::queries::replace_server_snapshot(&conn, &sid(), "pl-1", &["a".to_string()])
                .unwrap();
            conn.execute(
                "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
                 VALUES (?1, 'pl-1', 'a', 0)",
                params![sid()],
            )
            .unwrap();
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["b"],"baseTrackIds":["a"]}"#,
            );
            enqueue(
                &mut conn,
                "playlist_add_tracks",
                "pl-1",
                "add",
                r#"{"trackIds":["c"],"baseTrackIds":["a"]}"#,
            );
        }
        let api = TestOutboxApi::new();
        api.fail_add_at
            .store(2, std::sync::atomic::Ordering::SeqCst);
        api.server_playlist_ids
            .lock()
            .unwrap()
            .insert("pl-1".into(), vec!["a".into()]);
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        assert_eq!(report.failed, 1);
        assert_eq!(row_count(&db.lock().unwrap()), 1);
        // First row confirmed; second never reached the server.
        assert_eq!(
            snapshot(&db.lock().unwrap(), "pl-1"),
            Some(vec!["a".to_string(), "b".to_string()])
        );
    }

    #[test]
    fn flush_reorder_uses_local_track_count() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_playlist(&conn, "pl-1", "Mix");
            conn.execute(
                "INSERT INTO tracks (server_id, id, title, duration) VALUES (?1, 'a', 'A', 1), (?1, 'b', 'B', 1)",
                params![sid()],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
                 VALUES (?1, 'pl-1', 'a', 0), (?1, 'pl-1', 'b', 1)",
                params![sid()],
            )
            .unwrap();
            enqueue(
                &mut conn,
                "playlist_reorder_tracks",
                "pl-1",
                "reorder",
                r#"{"trackIds":["b","a"]}"#,
            );
            // Local rewrite happened at enqueue.
            let order: Vec<String> = {
                let mut stmt = conn
                    .prepare(
                        "SELECT track_id FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = 'pl-1' ORDER BY position",
                    )
                    .unwrap();
                stmt.query_map(params![sid()], |r| r.get(0))
                    .unwrap()
                    .map(|r| r.unwrap())
                    .collect()
            };
            assert_eq!(order, vec!["b", "a"]);
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        let reordered = api.playlists.reordered.lock().unwrap();
        assert_eq!(reordered.len(), 1);
        assert_eq!(reordered[0].0, "pl-1");
        assert_eq!(reordered[0].1, 2); // local count == expected server count
        assert_eq!(reordered[0].2, &["b".to_string(), "a".to_string()]);
    }

    #[test]
    fn flush_create_inserts_local_row_with_server_id() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            enqueue(
                &mut conn,
                "playlist_create",
                "",
                "create",
                r#"{"name":"Road Trip"}"#,
            );
        }
        let api = TestOutboxApi::new();
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.flushed, 1);
        let (id, name): (String, String) = {
            let conn = db.lock().unwrap();
            conn.query_row(
                "SELECT id, name FROM playlists WHERE server_id = ?1",
                params![sid()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        };
        assert_eq!(id, "pl-1"); // mock assigns pl-N
        assert_eq!(name, "Road Trip");
        assert_eq!(row_count(&db.lock().unwrap()), 0);
    }

    #[test]
    fn flush_stops_at_first_transient_failure_keeps_later_rows() {
        let db = in_memory_db();
        {
            let mut conn = db.lock().unwrap();
            seed_track(&conn, "tr-1");
            seed_track(&conn, "tr-2");
            enqueue(&mut conn, "star_song", "tr-1", "star", "{}");
            enqueue(&mut conn, "star_song", "tr-2", "star", "{}");
        }
        let api = TestOutboxApi::new();
        *api.star_error.lock().unwrap() = Some("Connection failed".into());
        let auth = test_auth();
        let report = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(flush_inner(&db, &api, &auth))
            .unwrap();
        assert_eq!(report.failed, 1);
        // Second row never attempted — flush stopped on transient failure.
        assert_eq!(api.star_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(row_count(&db.lock().unwrap()), 2);
    }

    // --- clear / durability ---

    #[test]
    fn clear_mutations_only_touches_target_server() {
        let conn = crate::db::in_memory_db();
        conn.execute(
            "INSERT INTO offline_mutations (server_id, entity_type, entity_id, op_type, payload, created_at)
             VALUES ('srv-a', 'star_song', 't1', 'star', '{}', 1), ('srv-b', 'star_song', 't2', 'star', '{}', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "DELETE FROM offline_mutations WHERE server_id = 'srv-a'",
            [],
        )
        .unwrap();
        let (remaining_sid, count): (String, i64) = conn
            .query_row(
                "SELECT server_id, COUNT(*) OVER () FROM offline_mutations",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(remaining_sid, "srv-b");
        assert_eq!(count, 1);
    }

    #[test]
    fn queued_rows_survive_reopen_of_file_backed_db() {
        let dir = std::env::temp_dir().join(format!("resonance_outbox_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("outbox.sqlite");
        let _ = std::fs::remove_file(&path);

        {
            let mut conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            conn.execute_batch(crate::db::SCHEMA).unwrap();
            enqueue(&mut conn, "star_song", "tr-9", "star", "{}");
            assert_eq!(row_count(&conn), 1);
        } // simulates app exit

        let reopened = Connection::open(&path).unwrap();
        let (entity_id, op): (String, String) = reopened
            .query_row(
                "SELECT entity_id, op_type FROM offline_mutations WHERE server_id = ?1",
                params![sid()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(entity_id, "tr-9");
        assert_eq!(op, "star");

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn load_pending_scoped_to_server() {
        let conn = crate::db::in_memory_db();
        conn.execute(
            "INSERT INTO offline_mutations (server_id, entity_type, entity_id, op_type, payload, created_at)
             VALUES ('srv-a', 'star_song', 't1', 'star', '{}', 1)",
            [],
        )
        .unwrap();
        let now = now_sec() + 10;
        let (rows, dropped, dropped_playlists, skipped) =
            load_pending(&conn, "srv-b", now).unwrap();
        assert!(rows.is_empty());
        assert_eq!(dropped, 0);
        assert_eq!(dropped_playlists, 0);
        assert_eq!(skipped, 0);
        let (rows, _, _, _) = load_pending(&conn, "srv-a", now).unwrap();
        assert_eq!(rows.len(), 1);
    }
}
