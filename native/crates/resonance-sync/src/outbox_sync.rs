use crate::subsonic::{AuthCredentials, SubsonicClient};
use resonance_domain::{AppError, AppResult, ErrorCode};
use resonance_store::{
    open_read_conn, OutboxOp, OutboxRepo, StoreWriter, WriteCommand,
};
use serde_json::Value;
use std::path::Path;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OutboxFlushSummary {
    pub applied: u64,
    pub retried: u64,
    pub failed: u64,
    pub pending: u64,
    pub failed_total: u64,
}

struct MutationRequest {
    endpoint: &'static str,
    params: Vec<(&'static str, String)>,
}

fn field_str<'a>(payload: &'a Value, name: &str) -> AppResult<&'a str> {
    payload
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::Storage,
                format!("invalid outbox payload: missing {name}"),
                false,
            )
        })
}

fn build_request(op: &OutboxOp) -> AppResult<MutationRequest> {
    let payload: Value = serde_json::from_str(&op.payload_json).map_err(|e| {
        AppError::new(
            ErrorCode::Storage,
            format!("invalid outbox payload: {e}"),
            false,
        )
    })?;
    let mut params: Vec<(&'static str, String)> = Vec::new();
    let endpoint = match op.op_kind.as_str() {
        "set_starred" => {
            let starred = payload
                .get("starred")
                .and_then(Value::as_bool)
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::Storage,
                        "invalid outbox payload: missing starred",
                        false,
                    )
                })?;
            params.push(("id", field_str(&payload, "track_id")?.to_string()));
            if starred {
                "star"
            } else {
                "unstar"
            }
        }
        "set_rating" => {
            let rating = payload.get("rating").and_then(Value::as_u64).ok_or_else(|| {
                AppError::new(
                    ErrorCode::Storage,
                    "invalid outbox payload: missing rating",
                    false,
                )
            })?;
            params.push(("id", field_str(&payload, "track_id")?.to_string()));
            params.push(("rating", rating.to_string()));
            "setRating"
        }
        "scrobble" => {
            let time = payload
                .get("played_at_ms")
                .and_then(Value::as_i64)
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::Storage,
                        "invalid outbox payload: missing played_at_ms",
                        false,
                    )
                })?;
            params.push(("id", field_str(&payload, "track_id")?.to_string()));
            params.push(("time", time.to_string()));
            params.push(("submission", "true".to_string()));
            "scrobble"
        }
        "create_playlist" => {
            params.push(("name", field_str(&payload, "name")?.to_string()));
            let track_ids = payload
                .get("track_ids")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    AppError::new(
                        ErrorCode::Storage,
                        "invalid outbox payload: missing track_ids",
                        false,
                    )
                })?;
            for track_id in track_ids {
                let id = track_id.as_str().ok_or_else(|| {
                    AppError::new(
                        ErrorCode::Storage,
                        "invalid outbox payload: track id must be a string",
                        false,
                    )
                })?;
                params.push(("songId", id.to_string()));
            }
            "createPlaylist"
        }
        "add_playlist_track" => {
            params.push((
                "playlistId",
                field_str(&payload, "playlist_id")?.to_string(),
            ));
            params.push(("songIdToAdd", field_str(&payload, "track_id")?.to_string()));
            "updatePlaylist"
        }
        "remove_playlist_track" => {
            let index = payload.get("index").and_then(Value::as_u64).ok_or_else(|| {
                AppError::new(
                    ErrorCode::Storage,
                    "invalid outbox payload: missing index",
                    false,
                )
            })?;
            params.push((
                "playlistId",
                field_str(&payload, "playlist_id")?.to_string(),
            ));
            params.push(("songIndexToRemove", index.to_string()));
            "updatePlaylist"
        }
        other => {
            return Err(AppError::new(
                ErrorCode::Storage,
                format!("unknown outbox operation: {other}"),
                false,
            ));
        }
    };
    Ok(MutationRequest { endpoint, params })
}

pub fn retry_backoff_ms(attempts: u32) -> i64 {
    let exponent = attempts.saturating_sub(1).min(6);
    (5_000_i64 << exponent).min(300_000)
}

/// Mutations that are idempotent under standard OpenSubsonic semantics and
/// therefore safe to retry after an ambiguous network/5xx failure.
fn is_idempotent(op_kind: &str) -> bool {
    matches!(
        op_kind,
        "set_starred" | "set_rating" | "scrobble"
    )
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Flushes durable outbox mutations sequentially in FIFO order. Successful ops
/// are deleted only after the server acknowledges them; transient failures keep
/// the op pending with exponential backoff; permanent rejections stay in SQLite
/// with their error for visible conflict recovery.
pub struct OutboxSyncEngine<'a> {
    client: &'a SubsonicClient,
    writer: &'a StoreWriter,
    db_path: &'a Path,
}

impl<'a> OutboxSyncEngine<'a> {
    pub fn new(client: &'a SubsonicClient, writer: &'a StoreWriter, db_path: &'a Path) -> Self {
        Self {
            client,
            writer,
            db_path,
        }
    }

    fn write_call<T>(
        &self,
        build: impl FnOnce(mpsc::Sender<AppResult<T>>) -> WriteCommand,
    ) -> AppResult<T> {
        let (reply, rx) = mpsc::channel();
        self.writer.send(build(reply))?;
        match rx.recv() {
            Ok(result) => result,
            Err(_) => Err(AppError::new(
                ErrorCode::Storage,
                "writer channel closed",
                true,
            )),
        }
    }

    pub async fn flush(
        &self,
        server_id: &str,
        creds: &AuthCredentials,
        ignore_backoff: bool,
    ) -> AppResult<OutboxFlushSummary> {
        let mut summary = OutboxFlushSummary::default();
        loop {
            let now = now_ms();
            let op = {
                let conn = open_read_conn(self.db_path)?;
                // Always consider the FIFO head so newer mutations never jump ahead of a
                // backed-off older one; explicit reconnect flushes ignore its delay.
                OutboxRepo::new(&conn).fetch_next_pending(server_id, now, true)?
            };
            let Some(op) = op else {
                break;
            };
            if !ignore_backoff && op.next_retry_ms > now {
                break;
            }
            let request = match build_request(&op) {
                Ok(request) => request,
                Err(err) => {
                    self.write_call(|reply| WriteCommand::FailMutation {
                        seq: op.seq,
                        error: err.message,
                        failed_at_ms: now_ms(),
                        reply,
                    })?;
                    summary.failed += 1;
                    continue;
                }
            };
            let borrowed: Vec<(&str, &str)> = request
                .params
                .iter()
                .map(|(k, v)| (*k, v.as_str()))
                .collect();
            match self
                .client
                .mutate_json(creds, request.endpoint, &borrowed)
                .await
            {
                Ok(sr) => {
                    if op.op_kind == "create_playlist" {
                        if let Some(playlist_id) = sr
                            .get("playlist")
                            .and_then(|p| p.get("id"))
                            .and_then(Value::as_str)
                        {
                            let local_id =
                                serde_json::from_str::<Value>(&op.payload_json)
                                    .ok()
                                    .and_then(|v| {
                                        v.get("playlist_id")
                                            .and_then(Value::as_str)
                                            .map(ToOwned::to_owned)
                                    });
                            if let Some(local_id) = local_id {
                                self.write_call(|reply| WriteCommand::ResolvePlaylistId {
                                    server_id: server_id.to_string(),
                                    local_id,
                                    server_playlist_id: playlist_id.to_string(),
                                    reply,
                                })?;
                            }
                        }
                    }
                    self.write_call(|reply| WriteCommand::CompleteMutation {
                        seq: op.seq,
                        reply,
                    })?;
                    summary.applied += 1;
                }
                Err(err) if err.retryable && is_idempotent(&op.op_kind) => {
                    let attempts = op.attempts.saturating_add(1);
                    let next_retry_ms = now_ms().saturating_add(retry_backoff_ms(attempts));
                    self.write_call(|reply| WriteCommand::RescheduleMutation {
                        seq: op.seq,
                        attempts,
                        next_retry_ms,
                        reply,
                    })?;
                    summary.retried += 1;
                    // Connectivity or server availability is likely down; retry later.
                    break;
                }
                Err(err) if err.retryable => {
                    // Standard OpenSubsonic has no idempotency-key contract. A transient
                    // failure after sending a playlist mutation is ambiguous (the server may
                    // have applied it), so surface it for explicit recovery instead of
                    // blindly replaying and risking a duplicate. The op stays in SQLite.
                    self.write_call(|reply| WriteCommand::FailMutation {
                        seq: op.seq,
                        error: format!(
                            "ambiguous failure after send; not retried to avoid duplicate: {}",
                            err.message
                        ),
                        failed_at_ms: now_ms(),
                        reply,
                    })?;
                    summary.failed += 1;
                }
                Err(err) => {
                    self.write_call(|reply| WriteCommand::FailMutation {
                        seq: op.seq,
                        error: err.message,
                        failed_at_ms: now_ms(),
                        reply,
                    })?;
                    summary.failed += 1;
                }
            }
        }
        let conn = open_read_conn(self.db_path)?;
        let counts = OutboxRepo::new(&conn).counts(server_id)?;
        summary.pending = counts.pending;
        summary.failed_total = counts.failed;
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::retry_backoff_ms;

    #[test]
    fn retry_backoff_grows_exponentially_and_caps() {
        assert_eq!(retry_backoff_ms(1), 5_000);
        assert_eq!(retry_backoff_ms(2), 10_000);
        assert_eq!(retry_backoff_ms(3), 20_000);
        assert_eq!(retry_backoff_ms(7), 300_000);
        assert_eq!(retry_backoff_ms(30), 300_000);
    }
}
