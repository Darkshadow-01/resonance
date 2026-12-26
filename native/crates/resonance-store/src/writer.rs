use crate::db::{map_db_err, open_write_conn};
use crate::downloads::{remove_download_files, DownloadsRepo, EvictionSummary};
use crate::outbox::{MutationReceipt, OutboxRepo, StoreMutation};
use crate::queue::{write_player_queue, write_player_queue_state, QueueTrackRecord};
use resonance_domain::{
    Album, AppError, AppResult, Artist, EqProfile, ErrorCode, OutputRule, PinKind, QueueState, Track,
};
use rusqlite::{params, Connection};
use serde_json::json;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use uuid::Uuid;

pub enum WriteCommand {
    UpsertArtistsBatch {
        artists: Vec<Artist>,
        reply: Sender<AppResult<()>>,
    },
    UpsertAlbumsBatch {
        albums: Vec<Album>,
        reply: Sender<AppResult<()>>,
    },
    UpsertTracksBatch {
        tracks: Vec<Track>,
        reply: Sender<AppResult<()>>,
    },
    UpsertServer {
        server_id: String,
        url: String,
        username: String,
        open_subsonic: bool,
        capabilities_json: String,
        last_active_at: i64,
        reply: Sender<AppResult<()>>,
    },
    MarkSyncComplete {
        server_id: String,
        synced_at_ms: i64,
        reply: Sender<AppResult<()>>,
    },
    RecordPlay {
        server_id: String,
        track_id: String,
        played_at_ms: i64,
    },
    SaveEqProfile(EqProfile),
    SaveOutputRule(OutputRule),
    SavePlayerQueue {
        state: QueueState,
        tracks: Vec<QueueTrackRecord>,
        reply: Sender<AppResult<()>>,
    },
    SavePlayerQueueState {
        state: QueueState,
        reply: Sender<AppResult<()>>,
    },
    DownloadQueued {
        server_id: String,
        track_id: String,
        part_path: String,
        expected_bytes: Option<u64>,
        downloaded_bytes: u64,
        now_ms: i64,
        reply: Sender<AppResult<()>>,
    },
    DownloadDownloading {
        server_id: String,
        track_id: String,
        reply: Sender<AppResult<()>>,
    },
    DownloadProgress {
        server_id: String,
        track_id: String,
        downloaded_bytes: u64,
    },
    DownloadComplete {
        server_id: String,
        track_id: String,
        final_path: String,
        bytes: u64,
        sha256_hex: String,
        now_ms: i64,
        reply: Sender<AppResult<()>>,
    },
    DownloadFailed {
        server_id: String,
        track_id: String,
        downloaded_bytes: Option<u64>,
        reply: Sender<AppResult<()>>,
    },
    AddDownloadPin {
        server_id: String,
        track_id: String,
        kind: PinKind,
        entity_id: String,
        now_ms: i64,
        reply: Sender<AppResult<()>>,
    },
    DeleteDownload {
        server_id: String,
        track_id: String,
        reply: Sender<AppResult<()>>,
    },
    DeleteDownloadEntity {
        server_id: String,
        kind: PinKind,
        entity_id: String,
        reply: Sender<AppResult<u64>>,
    },
    EvictDownloadsToCap {
        cap_bytes: u64,
        reply: Sender<AppResult<EvictionSummary>>,
    },
    TouchDownload {
        server_id: String,
        track_id: String,
        now_ms: i64,
    },
    ApplyMutation {
        server_id: String,
        mutation: StoreMutation,
        now_ms: i64,
        reply: Sender<AppResult<MutationReceipt>>,
    },
    CompleteMutation {
        seq: i64,
        reply: Sender<AppResult<()>>,
    },
    RescheduleMutation {
        seq: i64,
        attempts: u32,
        next_retry_ms: i64,
        reply: Sender<AppResult<()>>,
    },
    FailMutation {
        seq: i64,
        error: String,
        failed_at_ms: i64,
        reply: Sender<AppResult<()>>,
    },
    RetryFailedMutations {
        server_id: String,
        now_ms: i64,
        reply: Sender<AppResult<u32>>,
    },
    ResolvePlaylistId {
        server_id: String,
        local_id: String,
        server_playlist_id: String,
        reply: Sender<AppResult<()>>,
    },
    Shutdown,
}

/// Single-writer actor thread. All SQLite mutations funnel through this lane so
/// concurrent WAL readers never experience write contention or `SQLITE_BUSY`.
pub struct StoreWriter {
    tx: Sender<WriteCommand>,
    handle: Option<JoinHandle<()>>,
}

impl StoreWriter {
    pub fn spawn(db_path: PathBuf) -> AppResult<Self> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("resonance-db-writer".into())
            .spawn(move || {
                let conn = match open_write_conn(&db_path) {
                    Ok(c) => {
                        let _ = ready_tx.send(Ok(()));
                        c
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                run_writer_loop(conn, rx);
            })
            .map_err(|e| AppError::new(ErrorCode::Storage, format!("spawn writer: {e}"), false))?;

        ready_rx
            .recv()
            .map_err(|_| AppError::new(ErrorCode::Storage, "writer exited during boot", false))??;

        Ok(Self {
            tx,
            handle: Some(handle),
        })
    }

    pub fn send(&self, cmd: WriteCommand) -> AppResult<()> {
        self.tx
            .send(cmd)
            .map_err(|_| AppError::new(ErrorCode::Storage, "writer channel closed", false))
    }
}

impl Drop for StoreWriter {
    fn drop(&mut self) {
        let _ = self.tx.send(WriteCommand::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_writer_loop(mut conn: Connection, rx: Receiver<WriteCommand>) {
    while let Ok(cmd) = rx.recv() {
        match cmd {
            WriteCommand::UpsertArtistsBatch { artists, reply } => {
                let _ = reply.send(upsert_artists(&mut conn, &artists));
            }
            WriteCommand::UpsertAlbumsBatch { albums, reply } => {
                let _ = reply.send(upsert_albums(&mut conn, &albums));
            }
            WriteCommand::UpsertTracksBatch { tracks, reply } => {
                let _ = reply.send(upsert_tracks(&mut conn, &tracks));
            }
            WriteCommand::UpsertServer {
                server_id,
                url,
                username,
                open_subsonic,
                capabilities_json,
                last_active_at,
                reply,
            } => {
                let result = conn
                    .execute(
                        "INSERT INTO servers (id, url, username, open_subsonic, capabilities_json, last_active_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                         ON CONFLICT(id) DO UPDATE SET
                           url = excluded.url,
                           username = excluded.username,
                           open_subsonic = excluded.open_subsonic,
                           capabilities_json = excluded.capabilities_json,
                           last_active_at = excluded.last_active_at",
                        params![
                            server_id,
                            url,
                            username,
                            i32::from(open_subsonic),
                            capabilities_json,
                            last_active_at
                        ],
                    )
                    .map(|_| ())
                    .map_err(map_db_err);
                let _ = reply.send(result);
            }
            WriteCommand::MarkSyncComplete {
                server_id,
                synced_at_ms,
                reply,
            } => {
                let result = conn
                    .execute(
                        "INSERT INTO sync_state (server_id, last_full_sync_ms)
                         VALUES (?1, ?2)
                         ON CONFLICT(server_id) DO UPDATE SET
                           last_full_sync_ms = excluded.last_full_sync_ms",
                        params![server_id, synced_at_ms],
                    )
                    .map(|_| ())
                    .map_err(map_db_err);
                let _ = reply.send(result);
            }
            WriteCommand::RecordPlay {
                server_id,
                track_id,
                played_at_ms,
            } => {
                let _ = conn.execute(
                    "INSERT INTO play_history (server_id, track_id, play_count, last_played_ms)
                     VALUES (?1, ?2, 1, ?3)
                     ON CONFLICT(server_id, track_id) DO UPDATE SET
                       play_count = play_count + 1,
                       last_played_ms = excluded.last_played_ms",
                    params![server_id, track_id, played_at_ms],
                );
            }
            WriteCommand::SaveEqProfile(profile) => {
                let bands_json = serde_json::to_string(&profile.bands).unwrap_or_default();
                let mode = match profile.mode {
                    resonance_domain::EqMode::Simple => "simple",
                    resonance_domain::EqMode::Parametric => "parametric",
                };
                let _ = conn.execute(
                    "INSERT INTO eq_profiles (id, name, mode, enabled, auto_preamp, preamp_db, bands_json, updated_hlc)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(id) DO UPDATE SET
                       name=excluded.name, mode=excluded.mode, enabled=excluded.enabled,
                       auto_preamp=excluded.auto_preamp, preamp_db=excluded.preamp_db,
                       bands_json=excluded.bands_json, updated_hlc=excluded.updated_hlc",
                    params![
                        profile.id,
                        profile.name,
                        mode,
                        i32::from(profile.enabled),
                        i32::from(profile.auto_preamp),
                        profile.preamp_db,
                        bands_json,
                        profile.updated_hlc as i64
                    ],
                );
            }
            WriteCommand::SaveOutputRule(rule) => {
                let rg = rule.replay_gain_mode.map(|m| match m {
                    resonance_domain::ReplayGainMode::Off => "off",
                    resonance_domain::ReplayGainMode::Track => "track",
                    resonance_domain::ReplayGainMode::Album => "album",
                });
                let _ = conn.execute(
                    "INSERT INTO output_rules (id, transport_pattern, device_pattern, eq_profile_id, replay_gain_mode, updated_hlc)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(id) DO UPDATE SET
                       transport_pattern=excluded.transport_pattern,
                       device_pattern=excluded.device_pattern,
                       eq_profile_id=excluded.eq_profile_id,
                       replay_gain_mode=excluded.replay_gain_mode,
                       updated_hlc=excluded.updated_hlc",
                    params![
                        rule.id,
                        rule.transport_pattern,
                        rule.device_pattern,
                        rule.eq_profile_id,
                        rg,
                        rule.updated_hlc as i64
                    ],
                );
            }
            WriteCommand::SavePlayerQueue {
                state,
                tracks,
                reply,
            } => {
                let _ = reply.send(write_player_queue(&mut conn, &state, &tracks));
            }
            WriteCommand::SavePlayerQueueState { state, reply } => {
                let _ = reply.send(write_player_queue_state(&conn, &state));
            }
            WriteCommand::DownloadQueued {
                server_id,
                track_id,
                part_path,
                expected_bytes,
                downloaded_bytes,
                now_ms,
                reply,
            } => {
                let result = DownloadsRepo::new(&conn).upsert_pending(
                    &server_id,
                    &track_id,
                    &part_path,
                    expected_bytes,
                    downloaded_bytes,
                    now_ms,
                );
                let _ = reply.send(result);
            }
            WriteCommand::DownloadDownloading {
                server_id,
                track_id,
                reply,
            } => {
                let result = DownloadsRepo::new(&conn).mark_downloading(&server_id, &track_id);
                let _ = reply.send(result);
            }
            WriteCommand::DownloadProgress {
                server_id,
                track_id,
                downloaded_bytes,
            } => {
                let _ = DownloadsRepo::new(&conn).update_progress(
                    &server_id,
                    &track_id,
                    downloaded_bytes,
                );
            }
            WriteCommand::DownloadComplete {
                server_id,
                track_id,
                final_path,
                bytes,
                sha256_hex,
                now_ms,
                reply,
            } => {
                let result = DownloadsRepo::new(&conn).mark_complete(
                    &server_id,
                    &track_id,
                    &final_path,
                    bytes,
                    &sha256_hex,
                    now_ms,
                );
                let _ = reply.send(result);
            }
            WriteCommand::DownloadFailed {
                server_id,
                track_id,
                downloaded_bytes,
                reply,
            } => {
                let result = DownloadsRepo::new(&conn).mark_failed(
                    &server_id,
                    &track_id,
                    downloaded_bytes,
                );
                let _ = reply.send(result);
            }
            WriteCommand::AddDownloadPin {
                server_id,
                track_id,
                kind,
                entity_id,
                now_ms,
                reply,
            } => {
                let result = DownloadsRepo::new(&conn).add_pin(
                    &server_id,
                    &track_id,
                    kind,
                    &entity_id,
                    now_ms,
                );
                let _ = reply.send(result);
            }
            WriteCommand::DeleteDownload {
                server_id,
                track_id,
                reply,
            } => {
                let repo = DownloadsRepo::new(&conn);
                let result = (|| {
                    if repo.pin_count(&server_id, &track_id)? > 0 {
                        return Err(AppError::new(
                            ErrorCode::InvalidState,
                            "download is pinned by an album or playlist",
                            false,
                        ));
                    }
                    if let Some(entry) = repo.remove_entry(&server_id, &track_id)? {
                        remove_download_files(&entry);
                    }
                    Ok(())
                })();
                let _ = reply.send(result);
            }
            WriteCommand::DeleteDownloadEntity {
                server_id,
                kind,
                entity_id,
                reply,
            } => {
                let result = DownloadsRepo::new(&conn).release_entity_pins(
                    &server_id,
                    kind,
                    &entity_id,
                );
                let _ = reply.send(result);
            }
            WriteCommand::EvictDownloadsToCap { cap_bytes, reply } => {
                let result = DownloadsRepo::new(&conn).evict_unpinned_to_cap(cap_bytes);
                let _ = reply.send(result);
            }
            WriteCommand::TouchDownload {
                server_id,
                track_id,
                now_ms,
            } => {
                let _ = DownloadsRepo::new(&conn).touch_download(&server_id, &track_id, now_ms);
            }
            WriteCommand::ApplyMutation {
                server_id,
                mutation,
                now_ms,
                reply,
            } => {
                let result = apply_mutation(&mut conn, &server_id, mutation, now_ms);
                let _ = reply.send(result);
            }
            WriteCommand::CompleteMutation { seq, reply } => {
                let result = OutboxRepo::new(&conn).complete(seq);
                let _ = reply.send(result);
            }
            WriteCommand::RescheduleMutation {
                seq,
                attempts,
                next_retry_ms,
                reply,
            } => {
                let result = OutboxRepo::new(&conn).reschedule(seq, attempts, next_retry_ms);
                let _ = reply.send(result);
            }
            WriteCommand::FailMutation {
                seq,
                error,
                failed_at_ms,
                reply,
            } => {
                let result = OutboxRepo::new(&conn).fail(seq, &error, failed_at_ms);
                let _ = reply.send(result);
            }
            WriteCommand::RetryFailedMutations {
                server_id,
                now_ms,
                reply,
            } => {
                let result = OutboxRepo::new(&conn).retry_failed(&server_id, now_ms);
                let _ = reply.send(result);
            }
            WriteCommand::ResolvePlaylistId {
                server_id,
                local_id,
                server_playlist_id,
                reply,
            } => {
                let result =
                    resolve_playlist_id(&mut conn, &server_id, &local_id, &server_playlist_id);
                let _ = reply.send(result);
            }
            WriteCommand::Shutdown => break,
        }
    }
}

fn encode_payload(value: &serde_json::Value) -> AppResult<String> {
    serde_json::to_string(value).map_err(|e| {
        AppError::new(
            ErrorCode::Storage,
            format!("serialize outbox payload: {e}"),
            false,
        )
    })
}

fn refresh_playlist_stats(
    tx: &rusqlite::Transaction<'_>,
    server_id: &str,
    playlist_id: &str,
    now_ms: i64,
) -> AppResult<()> {
    tx.execute(
        "UPDATE playlists
         SET track_count = (SELECT COUNT(*) FROM playlist_tracks
                            WHERE server_id = ?1 AND playlist_id = ?2),
             duration_ms = (SELECT COALESCE(SUM(t.duration_ms), 0)
                            FROM playlist_tracks pt
                            LEFT JOIN tracks t
                              ON t.server_id = pt.server_id AND t.id = pt.track_id
                            WHERE pt.server_id = ?1 AND pt.playlist_id = ?2),
             updated_at_ms = ?3
         WHERE server_id = ?1 AND id = ?2",
        params![server_id, playlist_id, now_ms],
    )
    .map_err(map_db_err)?;
    Ok(())
}

fn apply_mutation(
    conn: &mut Connection,
    server_id: &str,
    mutation: StoreMutation,
    now_ms: i64,
) -> AppResult<MutationReceipt> {
    let tx = conn.transaction().map_err(map_db_err)?;
    let (key, local_playlist_id) = {
        let outbox = OutboxRepo::new(&tx);
        match mutation {
            StoreMutation::SetStarred { track_id, starred } => {
                let updated = tx
                    .execute(
                        "UPDATE tracks SET starred_at_ms = ?3
                         WHERE server_id = ?1 AND id = ?2",
                        params![server_id, track_id, starred.then_some(now_ms)],
                    )
                    .map_err(map_db_err)?;
                if updated == 0 {
                    return Err(AppError::new(
                        ErrorCode::NotFound,
                        "track not found for star mutation",
                        false,
                    ));
                }
                let payload = encode_payload(&json!({
                    "track_id": track_id,
                    "starred": starred,
                }))?;
                (
                    outbox.enqueue(server_id, "set_starred", &payload, now_ms)?,
                    None,
                )
            }
            StoreMutation::SetRating { track_id, rating } => {
                if rating > 5 {
                    return Err(AppError::new(
                        ErrorCode::InvalidState,
                        "rating must be between 0 and 5",
                        false,
                    ));
                }
                let updated = tx
                    .execute(
                        "UPDATE tracks SET rating = ?3
                         WHERE server_id = ?1 AND id = ?2",
                        params![server_id, track_id, rating],
                    )
                    .map_err(map_db_err)?;
                if updated == 0 {
                    return Err(AppError::new(
                        ErrorCode::NotFound,
                        "track not found for rating mutation",
                        false,
                    ));
                }
                let payload = encode_payload(&json!({
                    "track_id": track_id,
                    "rating": rating,
                }))?;
                (
                    outbox.enqueue(server_id, "set_rating", &payload, now_ms)?,
                    None,
                )
            }
            StoreMutation::Scrobble {
                track_id,
                played_at_ms,
            } => {
                tx.execute(
                    "INSERT INTO play_history (server_id, track_id, play_count, last_played_ms)
                     VALUES (?1, ?2, 1, ?3)
                     ON CONFLICT(server_id, track_id) DO UPDATE SET
                       play_count = play_count + 1,
                       last_played_ms = excluded.last_played_ms",
                    params![server_id, track_id, played_at_ms],
                )
                .map_err(map_db_err)?;
                let payload = encode_payload(&json!({
                    "track_id": track_id,
                    "played_at_ms": played_at_ms,
                }))?;
                (
                    outbox.enqueue(server_id, "scrobble", &payload, now_ms)?,
                    None,
                )
            }
            StoreMutation::CreatePlaylist { name, track_ids } => {
                let local_id = format!("local-{}", Uuid::new_v4());
                tx.execute(
                    "INSERT INTO playlists (id, server_id, name, track_count, duration_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                    params![local_id, server_id, name, track_ids.len() as i64, now_ms],
                )
                .map_err(map_db_err)?;
                for (position, track_id) in track_ids.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO playlist_tracks (server_id, playlist_id, position, track_id)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![server_id, local_id, position as i64, track_id],
                    )
                    .map_err(map_db_err)?;
                }
                refresh_playlist_stats(&tx, server_id, &local_id, now_ms)?;
                let payload = encode_payload(&json!({
                    "playlist_id": local_id,
                    "name": name,
                    "track_ids": track_ids,
                }))?;
                (
                    outbox.enqueue(server_id, "create_playlist", &payload, now_ms)?,
                    Some(local_id),
                )
            }
            StoreMutation::AddPlaylistTrack {
                playlist_id,
                track_id,
            } => {
                let exists: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM playlists WHERE server_id = ?1 AND id = ?2)",
                        params![server_id, playlist_id],
                        |r| r.get(0),
                    )
                    .map_err(map_db_err)?;
                if !exists {
                    return Err(AppError::new(
                        ErrorCode::NotFound,
                        "playlist not found for add track",
                        false,
                    ));
                }
                let next_position: i64 = tx
                    .query_row(
                        "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks
                         WHERE server_id = ?1 AND playlist_id = ?2",
                        params![server_id, playlist_id],
                        |r| r.get(0),
                    )
                    .map_err(map_db_err)?;
                tx.execute(
                    "INSERT INTO playlist_tracks (server_id, playlist_id, position, track_id)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![server_id, playlist_id, next_position, track_id],
                )
                .map_err(map_db_err)?;
                refresh_playlist_stats(&tx, server_id, &playlist_id, now_ms)?;
                let payload = encode_payload(&json!({
                    "playlist_id": playlist_id,
                    "track_id": track_id,
                }))?;
                (
                    outbox.enqueue(server_id, "add_playlist_track", &payload, now_ms)?,
                    None,
                )
            }
            StoreMutation::RemovePlaylistTrack { playlist_id, index } => {
                let mut stmt = tx
                    .prepare(
                        "SELECT track_id FROM playlist_tracks
                         WHERE server_id = ?1 AND playlist_id = ?2
                         ORDER BY position ASC",
                    )
                    .map_err(map_db_err)?;
                let mut track_ids = stmt
                    .query_map(params![server_id, playlist_id], |r| r.get::<_, String>(0))
                    .map_err(map_db_err)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(map_db_err)?;
                drop(stmt);
                let idx = index as usize;
                if idx >= track_ids.len() {
                    return Err(AppError::new(
                        ErrorCode::NotFound,
                        "playlist track index out of range",
                        false,
                    ));
                }
                track_ids.remove(idx);
                tx.execute(
                    "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
                    params![server_id, playlist_id],
                )
                .map_err(map_db_err)?;
                for (position, track_id) in track_ids.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO playlist_tracks (server_id, playlist_id, position, track_id)
                         VALUES (?1, ?2, ?3, ?4)",
                        params![server_id, playlist_id, position as i64, track_id],
                    )
                    .map_err(map_db_err)?;
                }
                refresh_playlist_stats(&tx, server_id, &playlist_id, now_ms)?;
                let payload = encode_payload(&json!({
                    "playlist_id": playlist_id,
                    "index": index,
                }))?;
                (
                    outbox.enqueue(server_id, "remove_playlist_track", &payload, now_ms)?,
                    None,
                )
            }
        }
    };
    tx.commit().map_err(map_db_err)?;
    Ok(MutationReceipt {
        idempotency_key: key,
        playlist_id: local_playlist_id,
    })
}

fn resolve_playlist_id(
    conn: &mut Connection,
    server_id: &str,
    local_id: &str,
    server_playlist_id: &str,
) -> AppResult<()> {
    let tx = conn.transaction().map_err(map_db_err)?;
    tx.execute_batch("PRAGMA defer_foreign_keys = ON")
        .map_err(map_db_err)?;
    let updated = tx
        .execute(
            "UPDATE playlists SET id = ?3 WHERE server_id = ?1 AND id = ?2",
            params![server_id, local_id, server_playlist_id],
        )
        .map_err(map_db_err)?;
    if updated == 0 {
        return Err(AppError::new(
            ErrorCode::NotFound,
            "local playlist not found for id resolution",
            false,
        ));
    }
    tx.execute(
        "UPDATE playlist_tracks SET playlist_id = ?3
         WHERE server_id = ?1 AND playlist_id = ?2",
        params![server_id, local_id, server_playlist_id],
    )
    .map_err(map_db_err)?;
    OutboxRepo::new(&tx).rewrite_playlist_id(server_id, local_id, server_playlist_id)?;
    tx.commit().map_err(map_db_err)
}

fn upsert_fts_row(
    tx: &rusqlite::Transaction<'_>,
    server_id: &str,
    entity_kind: &str,
    entity_id: &str,
    title: &str,
    subtitle: &str,
) -> AppResult<()> {
    tx.execute(
        "DELETE FROM fts_library WHERE server_id = ?1 AND entity_kind = ?2 AND entity_id = ?3",
        params![server_id, entity_kind, entity_id],
    )
    .map_err(map_db_err)?;
    tx.execute(
        "INSERT INTO fts_library (server_id, entity_kind, entity_id, title, subtitle)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![server_id, entity_kind, entity_id, title, subtitle],
    )
    .map_err(map_db_err)?;
    Ok(())
}

fn upsert_artists(conn: &mut Connection, artists: &[Artist]) -> AppResult<()> {
    let tx = conn.transaction().map_err(map_db_err)?;
    {
        let mut stmt = tx
            .prepare_cached(
                "INSERT INTO artists (id, server_id, name, sort_name, album_count, cover_art_id, starred_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(server_id, id) DO UPDATE SET
                   name=excluded.name, sort_name=excluded.sort_name, album_count=excluded.album_count,
                   cover_art_id=excluded.cover_art_id, starred_at_ms=excluded.starred_at_ms",
            )
            .map_err(map_db_err)?;
        for a in artists {
            stmt.execute(params![
                a.id,
                a.server_id,
                a.name,
                a.name.to_lowercase(),
                a.album_count,
                a.cover_art_id,
                a.starred_at_ms
            ])
            .map_err(map_db_err)?;
            upsert_fts_row(&tx, &a.server_id, "artist", &a.id, &a.name, "")?;
        }
    }
    tx.commit().map_err(map_db_err)
}

fn upsert_albums(conn: &mut Connection, albums: &[Album]) -> AppResult<()> {
    let tx = conn.transaction().map_err(map_db_err)?;
    {
        let mut stmt = tx
            .prepare_cached(
                "INSERT INTO albums (id, server_id, name, sort_name, artist, artist_id, year, genre, track_count, duration_ms, cover_art_id, starred_at_ms, created_at_ms)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(server_id, id) DO UPDATE SET
                   name=excluded.name, sort_name=excluded.sort_name, artist=excluded.artist,
                   artist_id=excluded.artist_id, year=excluded.year, genre=excluded.genre,
                   track_count=excluded.track_count, duration_ms=excluded.duration_ms,
                   cover_art_id=excluded.cover_art_id, starred_at_ms=excluded.starred_at_ms",
            )
            .map_err(map_db_err)?;
        for al in albums {
            stmt.execute(params![
                al.id,
                al.server_id,
                al.name,
                al.name.to_lowercase(),
                al.artist,
                al.artist_id,
                al.year,
                al.genre,
                al.track_count,
                al.duration_ms as i64,
                al.cover_art_id,
                al.starred_at_ms,
                al.created_at_ms
            ])
            .map_err(map_db_err)?;
            upsert_fts_row(&tx, &al.server_id, "album", &al.id, &al.name, &al.artist)?;
        }
    }
    tx.commit().map_err(map_db_err)
}

fn upsert_tracks(conn: &mut Connection, tracks: &[Track]) -> AppResult<()> {
    let tx = conn.transaction().map_err(map_db_err)?;
    {
        let mut stmt = tx
            .prepare_cached(
                "INSERT INTO tracks (
                    id, server_id, title, artist, artist_id, album, album_id, track_number, disc_number,
                    year, genre, duration_ms, cover_art_id, codec, bitrate_kbps, sample_rate_hz, bit_depth,
                    channels, file_size_bytes, starred_at_ms, rating, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25)
                 ON CONFLICT(server_id, id) DO UPDATE SET
                   title=excluded.title, artist=excluded.artist, album=excluded.album,
                   duration_ms=excluded.duration_ms, codec=excluded.codec,
                   starred_at_ms=excluded.starred_at_ms, rating=excluded.rating,
                   rg_track_gain=excluded.rg_track_gain, rg_album_gain=excluded.rg_album_gain",
            )
            .map_err(map_db_err)?;
        for t in tracks {
            let codec = format!("{:?}", t.codec).to_lowercase();
            stmt.execute(params![
                t.id,
                t.server_id,
                t.title,
                t.artist,
                t.artist_id,
                t.album,
                t.album_id,
                t.track_number,
                t.disc_number,
                t.year,
                t.genre,
                t.duration_ms as i64,
                t.cover_art_id,
                codec,
                t.bitrate_kbps,
                t.sample_rate_hz,
                t.bit_depth.map(u32::from),
                t.channels.map(u32::from),
                t.file_size_bytes.map(|v| v as i64),
                t.starred_at_ms,
                t.rating.map(u32::from),
                t.replay_gain.track_gain_db,
                t.replay_gain.track_peak,
                t.replay_gain.album_gain_db,
                t.replay_gain.album_peak
            ])
            .map_err(map_db_err)?;
            let sub = format!("{} {}", t.artist, t.album);
            upsert_fts_row(&tx, &t.server_id, "track", &t.id, &t.title, &sub)?;
        }
    }
    tx.commit().map_err(map_db_err)
}
