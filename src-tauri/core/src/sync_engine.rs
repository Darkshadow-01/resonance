use crate::error::{AppError, AppResult};
use crate::subsonic_client::{AuthConfig, SyncApiClient};
use futures_util::stream::{self, StreamExt};
use rusqlite::Connection;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

fn lock_conn(conn: &Mutex<Connection>) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
    conn.lock().map_err(|e| AppError::System(e.to_string()))
}

/// Whole-table set-diff delete for one server: rows of `table` whose
/// `column` is absent from `keep` (artists, albums, playlists,
/// playlist_tracks — slice 10). `table`/`column` are string literals at
/// every call site — never user input. The id set rides as one JSON array
/// (`json_each`), so library size never hits `SQLITE_MAX_VARIABLE_NUMBER`.
/// Serialization failure aborts the caller's transaction (fail-safe: the
/// alternative — an empty keep set — would delete every row). The
/// parent-scoped variant (one album's tracks) is deliberately *not* this
/// helper: it lives inline in `write_tracks`, where the `album_id`
/// predicate is visible next to the statement it guards.
fn delete_missing<S: serde::Serialize>(
    tx: &rusqlite::Transaction<'_>,
    sid: &str,
    table: &str,
    column: &str,
    keep: &[S],
) -> AppResult<usize> {
    let keep_json = serde_json::to_string(keep)
        .map_err(|e| AppError::System(format!("sync id set not serializable: {e}")))?;
    let sql = format!(
        "DELETE FROM {table} WHERE server_id = ?1 AND {column} NOT IN \
         (SELECT value FROM json_each(?2))"
    );
    Ok(tx.execute(&sql, rusqlite::params![sid, keep_json])?)
}

/// Reconcile a phase that just fetched its COMPLETE id set (artists, albums
/// — slice 10): delete local rows the server no longer reports; the FKs'
/// `ON DELETE CASCADE` removes their child tracks/albums in the same
/// transaction. Guard: an empty `keep` is far more likely a misbehaving
/// server than a genuinely wiped library, and the local rows carry
/// local-first play stats (`play_count`, `last_played_at`) — refuse the
/// wipe and log loudly instead. Same philosophy as the delta's
/// empty-index guard rail; emptying a library on purpose is the explicit
/// *Delete All Data* action, not a side effect of a glitched fetch.
fn reconcile_set(
    tx: &rusqlite::Transaction<'_>,
    sid: &str,
    table: &str,
    column: &str,
    keep: &[String],
) -> AppResult<usize> {
    if keep.is_empty() {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE server_id = ?1");
        let local: i64 = tx.query_row(&sql, [sid], |row| row.get(0))?;
        if local > 0 {
            tracing::warn!(
                target: "sync",
                table,
                local,
                "complete fetch came back empty; refusing to delete local rows (set-diff skipped)"
            );
        }
        return Ok(0);
    }
    delete_missing(tx, sid, table, column, keep)
}

/// Cancellation payload the frontend matches on (serialized as
/// `System error: Sync cancelled`) to dismiss a run the user stopped without
/// surfacing a failure.
pub const SYNC_CANCELLED: &str = "Sync cancelled";

/// Concurrent `getAlbum` requests in flight during the tracks phase. Bounded
/// so a 10k-album library can never open a connection storm against the server.
const ALBUM_FETCH_CONCURRENCY: usize = 6;

/// Albums committed per transaction — the unit of both batching and resume:
/// every chunk's albums land atomically, so a killed run leaves whole albums
/// missing (never half-written) and the candidate query re-picks exactly
/// those on the next run.
const TRACK_WRITE_BATCH: usize = 500;

/// Floor between batch commits: keeps a long write phase from running
/// back-to-back transactions and paces fetch bursts toward the server.
const TRACK_WRITE_BATCH_FLOOR: Duration = Duration::from_millis(50);

/// `sync_state` key for where the tracks phase stopped, if a run was killed
/// mid-phase. Written inside every batch transaction, cleared when the phase
/// completes. Informational — the candidate query (missing data), not this
/// cursor, decides what gets fetched; the cursor exists so a resume can be
/// logged and observed.
const TRACKS_RESUME_CURSOR_KEY: &str = "tracks_resume_cursor";

/// `sync_state` key for the unix timestamp of the last successful **full**
/// sync. A delta's `ifModifiedSince` index only ever contains entries that
/// *changed* — content deleted on the server is simply absent from every
/// delta response, so nothing downstream can learn it from deltas alone
/// (slice 10). This marker schedules the periodic full resync that does the
/// deletion set-diff; an absent marker means a pre-marker install that has
/// never had a reconciling full sync (i.e. also stale).
const LAST_FULL_SYNC_KEY: &str = "last_full_sync_ts";

/// Cadence for [`SyncEngine::delta_sync`]'s periodic delegation to the full
/// pipeline: when the last reconciling full sync is older than this (or was
/// never recorded), the "delta" run silently becomes a full sync.
const FULL_RESYNC_AFTER_SECS: i64 = 7 * 24 * 60 * 60;

/// Attempts per album (initial + retries) before the album is skipped.
const ALBUM_FETCH_ATTEMPTS: u32 = 3;

/// Base for exponential backoff between retries (250ms, then 500ms).
const ALBUM_FETCH_BACKOFF: Duration = Duration::from_millis(250);

/// Emit a tracks progress event every N album fetches (plus the first and the
/// last), so a large library doesn't flood the webview with events.
const TRACKS_PROGRESS_EVERY: u32 = 10;

/// Cooperative cancellation token for a single sync run.
///
/// The engine only ever consults a token it was handed via
/// [`SyncEngine::with_cancel`]; the process-wide registry below exists purely
/// so a *different* command invocation (`start_sync { cancel: true }`) can flip
/// the token of the run that is currently in flight.
#[derive(Clone, Debug, Default)]
pub struct SyncCancel(Arc<AtomicBool>);

impl SyncCancel {
    /// A fresh, un-cancelled token.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ask the run holding this token to stop at its next checkpoint.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    fn same_as(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The token of the sync run currently in flight, if any.
static ACTIVE_SYNC: Mutex<Option<SyncCancel>> = Mutex::new(None);

/// Registration of a sync run in the process-wide registry. Dropping it clears
/// the registry (and, if a newer run already replaced this token, leaves that
/// newer run alone).
pub struct ActiveSyncGuard {
    token: SyncCancel,
}

impl ActiveSyncGuard {
    /// The token to hand the engine so this run honours cancellation.
    pub fn token(&self) -> SyncCancel {
        self.token.clone()
    }
}

impl Drop for ActiveSyncGuard {
    fn drop(&mut self) {
        let mut active = ACTIVE_SYNC.lock().unwrap_or_else(|e| e.into_inner());
        if active.as_ref().is_some_and(|t| t.same_as(&self.token)) {
            *active = None;
        }
    }
}

/// Claim the "active sync" slot. A run that is already active gets cancelled
/// first, so a re-invoked sync always supersedes a stale one instead of
/// running alongside it.
pub fn begin_active_sync() -> ActiveSyncGuard {
    let token = SyncCancel::new();
    let previous = {
        let mut active = ACTIVE_SYNC.lock().unwrap_or_else(|e| e.into_inner());
        active.replace(token.clone())
    };
    if let Some(previous) = previous {
        previous.cancel();
    }
    ActiveSyncGuard { token }
}

/// Request cancellation of whatever sync is in flight.
/// Returns `false` when no sync is registered (nothing to cancel).
pub fn request_active_cancel() -> bool {
    let active = ACTIVE_SYNC.lock().unwrap_or_else(|e| e.into_inner());
    match active.as_ref() {
        Some(token) => {
            token.cancel();
            true
        }
        None => false,
    }
}

/// Result of one tracks phase: songs written plus albums whose fetch failed
/// after retries (non-fatal — they keep whatever cached tracks they had).
struct TracksPhase {
    songs: u32,
    failed_albums: Vec<String>,
}

/// Outcome of a single album's detail fetch.
// Not boxed: the enum lives only from the fetch to its destructure a few
// lines later, so the extra heap traffic would buy nothing.
#[allow(clippy::large_enum_variant)]
enum AlbumFetchOutcome {
    Detail(crate::subsonic_client::AlbumDetail),
    /// Gave up (non-retryable error, or retries exhausted) — album skipped,
    /// its locally cached tracks stay untouched.
    Failed,
    /// The user cancelled the run; aborts the whole phase.
    Cancelled,
}

/// Phase of a sync, as reported on the `sync-progress` Tauri event.
///
/// Serialized lowercase; keep in lockstep with `SyncProgressPhase` in
/// `src/lib/services/sync.ts` (the TS mirror of this contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncPhase {
    /// Fetching and writing the artist list.
    Artists,
    /// Paging through the server album list.
    Albums,
    /// Fetching per-album track details.
    Tracks,
    /// Tail steps after the core library: playlists, then favorites.
    Finalizing,
    /// Terminal: the sync finished successfully (`completed`/`total` are 1/1).
    Complete,
    /// Terminal: the sync failed; `message` carries the error.
    Error,
}

/// Authoritative payload of the `sync-progress` Tauri event.
///
/// `completed`/`total` are numeric counts **for the active phase**: `total`
/// is 0 only while a total is genuinely unknown, and each phase closes with
/// `completed == total`. Mirrored by `SyncProgressEvent` in
/// `src/lib/services/sync.ts` — change both in the same change set.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SyncProgressEvent {
    pub phase: SyncPhase,
    pub completed: u32,
    pub total: u32,
    /// Short human-readable label (never a debug string); the frontend may
    /// use it verbatim or derive its own copy from `phase`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Milliseconds since this run started, stamped by the run wrapper
    /// ([`Self::stamp`]) at emit time. Absent until stamped.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elapsed_ms: Option<u64>,
    /// Estimated milliseconds until the tracks phase finishes — derived from
    /// the observed rate (`elapsed * remaining / completed`), so it only
    /// appears mid-tracks once a rate exists. Absent everywhere else.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_ms: Option<u64>,
}

impl SyncProgressEvent {
    pub fn new(phase: SyncPhase, completed: u32, total: u32, message: &str) -> Self {
        Self {
            phase,
            completed,
            total,
            message: Some(message.to_string()),
            elapsed_ms: None,
            eta_ms: None,
        }
    }

    /// Terminal success event: one completed step out of one.
    pub fn complete(message: impl Into<String>) -> Self {
        Self {
            phase: SyncPhase::Complete,
            completed: 1,
            total: 1,
            message: Some(message.into()),
            elapsed_ms: None,
            eta_ms: None,
        }
    }

    /// Terminal failure event; counts are the last progress reported before
    /// the error (0/0 when the very first phase failed before any counts).
    pub fn error(message: impl Into<String>, completed: u32, total: u32) -> Self {
        Self {
            phase: SyncPhase::Error,
            completed,
            total,
            message: Some(message.into()),
            elapsed_ms: None,
            eta_ms: None,
        }
    }

    /// Wall-clock timing, stamped by the run wrapper at emit time (not at
    /// construction, so queue latency in the callback doesn't count).
    ///
    /// `eta_ms` is only meaningful while the tracks phase has a real total
    /// and a rate to extrapolate from; every other event reports elapsed
    /// only.
    fn stamp(&mut self, run_started: Instant) {
        let elapsed_ms = run_started.elapsed().as_millis() as u64;
        self.elapsed_ms = Some(elapsed_ms);
        self.eta_ms = if matches!(self.phase, SyncPhase::Tracks)
            && self.completed > 0
            && self.total > self.completed
        {
            let remaining = (self.total - self.completed) as u64;
            Some(elapsed_ms.saturating_mul(remaining) / self.completed as u64)
        } else {
            None
        };
    }
}

/// User-facing phase labels emitted alongside the numeric counts.
const LABEL_ARTISTS: &str = "Syncing Artists...";
const LABEL_ALBUMS: &str = "Syncing Albums...";
const LABEL_TRACKS: &str = "Syncing Tracks...";
const LABEL_PLAYLISTS: &str = "Syncing Playlists...";
const LABEL_FAVORITES: &str = "Syncing Favorites...";

pub struct SyncEngine<'a, C: SyncApiClient> {
    client: &'a C,
    auth: &'a AuthConfig,
    cancel: SyncCancel,
}

impl<'a, C: SyncApiClient> SyncEngine<'a, C> {
    pub fn new(client: &'a C, auth: &'a AuthConfig) -> Self {
        Self {
            client,
            auth,
            cancel: SyncCancel::new(),
        }
    }

    /// Attach a cancellation token so this run can be stopped from outside
    /// (see [`begin_active_sync`] / [`request_active_cancel`]).
    pub fn with_cancel(mut self, cancel: SyncCancel) -> Self {
        self.cancel = cancel;
        self
    }

    fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    /// Checked at every phase boundary and inside the hot loops: cancellation
    /// is cooperative, so the worst latency is one in-flight HTTP request.
    fn ensure_not_cancelled(&self) -> AppResult<()> {
        if self.cancelled() {
            Err(AppError::System(SYNC_CANCELLED.into()))
        } else {
            Ok(())
        }
    }

    /// All rows written by this sync are scoped to the syncing server.
    fn sid(&self) -> String {
        self.auth.server_id()
    }

    /// Full library sync. Emits a numeric [`SyncProgressEvent`] per phase and
    /// always finishes with a terminal event: [`SyncPhase::Complete`] on
    /// success, or [`SyncPhase::Error`] (carrying the last counts seen) on
    /// failure — the frontend can never be left waiting on a dead bar.
    pub async fn sync_all(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<()> {
        tracing::info!(target: "sync", "Starting full library sync");
        // Taken before the first fetch, and recorded as the delta baseline on
        // success: changes made *during* the run are re-offered to the next
        // delta instead of falling through the gap. Without this a full resync
        // would leave no baseline and every subsequent delta would delegate
        // back to a full sync.
        let started_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        // Last (completed, total) reported, so a failure can say where it stopped.
        let last_counts = Mutex::new((0u32, 0u32));
        // Wall clock for `elapsed_ms`/`eta_ms` on every event this wrapper
        // emits (constructed here, before the first fetch).
        let run_started = Instant::now();
        let report = |mut progress: SyncProgressEvent| {
            if !matches!(progress.phase, SyncPhase::Complete | SyncPhase::Error) {
                if let Ok(mut counts) = last_counts.lock() {
                    *counts = (progress.completed, progress.total);
                }
            }
            progress.stamp(run_started);
            on_progress(progress);
        };
        let result = self.sync_phases(conn, &report).await;
        match result {
            Ok(failed_albums) => {
                if !failed_albums.is_empty() {
                    // Aggregate (sorted) so one log line explains every album
                    // that kept its stale local tracks after this run.
                    tracing::warn!(
                        target: "sync",
                        count = failed_albums.len(),
                        albums = %failed_albums.join(","),
                        "some album track fetches failed; their cached tracks were left untouched"
                    );
                }
                self.store_baseline(conn, started_ts)?;
                // This run held the complete index, so it is the run that
                // reconciled deletions — stamp it as the delta path's
                // periodic full-resync marker (slice 10).
                self.store_last_full_sync(conn, started_ts)?;
                tracing::info!(target: "sync", "Full library sync complete");
                let mut done = SyncProgressEvent::complete("Sync Complete");
                done.stamp(run_started);
                on_progress(done);
                Ok(())
            }
            Err(err) => {
                let (completed, total) = last_counts.lock().map(|counts| *counts).unwrap_or((0, 0));
                let mut failed = SyncProgressEvent::error(err.to_string(), completed, total);
                failed.stamp(run_started);
                on_progress(failed);
                Err(err)
            }
        }
    }

    /// The full-sync phases in order; terminal events belong to [`Self::sync_all`].
    /// Returns the (sorted) album ids whose track fetch failed — non-fatal, but
    /// worth surfacing in the summary log.
    async fn sync_phases(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<Vec<String>> {
        self.ensure_not_cancelled()?;
        self.sync_artists(conn, on_progress).await?;
        self.ensure_not_cancelled()?;
        self.sync_albums(conn, on_progress).await?;
        let failed_albums = self.sync_tracks(conn, on_progress).await?;
        self.ensure_not_cancelled()?;
        self.sync_playlists(conn, on_progress).await?;
        self.ensure_not_cancelled()?;
        self.sync_starred(conn, on_progress).await?;
        Ok(failed_albums)
    }

    /// Incremental sync: pull only what changed since the last run.
    ///
    /// Wraps the work the same way [`Self::sync_all`] does — the frontend can
    /// never be left waiting on a dead bar: a terminal [`SyncPhase::Complete`]
    /// (summary counts) or [`SyncPhase::Error`] (last counts) always closes the
    /// run. Emits `artists`/`albums`/`tracks` progress for the phases it
    /// actually runs.
    ///
    /// Guard rail (P1-1): if the delta leaves the library empty — first run,
    /// or a server whose getIndexes answered with nothing — it falls back to a
    /// full sync so "Sync" can never strand the user with nothing.
    /// [`Self::sync_all`] closes the run itself in that case, hence the
    /// `Ok(None)` early return below (no second terminal event).
    pub async fn delta_sync(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<DeltaSyncResult> {
        // Timestamp taken *before* any fetch: changes made while this run is
        // in flight are re-offered by the next delta instead of being skipped.
        let started_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        // Wall clock for `elapsed_ms`/`eta_ms` (mirrors `sync_all`).
        let run_started = Instant::now();

        self.ensure_not_cancelled()?;
        let scan_status = self.client.get_scan_status(self.auth).await?;
        if scan_status.scanning {
            // Delta sync has no dedicated "waiting" phase in the contract;
            // the message carries the meaning.
            let mut waiting = SyncProgressEvent::new(
                SyncPhase::Finalizing,
                0,
                0,
                "Library scan in progress, waiting...",
            );
            waiting.stamp(run_started);
            on_progress(waiting);
            let mut deferred =
                SyncProgressEvent::complete("Library scan in progress, sync deferred");
            deferred.stamp(run_started);
            on_progress(deferred);
            return Ok(DeltaSyncResult::default());
        }

        // P1-1: no baseline => nothing to diff against, and a bare getIndexes
        // can't be trusted to produce a complete library. Bootstrap instead.
        if self.last_sync_ts(conn)?.is_none() {
            tracing::info!(
                target: "sync",
                "delta sync has no baseline; delegating to a full sync"
            );
            self.sync_all(conn, on_progress).await?;
            return Ok(DeltaSyncResult::default());
        }

        // Deletion reconciliation (slice 10): a delta sees only entries that
        // CHANGED — an album/artist the server deleted is absent from every
        // `ifModifiedSince` response, so no amount of delta runs could ever
        // remove its local rows. When the last *full* sync (the run that
        // set-diffs the complete index) is stale or was never recorded, this
        // "delta" becomes a full sync. Same delegation shape — and same
        // "close the run exactly once" contract — as the guard above: the
        // full pipeline emits its own terminal event.
        if self.full_sync_is_stale(conn)? {
            tracing::info!(
                target: "sync",
                "delta sync: last full resync is stale or missing; delegating to a full sync"
            );
            self.sync_all(conn, on_progress).await?;
            return Ok(DeltaSyncResult::default());
        }

        // Last (completed, total) reported, so a failure can say where it
        // stopped — mirrors the wrapper `sync_all` applies.
        let last_counts = Mutex::new((0u32, 0u32));
        // Set when `sync_all` (a fallback below) already closed the run, so
        // this wrapper never emits a second terminal event.
        let terminal_emitted = AtomicBool::new(false);
        let report = |mut progress: SyncProgressEvent| {
            if matches!(progress.phase, SyncPhase::Complete | SyncPhase::Error) {
                terminal_emitted.store(true, Ordering::SeqCst);
            } else if let Ok(mut counts) = last_counts.lock() {
                *counts = (progress.completed, progress.total);
            }
            progress.stamp(run_started);
            on_progress(progress);
        };

        match self.write_delta(conn, &report, started_ts).await {
            // `None`: a fallback full sync ran and already closed the run.
            Ok(None) => Ok(DeltaSyncResult::default()),
            Ok(Some(result)) => {
                tracing::info!(
                    target: "sync",
                    artists_added = result.artists_added,
                    albums_added = result.albums_added,
                    "Delta sync complete"
                );
                let mut done = SyncProgressEvent::complete(format!(
                    "Delta sync complete: +{} artists, +{} albums, +{} tracks",
                    result.artists_added, result.albums_added, result.tracks_synced
                ));
                done.stamp(run_started);
                on_progress(done);
                Ok(result)
            }
            Err(err) => {
                let (completed, total) = last_counts.lock().map(|c| *c).unwrap_or((0, 0));
                if !terminal_emitted.load(Ordering::SeqCst) {
                    let mut failed = SyncProgressEvent::error(err.to_string(), completed, total);
                    failed.stamp(run_started);
                    on_progress(failed);
                }
                Err(err)
            }
        }
    }

    /// Baseline timestamp of the last successful delta, if any.
    fn last_sync_ts(&self, conn: &Mutex<Connection>) -> AppResult<Option<i64>> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        Ok(conn
            .query_row(
                "SELECT value FROM sync_state WHERE server_id = ?1 AND key = 'last_sync_ts'",
                [&sid],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|v| v.parse::<i64>().ok()))
    }

    /// Selected library for this server (`sync_state` key `music_folder_id`),
    /// if one is chosen — `None` means "all libraries" (the Subsonic default).
    fn music_folder(&self, conn: &Mutex<Connection>) -> AppResult<Option<i32>> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        Ok(conn
            .query_row(
                "SELECT value FROM sync_state WHERE server_id = ?1 AND key = 'music_folder_id'",
                [&sid],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok()))
    }

    /// The delta work itself: fetch the changed index, upsert artists/albums,
    /// fetch tracks for **newly added** albums, reconcile favorites.
    ///
    /// Progress contract: `Artists 0/A` → (one write transaction) →
    /// `Artists A/A` → `Albums 0/B` → `Albums B/B` → `Tracks 0/N` … `Tracks N/N`.
    /// The album phase opens and closes in one beat because getIndexes hands us
    /// artists *and* albums in a single response, written atomically — the
    /// streaming phase of a delta is tracks, where the network cost lives.
    /// Streaming phase of a delta: `Tracks 0/N` … `Tracks N/N`.
    /// Returns `Ok(None)` when a fallback full sync took over (its terminal
    /// event already closed the run).
    async fn write_delta(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
        started_ts: i64,
    ) -> AppResult<Option<DeltaSyncResult>> {
        self.ensure_not_cancelled()?;
        let sid = self.sid();
        let last_sync = self.last_sync_ts(conn)?;

        let indexes = self
            .client
            .get_indexes(self.auth, last_sync, self.music_folder(conn)?)
            .await?;
        self.ensure_not_cancelled()?;

        // Up-front counts: getIndexes has no server-side total either, but the
        // index we just received does — so this phase never starts 0 of 0.
        let artist_total: u32 = indexes
            .index
            .iter()
            .map(|index| index.artist.len() as u32)
            .sum();
        let album_total: u32 = indexes
            .index
            .iter()
            .flat_map(|index| &index.artist)
            .map(|artist| artist.album.len() as u32)
            .sum();
        on_progress(SyncProgressEvent::new(
            SyncPhase::Artists,
            0,
            artist_total,
            LABEL_ARTISTS,
        ));

        let mut result = DeltaSyncResult::default();

        {
            let mut guard = lock_conn(conn)?;
            let tx = guard.transaction()?;
            // One read of each id set, not one point query per row: the
            // counters only need "was this id already local?" (the upsert
            // writes either way). A 2,000-album delta is two queries, not 4,000.
            let existing_artists: HashSet<String> = {
                let mut stmt = tx.prepare("SELECT id FROM artists WHERE server_id = ?1")?;
                let rows = stmt
                    .query_map(rusqlite::params![sid], |row| row.get::<_, String>(0))?
                    .collect::<Result<_, _>>()?;
                rows
            };
            let existing_albums: HashSet<String> = {
                let mut stmt = tx.prepare("SELECT id FROM albums WHERE server_id = ?1")?;
                let rows = stmt
                    .query_map(rusqlite::params![sid], |row| row.get::<_, String>(0))?
                    .collect::<Result<_, _>>()?;
                rows
            };
            {
                let mut artist_stmt = tx.prepare(
                    "INSERT INTO artists (server_id, id, name, album_count, cover_art)
                     VALUES (?1, ?2, ?3, ?4, NULL)
                     ON CONFLICT(server_id, id) DO UPDATE SET name = excluded.name, album_count = excluded.album_count, cover_art = COALESCE(excluded.cover_art, artists.cover_art)",
                )?;
                let mut album_stmt = tx.prepare(
                    "INSERT INTO albums (server_id, id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred)
                     VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, ?8, NULL, NULL, ?9)
                     ON CONFLICT(server_id, id) DO UPDATE SET
                        name = excluded.name,
                        artist = excluded.artist,
                        artist_id = excluded.artist_id,
                        duration = COALESCE(excluded.duration, albums.duration),
                        created = COALESCE(excluded.created, albums.created),
                        cover_art = COALESCE(excluded.cover_art, albums.cover_art)",
                )?;

                for index in &indexes.index {
                    for artist in &index.artist {
                        if existing_artists.contains(&artist.id) {
                            result.artists_updated += 1;
                        } else {
                            result.artists_added += 1;
                        }

                        artist_stmt.execute(rusqlite::params![
                            sid,
                            artist.id,
                            artist.name,
                            artist.albumCount
                        ])?;

                        for album in &artist.album {
                            if existing_albums.contains(&album.id) {
                                result.albums_updated += 1;
                            } else {
                                result.albums_added += 1;
                            }

                            album_stmt.execute(rusqlite::params![
                                sid,
                                album.id,
                                album.title,
                                album.artist.as_deref().unwrap_or(""),
                                artist.id,
                                album.duration,
                                album.created_at,
                                album.cover_art,
                                album.starred
                            ])?;
                        }
                    }
                }
            }
            tx.commit()?;
        } // guard dropped here

        on_progress(SyncProgressEvent::new(
            SyncPhase::Artists,
            artist_total,
            artist_total,
            LABEL_ARTISTS,
        ));
        on_progress(SyncProgressEvent::new(
            SyncPhase::Albums,
            0,
            album_total,
            LABEL_ALBUMS,
        ));
        on_progress(SyncProgressEvent::new(
            SyncPhase::Albums,
            album_total,
            album_total,
            LABEL_ALBUMS,
        ));

        // Albums whose local tracks are missing — the shared candidate query
        // (see `track_candidates`): everything this run just inserted (delta
        // writes NULL song_count until details land), plus anything an
        // earlier run left behind — a fetch that failed after retries, or a
        // run that died mid-phase. Selecting on the missing data is what
        // makes an interrupted delta resumable by the next one; a genuinely
        // empty album (`song_count = 0`) is excluded on purpose.
        let candidates = self.track_candidates(conn)?;

        // Candidates get their details fetched with the same batched,
        // bounded-concurrency helper the full sync uses.
        if !candidates.is_empty() {
            self.ensure_not_cancelled()?;
            let total = candidates.len() as u32;
            let phase = self
                .fetch_and_write_tracks(conn, &candidates, on_progress)
                .await?;
            result.tracks_synced = phase.songs as i32;
            if !phase.failed_albums.is_empty() {
                tracing::warn!(
                    target: "sync",
                    count = phase.failed_albums.len(),
                    albums = %phase.failed_albums.join(","),
                    "some new albums' tracks could not be fetched; they will be retried next delta"
                );
            }
            on_progress(SyncProgressEvent::new(
                SyncPhase::Tracks,
                total,
                total,
                LABEL_TRACKS,
            ));
        }

        // Playlists are outside getIndexes, so a delta refreshes them itself
        // — otherwise "Sync" would silently stop updating playlists now that
        // the delta is the default run.
        self.ensure_not_cancelled()?;
        self.sync_playlists(conn, on_progress).await?;

        // Reconcile favorites from getStarred2 (non-fatal); keeps stars fresh without full resync.
        self.ensure_not_cancelled()?;
        self.sync_starred(conn, on_progress).await?;

        // Guard rail: a delta that leaves nothing to browse (first run with a
        // sparse index, or a server that answered with nothing) must not strand
        // the user — fall back to the full pipeline, which closes the run itself.
        if self.library_is_empty(conn)? {
            tracing::warn!(
                target: "sync",
                "delta sync left the library empty; falling back to a full sync"
            );
            self.sync_all(conn, on_progress).await?;
            return Ok(None);
        }

        // Baseline advances only now: every phase above succeeded, so the next
        // delta may safely skip what this run already covered. A failure (or a
        // cancel) before this line leaves the old baseline in place, and the
        // next run re-offers the same changes — idempotent upserts make the
        // replay harmless, and the trackless query above picks up whatever the
        // interrupted phase never wrote.
        self.store_baseline(conn, started_ts)?;

        Ok(Some(result))
    }

    /// Record this run as the delta baseline and reshuffle discover picks.
    /// Called only after the run's writes succeeded — a failed run must not
    /// advance the baseline, or the next delta would skip what it missed.
    fn store_baseline(&self, conn: &Mutex<Connection>, ts: i64) -> AppResult<()> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        conn.execute(
            "INSERT OR REPLACE INTO sync_state (server_id, key, value) VALUES (?1, 'last_sync_ts', ?2)",
            rusqlite::params![sid, ts.to_string()],
        )?;
        // Invalidate discover picks so next home load reshuffles
        conn.execute(
            "DELETE FROM sync_state WHERE server_id = ?1 AND key = 'discover_picks'",
            [&sid],
        )?;
        Ok(())
    }

    /// Record this run as the last reconciling **full** sync (slice 10) —
    /// the marker [`Self::full_sync_is_stale`] consults to schedule the
    /// delta path's periodic delegation. Written only on the success path
    /// of `sync_all`, right next to the delta baseline.
    fn store_last_full_sync(&self, conn: &Mutex<Connection>, ts: i64) -> AppResult<()> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        conn.execute(
            "INSERT OR REPLACE INTO sync_state (server_id, key, value) VALUES (?1, ?2, ?3)",
            rusqlite::params![sid, LAST_FULL_SYNC_KEY, ts.to_string()],
        )?;
        Ok(())
    }

    /// True when no reconciling full sync has run within
    /// [`FULL_RESYNC_AFTER_SECS`] — or ever (marker absent, i.e. an install
    /// predating this key whose deltas have never set-diffed deletions).
    fn full_sync_is_stale(&self, conn: &Mutex<Connection>) -> AppResult<bool> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        let last: Option<i64> = conn
            .query_row(
                "SELECT value FROM sync_state WHERE server_id = ?1 AND key = ?2",
                rusqlite::params![sid, LAST_FULL_SYNC_KEY],
                |row| row.get::<_, String>(0),
            )
            .ok()
            .and_then(|v| v.parse::<i64>().ok());
        Ok(match last {
            None => true,
            Some(ts) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                now.saturating_sub(ts) > FULL_RESYNC_AFTER_SECS
            }
        })
    }

    /// True when this server has no albums cached locally.
    fn library_is_empty(&self, conn: &Mutex<Connection>) -> AppResult<bool> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM albums WHERE server_id = ?1",
            [&sid],
            |row| row.get(0),
        )?;
        Ok(count == 0)
    }

    async fn sync_artists(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<()> {
        let artists = self
            .client
            .get_artists(self.auth, self.music_folder(conn)?)
            .await?;
        let total = artists.len() as u32;
        // First event of a full sync: the total is known the moment the
        // fetch returns, so a non-empty library never starts at 0 of 0.
        on_progress(SyncProgressEvent::new(
            SyncPhase::Artists,
            0,
            total,
            LABEL_ARTISTS,
        ));
        let sid = self.sid();
        let keep: Vec<String> = artists.iter().map(|a| a.id.clone()).collect();
        let mut conn = lock_conn(conn)?;
        let tx = conn.transaction()?;
        for a in &artists {
            // Upsert, not REPLACE: REPLACE deletes the old row first, and the
            // ON DELETE CASCADE on albums/tracks would wipe the whole cached
            // library the moment this phase runs — a fetch that later fails
            // would then leave nothing behind. Optional fields only overwrite
            // when the server actually sent them.
            tx.execute(
                "INSERT INTO artists (server_id, id, name, album_count, cover_art, artist_image_url, starred)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(server_id, id) DO UPDATE SET
                    name = excluded.name,
                    album_count = excluded.album_count,
                    cover_art = COALESCE(excluded.cover_art, artists.cover_art),
                    artist_image_url = COALESCE(excluded.artist_image_url, artists.artist_image_url),
                    starred = COALESCE(excluded.starred, artists.starred)",
                rusqlite::params![sid, a.id, a.name, a.album_count, a.cover_art, a.artist_image_url, a.starred],
            )?;
        }
        // Reconcile inside the phase's own transaction: `get_artists`
        // returned the complete set above, so anything missing no longer
        // exists server-side (slice 10). Same transaction = the phase
        // either both wrote and reconciled or neither ran — a later phase
        // failing can't strand a half-reconciled library.
        reconcile_set(&tx, &sid, "artists", "id", &keep)?;
        tx.commit()?;
        on_progress(SyncProgressEvent::new(
            SyncPhase::Artists,
            total,
            total,
            LABEL_ARTISTS,
        ));
        Ok(())
    }

    async fn sync_albums(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<()> {
        // getAlbumList pages without a server-side total, so the only
        // up-front total is the sum of per-artist album counts synced a
        // moment earlier. 0 = unknown (empty library or server omits
        // albumCount); the phase still closes on the exact count below.
        let estimated_total: u32 = {
            let conn = lock_conn(conn)?;
            conn.query_row(
                "SELECT COALESCE(SUM(album_count), 0) FROM artists WHERE server_id = ?1",
                [&self.sid()],
                |row| row.get::<_, i64>(0),
            )
            .ok()
            .and_then(|sum| u32::try_from(sum).ok())
            .unwrap_or(0)
        };
        on_progress(SyncProgressEvent::new(
            SyncPhase::Albums,
            0,
            estimated_total,
            LABEL_ALBUMS,
        ));
        let mut fetched: u32 = 0;
        let mut keep: Vec<String> = Vec::new();
        let mut offset = 0;
        let size = 500;
        let music_folder = self.music_folder(conn)?;

        loop {
            let albums = self
                .client
                .get_album_list(self.auth, "newest", offset, size, music_folder)
                .await?;

            if albums.is_empty() {
                break;
            }
            let count = albums.len();

            {
                let sid = self.sid();
                let mut conn = lock_conn(conn)?;
                let tx = conn.transaction()?;
                for a in &albums {
                    // Upsert, not REPLACE: REPLACE deletes the album row first,
                    // and the ON DELETE CASCADE on tracks would drop every
                    // cached track list the moment this phase runs — a
                    // `getAlbum` that later fails (even after retries) would
                    // then leave the album empty instead of keeping what it had.
                    tx.execute(
                        "INSERT INTO albums (server_id, id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred, rating)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                         ON CONFLICT(server_id, id) DO UPDATE SET
                            name = excluded.name,
                            artist = excluded.artist,
                            artist_id = excluded.artist_id,
                            song_count = COALESCE(excluded.song_count, albums.song_count),
                            duration = COALESCE(excluded.duration, albums.duration),
                            created = COALESCE(excluded.created, albums.created),
                            cover_art = COALESCE(excluded.cover_art, albums.cover_art),
                            year = COALESCE(excluded.year, albums.year),
                            genre = COALESCE(excluded.genre, albums.genre),
                            starred = COALESCE(excluded.starred, albums.starred),
                            rating = COALESCE(excluded.rating, albums.rating)",
                        rusqlite::params![
                            sid, a.id, a.name, a.artist, a.artist_id, a.song_count, a.duration,
                            a.created, a.cover_art, a.year, a.genre, a.starred,
                            a.user_rating.filter(|&r| r > 0)
                        ],
                    )?;
                }
                tx.commit()?;
            }

            keep.extend(albums.iter().map(|a| a.id.clone()));
            fetched = fetched.saturating_add(count as u32);
            // Never report more than the running count (the estimate can be
            // low); total 0 stays "unknown" rather than a fake 100%.
            let total = if estimated_total > 0 {
                estimated_total.max(fetched)
            } else {
                0
            };
            on_progress(SyncProgressEvent::new(
                SyncPhase::Albums,
                fetched,
                total,
                LABEL_ALBUMS,
            ));

            if count < size as usize {
                break;
            }
            offset += size;
        }
        // Reconcile the album set now that every page committed — a page
        // failure aborts above via `?`, so this only ever sees a complete
        // set (slice 10). Deleting an album cascades its tracks; an
        // unexpectedly empty fetch is refused by `reconcile_set`'s guard.
        {
            let sid = self.sid();
            let mut conn = lock_conn(conn)?;
            let tx = conn.transaction()?;
            reconcile_set(&tx, &sid, "albums", "id", &keep)?;
            tx.commit()?;
        }
        // Phase closes on the exact count, correcting any up-front estimate.
        on_progress(SyncProgressEvent::new(
            SyncPhase::Albums,
            fetched,
            fetched,
            LABEL_ALBUMS,
        ));
        Ok(())
    }

    /// Albums whose local track count disagrees with the server's — missing,
    /// extra, or both.
    ///
    /// Selecting on the *missing data* — rather than remembering ids from an
    /// interrupted run — is what makes a killed run resumable: every batch
    /// commits its albums atomically, so whatever never landed is exactly
    /// what this query still finds. `song_count IS NULL` covers albums a
    /// delta just inserted (details not yet fetched) and albums whose count
    /// the server never told us; `count <> song_count` covers partial
    /// libraries **and shrunk albums** (slice 10: a server-side deletion
    /// lowers the count, and the refetch is what lets `write_tracks`'s
    /// set-diff see the album and drop its now-stale local rows — the old
    /// `<` never looked at the extra side). A complete album and a
    /// genuinely empty one (`song_count = 0`, zero rows) are both skipped —
    /// so a fully synced library refetches nothing. Shared by full and
    /// delta sync.
    fn track_candidates(&self, conn: &Mutex<Connection>) -> AppResult<Vec<String>> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        let mut stmt = conn.prepare(
            "SELECT a.id FROM albums a
              WHERE a.server_id = ?1
                AND (a.song_count IS NULL
                     OR (SELECT COUNT(*) FROM tracks t
                          WHERE t.server_id = a.server_id AND t.album_id = a.id) <> a.song_count)
              ORDER BY a.id",
        )?;
        let rows = stmt.query_map([&sid], |row| row.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Fetch and store every album's missing track list.
    ///
    /// Candidates (see [`Self::track_candidates`]) are processed in batches
    /// of [`TRACK_WRITE_BATCH`]: each batch fetches [`ALBUM_FETCH_CONCURRENCY`]
    /// -wide with per-album retry/backoff, then commits in one lock + one
    /// transaction — so a killed run never leaves a half-written album, and
    /// the resume cursor rides the same transaction. Returns the sorted
    /// album ids that ultimately failed — non-fatal, they keep their cached
    /// tracks.
    async fn sync_tracks(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<Vec<String>> {
        let album_ids = self.track_candidates(conn)?;
        let phase = self
            .fetch_and_write_tracks(conn, &album_ids, on_progress)
            .await?;
        // Phase closes on the exact candidate count.
        let total = album_ids.len() as u32;
        on_progress(SyncProgressEvent::new(
            SyncPhase::Tracks,
            total,
            total,
            LABEL_TRACKS,
        ));
        Ok(phase.failed_albums)
    }

    /// Fetch + write track details for `ids`, batched by [`TRACK_WRITE_BATCH`].
    ///
    /// Per batch: fetch (ordered, [`ALBUM_FETCH_CONCURRENCY`]-wide) → flush
    /// the batch's successes in one transaction (which also advances
    /// [`TRACKS_RESUME_CURSOR_KEY`]) → check cancellation → pace with
    /// [`TRACK_WRITE_BATCH_FLOOR`]. A cancel flushes the successes fetched so
    /// far *before* aborting, so the next run's candidate query has the
    /// correct missing-data view either way. Progress counts every completed
    /// fetch (first, every [`TRACKS_PROGRESS_EVERY`], last), monotonic across
    /// batches.
    async fn fetch_and_write_tracks(
        &self,
        conn: &Mutex<Connection>,
        ids: &[String],
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<TracksPhase> {
        if let Some(cursor) = self.read_tracks_resume_cursor(conn) {
            tracing::info!(
                target: "sync",
                cursor,
                "resuming tracks phase from a previous run"
            );
        }
        let total = ids.len() as u32;
        on_progress(SyncProgressEvent::new(
            SyncPhase::Tracks,
            0,
            total,
            LABEL_TRACKS,
        ));

        // Serialises "increment counter + emit" so concurrent completions
        // can't report out-of-order counts to the UI.
        let emit_lock = Mutex::new(());
        let completed = AtomicU32::new(0);
        // Pre-borrowed so each per-album future captures Copy references
        // instead of trying to move the locals.
        let emit_lock = &emit_lock;
        let completed = &completed;

        let mut failed_albums: Vec<String> = Vec::new();
        let mut songs = 0u32;

        for (batch, chunk) in ids.chunks(TRACK_WRITE_BATCH).enumerate() {
            let outcomes: Vec<(String, AlbumFetchOutcome)> =
                stream::iter(chunk.iter().cloned().map(|album_id| async move {
                    let outcome = self.fetch_one_album(&album_id).await;
                    let _guard = emit_lock.lock();
                    let n = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n.is_multiple_of(TRACKS_PROGRESS_EVERY) || n == total {
                        on_progress(SyncProgressEvent::new(
                            SyncPhase::Tracks,
                            n,
                            total,
                            LABEL_TRACKS,
                        ));
                    }
                    (album_id, outcome)
                }))
                .buffered(ALBUM_FETCH_CONCURRENCY)
                .collect()
                .await;

            let mut successes: Vec<(String, crate::subsonic_client::AlbumDetail)> = Vec::new();
            let mut cancelled = false;
            for (album_id, outcome) in outcomes {
                match outcome {
                    AlbumFetchOutcome::Detail(detail) => {
                        songs += detail.song.len() as u32;
                        successes.push((album_id, detail));
                    }
                    AlbumFetchOutcome::Failed => failed_albums.push(album_id),
                    AlbumFetchOutcome::Cancelled => cancelled = true,
                }
            }

            // Flush this batch's successes first: a cancel must not throw
            // away work that already succeeded.
            self.write_tracks(conn, &successes)?;

            if cancelled {
                return Err(AppError::System(SYNC_CANCELLED.into()));
            }
            self.ensure_not_cancelled()?;
            let more_batches = (batch + 1) * TRACK_WRITE_BATCH < ids.len();
            if more_batches {
                tokio::time::sleep(TRACK_WRITE_BATCH_FLOOR).await;
            }
        }

        failed_albums.sort();
        // Phase complete: the next run starts without a stale resume point.
        self.clear_tracks_resume_cursor(conn)?;
        Ok(TracksPhase {
            songs,
            failed_albums,
        })
    }

    /// One album's fetch: cancellation check, then retry with exponential
    /// backoff on transient network errors.
    async fn fetch_one_album(&self, album_id: &str) -> AlbumFetchOutcome {
        let mut attempt = 0u32;
        loop {
            if self.cancelled() {
                return AlbumFetchOutcome::Cancelled;
            }
            match self.client.get_album(self.auth, album_id).await {
                Ok(detail) => return AlbumFetchOutcome::Detail(detail),
                Err(AppError::Network(msg)) if attempt + 1 < ALBUM_FETCH_ATTEMPTS => {
                    attempt += 1;
                    let backoff = ALBUM_FETCH_BACKOFF * 2u32.pow(attempt - 1);
                    tracing::warn!(
                        target: "sync",
                        album_id,
                        attempt,
                        error = %msg,
                        "getAlbum failed; retrying"
                    );
                    tokio::time::sleep(backoff).await;
                }
                Err(err) => {
                    tracing::warn!(
                        target: "sync",
                        album_id,
                        error = %err,
                        "getAlbum failed after retries; keeping cached tracks"
                    );
                    return AlbumFetchOutcome::Failed;
                }
            }
        }
    }

    /// The resume cursor left by an interrupted tracks phase, if any.
    fn read_tracks_resume_cursor(&self, conn: &Mutex<Connection>) -> Option<String> {
        let conn = lock_conn(conn).ok()?;
        conn.query_row(
            "SELECT value FROM sync_state WHERE server_id = ?1 AND key = ?2",
            rusqlite::params![self.sid(), TRACKS_RESUME_CURSOR_KEY],
            |row| row.get(0),
        )
        .ok()
    }

    fn clear_tracks_resume_cursor(&self, conn: &Mutex<Connection>) -> AppResult<()> {
        let sid = self.sid();
        let conn = lock_conn(conn)?;
        conn.execute(
            "DELETE FROM sync_state WHERE server_id = ?1 AND key = ?2",
            rusqlite::params![sid, TRACKS_RESUME_CURSOR_KEY],
        )?;
        Ok(())
    }

    /// Single lock + single transaction for every track row of this run, plus
    /// the album-level metadata only `getAlbum` carries (year/genre/songCount).
    ///
    /// The album update is COALESCE-guarded: a server that omits a field never
    /// blanks a value an earlier sync already knew, and `starred` is left
    /// alone — `getStarred2` owns it. `song_count` falls back to the rows we
    /// actually saw, so it is NULL only when the detail genuinely carried no
    /// songs: that NULL is what marks an album as "still awaiting its tracks"
    /// and makes an interrupted run resumable by the next delta.
    fn write_tracks(
        &self,
        conn: &Mutex<Connection>,
        albums: &[(String, crate::subsonic_client::AlbumDetail)],
    ) -> AppResult<()> {
        if albums.is_empty() {
            return Ok(());
        }
        let sid = self.sid();
        let mut conn = lock_conn(conn)?;
        let tx = conn.transaction()?;
        {
            // Upsert, not REPLACE: REPLACE deletes the track row first, and the
            // ON DELETE CASCADE on playlist_tracks would silently drop this
            // track from every local playlist each time it is re-synced.
            let mut stmt = tx.prepare(
                "INSERT INTO tracks (server_id, id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)
                 ON CONFLICT(server_id, id) DO UPDATE SET
                    title = excluded.title,
                    album = excluded.album,
                    artist = excluded.artist,
                    track = excluded.track,
                    year = excluded.year,
                    genre = excluded.genre,
                    cover_art = COALESCE(excluded.cover_art, tracks.cover_art),
                    size = excluded.size,
                    duration = excluded.duration,
                    bit_rate = excluded.bit_rate,
                    path = excluded.path,
                    album_id = excluded.album_id,
                    artist_id = excluded.artist_id,
                    starred = COALESCE(excluded.starred, tracks.starred),
                    track_gain = excluded.track_gain,
                    album_gain = excluded.album_gain,
                    track_peak = excluded.track_peak,
                    album_peak = excluded.album_peak,
                    rating = COALESCE(excluded.rating, tracks.rating),
                    bit_depth = COALESCE(excluded.bit_depth, tracks.bit_depth),
                    sampling_rate = COALESCE(excluded.sampling_rate, tracks.sampling_rate),
                    channel_count = COALESCE(excluded.channel_count, tracks.channel_count),
                    suffix = COALESCE(excluded.suffix, tracks.suffix)",
            )?;
            let mut album_stmt = tx.prepare(
                "UPDATE albums SET
                     song_count = COALESCE(?2, song_count),
                     duration   = COALESCE(?3, duration),
                     year       = COALESCE(?4, year),
                     genre      = COALESCE(?5, genre),
                     created    = COALESCE(?6, created)
                 WHERE server_id = ?1 AND id = ?7",
            )?;

            for (album_id, detail) in albums {
                for song in &detail.song {
                    let rg = song.replay_gain.as_ref();
                    stmt.execute(rusqlite::params![
                        sid,
                        song.id,
                        song.title,
                        song.album,
                        song.artist,
                        song.track,
                        song.year,
                        song.genre,
                        song.cover_art,
                        song.size,
                        song.duration,
                        song.bit_rate,
                        song.path,
                        song.album_id,
                        song.artist_id,
                        song.starred,
                        rg.and_then(|g| g.track_gain),
                        rg.and_then(|g| g.album_gain),
                        rg.and_then(|g| g.track_peak),
                        rg.and_then(|g| g.album_peak),
                        song.user_rating.filter(|&r| r > 0),
                        song.bit_depth,
                        song.sampling_rate,
                        song.channel_count,
                        song.suffix
                    ])?;
                }
                album_stmt.execute(rusqlite::params![
                    sid,
                    detail.song_count.or(Some(detail.song.len() as i32)),
                    detail.duration,
                    detail.year,
                    detail.genre,
                    detail.created,
                    album_id
                ])?;
                // Set-diff (slice 10): `detail.song` is getAlbum's complete
                // song list, and reaching write_tracks means the fetch
                // SUCCEEDED — so a local track THIS album (album_id
                // predicate — the scope is what keeps sibling albums in the
                // same batch safe) no longer reports is a server-side
                // deletion (shrunk album; an emptied one has `keep` = []
                // and loses all of its local rows). An album whose fetch
                // failed never gets here, so its cache is deliberately kept.
                let keep: Vec<&str> = detail.song.iter().map(|s| s.id.as_str()).collect();
                let keep_json = serde_json::to_string(&keep).map_err(|e| {
                    AppError::System(format!("album track id set not serializable: {e}"))
                })?;
                tx.execute(
                    "DELETE FROM tracks WHERE server_id = ?1 AND album_id = ?2
                       AND id NOT IN (SELECT value FROM json_each(?3))",
                    rusqlite::params![sid, album_id, keep_json],
                )?;
            }

            // Resume cursor rides this batch's transaction: if the process
            // dies mid-run, whatever this tx committed is visible together
            // with where it stopped. (Informational — the candidate query,
            // not the cursor, decides what a resume fetches.)
            if let Some((last_album_id, _)) = albums.last() {
                tx.execute(
                    "INSERT INTO sync_state (server_id, key, value) VALUES (?1, ?2, ?3)
                     ON CONFLICT(server_id, key) DO UPDATE SET value = excluded.value",
                    rusqlite::params![sid, TRACKS_RESUME_CURSOR_KEY, last_album_id],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    async fn sync_playlists(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<()> {
        let playlists = self.client.get_playlists(self.auth).await?;
        // Complete set for the set-diff below — includes playlists whose
        // per-playlist fetch fails further down (they still exist
        // server-side, so their cached rows must survive that failure).
        let keep: Vec<String> = playlists
            .iter()
            .filter(|p| !p.id.is_empty())
            .map(|p| p.id.clone())
            .collect();
        let total = playlists.iter().filter(|p| !p.id.is_empty()).count() as u32;
        on_progress(SyncProgressEvent::new(
            SyncPhase::Finalizing,
            0,
            total,
            LABEL_PLAYLISTS,
        ));

        // Fetch all playlist entries first (HTTP, no lock held)
        let mut playlist_data: Vec<(
            usize,
            &crate::subsonic_client::Playlist,
            Vec<crate::subsonic_client::AlbumSong>,
        )> = Vec::new();
        let mut processed = 0u32;
        for (i, pl) in playlists.iter().enumerate() {
            if pl.id.is_empty() {
                continue;
            }
            let entries = match self.client.get_playlist(self.auth, &pl.id).await {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(target: "sync", playlist_id = %pl.id, error = %e, "getPlaylist failed");
                    continue;
                }
            };
            processed += 1;
            playlist_data.push((i, pl, entries));
            on_progress(SyncProgressEvent::new(
                SyncPhase::Finalizing,
                processed,
                total,
                LABEL_PLAYLISTS,
            ));
        }

        // Single lock acquisition for all DB operations
        let sid = self.sid();
        let mut conn = lock_conn(conn)?;
        let tx = conn.transaction()?;
        {
            let mut playlist_stmt = tx.prepare(
                "INSERT OR REPLACE INTO playlists (server_id, id, name, comment, owner, song_count, duration, created, cover_art, smart)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;

            for (_i, pl, entries) in &playlist_data {
                playlist_stmt.execute(rusqlite::params![
                    sid,
                    pl.id,
                    pl.name,
                    pl.comment,
                    pl.owner,
                    pl.song_count,
                    pl.duration,
                    pl.created,
                    pl.cover_art,
                    pl.is_smart()
                ])?;

                // Shared with the smart-playlist refresh path (ticket 36) so
                // the track column list and rating handling can't drift.
                crate::queries::replace_playlist_snapshot(&tx, &sid, &pl.id, entries)?;
                // Ticket 09: the server-observed baseline queued mutations
                // attach as `baseTrackIds`. Never sourced from playlist_tracks.
                let ids: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
                crate::queries::replace_server_snapshot(&tx, &sid, &pl.id, &ids)?;
            }

            // Playlist set-diff (slice 10): getPlaylists is a complete list
            // on every run — delta included — so a playlist the server no
            // longer reports is deleted right here and the everyday "Sync"
            // learns playlist deletions too. Entries first: playlist_tracks
            // has no FK to playlists. Deliberately NOT empty-guarded like
            // artists/albums — playlist rows are 100% server-owned (no
            // local-only state rides them), so mirroring an empty set is
            // correct and self-heals on the next sync if the empty
            // response was a glitch.
            delete_missing(&tx, &sid, "playlist_snapshots", "playlist_id", &keep)?;
            delete_missing(&tx, &sid, "playlist_tracks", "playlist_id", &keep)?;
            delete_missing(&tx, &sid, "playlists", "id", &keep)?;
        }
        tx.commit()?;
        // Failed per-playlist fetches above are non-fatal (skipped); the
        // phase itself is finished either way.
        on_progress(SyncProgressEvent::new(
            SyncPhase::Finalizing,
            total,
            total,
            LABEL_PLAYLISTS,
        ));
        Ok(())
    }

    /// Reconcile starred flags from getStarred2 after library sync.
    /// Failure is non-fatal: local stars stay as last known state.
    /// Public so `refresh_starred` can run without a full library sync.
    pub async fn sync_starred(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
    ) -> AppResult<()> {
        // One reconcile step: 0/1 while fetching, 1/1 when the step concludes
        // — a getStarred2 failure is non-fatal but still ends the step.
        on_progress(SyncProgressEvent::new(
            SyncPhase::Finalizing,
            0,
            1,
            LABEL_FAVORITES,
        ));
        let starred = match self.client.get_starred2(self.auth).await {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(target: "sync", error = %e, "getStarred2 failed; keeping local starred flags");
                on_progress(SyncProgressEvent::new(
                    SyncPhase::Finalizing,
                    1,
                    1,
                    LABEL_FAVORITES,
                ));
                return Ok(());
            }
        };

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            .to_string();

        let sid = self.sid();
        let mut conn = lock_conn(conn)?;
        let tx = conn.transaction()?;
        // Clear then set: getStarred2 is the source of truth for favorites.
        // Scoped to this server — other servers' stars must survive.
        tx.execute(
            "UPDATE artists SET starred = NULL WHERE server_id = ?1",
            [&sid],
        )?;
        tx.execute(
            "UPDATE albums SET starred = NULL WHERE server_id = ?1",
            [&sid],
        )?;
        tx.execute(
            "UPDATE tracks SET starred = NULL WHERE server_id = ?1",
            [&sid],
        )?;
        for a in &starred.artist {
            let ts = a.starred.clone().unwrap_or_else(|| now.clone());
            tx.execute(
                "UPDATE artists SET starred = ?1 WHERE server_id = ?2 AND id = ?3",
                rusqlite::params![ts, sid, a.id],
            )?;
        }
        for a in &starred.album {
            let ts = a.starred.clone().unwrap_or_else(|| now.clone());
            tx.execute(
                "UPDATE albums SET starred = ?1 WHERE server_id = ?2 AND id = ?3",
                rusqlite::params![ts, sid, a.id],
            )?;
        }
        for s in &starred.song {
            let ts = s.starred.clone().unwrap_or_else(|| now.clone());
            tx.execute(
                "UPDATE tracks SET starred = ?1 WHERE server_id = ?2 AND id = ?3",
                rusqlite::params![ts, sid, s.id],
            )?;
        }
        tx.commit()?;
        on_progress(SyncProgressEvent::new(
            SyncPhase::Finalizing,
            1,
            1,
            LABEL_FAVORITES,
        ));
        Ok(())
    }
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct DeltaSyncResult {
    pub artists_added: i32,
    pub artists_updated: i32,
    pub albums_added: i32,
    pub albums_updated: i32,
    /// Tracks fetched for albums this run introduced (0 for a run with no
    /// new albums — delta never re-downloads existing albums' tracks).
    #[serde(default)]
    pub tracks_synced: i32,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::subsonic_client::{Album, AlbumDetail, AlbumSong, Artist, Playlist};
    use crate::test_helpers::shared::{in_memory_db, test_auth};
    use crate::test_helpers::sync_mocks::SyncMockApi;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    /// Seed a delta baseline for the test server, so `delta_sync` takes the
    /// incremental path. Without one it (correctly) bootstraps into a full
    /// sync, which is a different code path than these tests target.
    fn seed_baseline(conn: &Mutex<Connection>) {
        let sid = test_auth().server_id();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'last_sync_ts', '1700000000')",
                rusqlite::params![sid],
            )
            .unwrap();
        // Far future = "a reconciling full sync just ran", so slice 10's
        // staleness guard in `delta_sync` stays out of the way here; tests
        // that want the delegation set this key old or remove it.
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'last_full_sync_ts', '4102444800')",
                rusqlite::params![sid],
            )
            .unwrap();
    }

    #[tokio::test]
    async fn sync_artists_inserts_into_db() {
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(9),
                cover_art: Some("ar-1".into()),
                artist_image_url: None,
                starred: None,
            }],
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        engine
            .sync_all(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        let conn = conn.lock().unwrap();
        let count: i32 = conn
            .query_row("SELECT COUNT(*) FROM artists", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let name: String = conn
            .query_row("SELECT name FROM artists WHERE id = 'ar-1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(name, "Radiohead");
    }

    #[tokio::test]
    async fn sync_albums_inserts_into_db() {
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(9),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(12),
                duration: Some(3200),
                created: Some("2024-01-01".into()),
                cover_art: Some("al-1".into()),
                year: Some(1997),
                genre: Some("Alternative Rock".into()),
                starred: None,
                user_rating: None,
            }],
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        engine
            .sync_all(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        let conn = conn.lock().unwrap();
        let count: i32 = conn
            .query_row("SELECT COUNT(*) FROM albums", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let name: String = conn
            .query_row("SELECT name FROM albums WHERE id = 'al-1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(name, "OK Computer");
    }

    #[tokio::test]
    async fn sync_tracks_inserts_songs() {
        let mut album_details = HashMap::new();
        album_details.insert(
            "al-1".into(),
            AlbumDetail {
                song: vec![AlbumSong {
                    id: "tr-1".into(),
                    title: "Paranoid Android".into(),
                    album: Some("OK Computer".into()),
                    artist: Some("Radiohead".into()),
                    track: Some(2),
                    year: Some(1997),
                    genre: None,
                    cover_art: None,
                    size: None,
                    duration: Some(382),
                    bit_rate: None,
                    path: None,
                    album_id: Some("al-1".into()),
                    artist_id: Some("ar-1".into()),
                    starred: None,
                    replay_gain: None,
                    user_rating: None,
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(9),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(12),
                duration: Some(3200),
                created: None,
                cover_art: None,
                year: Some(1997),
                genre: None,
                starred: None,
                user_rating: None,
            }],
            album_details,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        let count: i32 = conn
            .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let title: String = conn
            .query_row("SELECT title FROM tracks WHERE id = 'tr-1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "Paranoid Android");
    }

    #[tokio::test]
    async fn sync_playlists_inserts_playlist_and_tracks() {
        let mut playlist_entries = HashMap::new();
        playlist_entries.insert(
            "pl-1".into(),
            vec![AlbumSong {
                id: "tr-1".into(),
                title: "Song A".into(),
                album: None,
                artist: None,
                track: None,
                year: None,
                genre: None,
                cover_art: None,
                size: None,
                duration: Some(180),
                bit_rate: None,
                path: None,
                album_id: None,
                artist_id: None,
                starred: None,
                replay_gain: None,
                user_rating: None,
                ..Default::default()
            }],
        );
        let mock = SyncMockApi {
            playlists: vec![Playlist {
                id: "pl-1".into(),
                name: "Favorites".into(),
                comment: None,
                owner: None,
                song_count: Some(1),
                duration: None,
                created: None,
                cover_art: None,
                readonly: None,
                valid_until: None,
            }],
            playlist_entries,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        let pl_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM playlists", [], |row| row.get(0))
            .unwrap();
        assert_eq!(pl_count, 1);
        let pt_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(pt_count, 1);
        // Ticket 09: the server order is persisted as the conflict baseline.
        assert_eq!(
            crate::queries::get_server_snapshot(&conn, &auth.server_id(), "pl-1").unwrap(),
            Some(vec!["tr-1".to_string()])
        );
    }

    /// Ticket 09: a failed per-playlist fetch keeps the previous baseline
    /// rather than replacing it with an empty (and therefore absent) one.
    #[tokio::test]
    async fn sync_playlists_keeps_snapshot_when_fetch_fails() {
        let conn = in_memory_db();
        let auth = test_auth();
        let sid = auth.server_id();
        {
            let c = conn.lock().unwrap();
            crate::queries::replace_server_snapshot(&c, &sid, "pl-1", &["old".into()]).unwrap();
        }
        let mock = SyncMockApi {
            playlists: vec![Playlist {
                id: "pl-1".into(),
                name: "Favorites".into(),
                comment: None,
                owner: None,
                song_count: Some(1),
                duration: None,
                created: None,
                cover_art: None,
                readonly: None,
                valid_until: None,
            }],
            fail_get_playlist: true,
            ..SyncMockApi::empty()
        };
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        assert_eq!(
            crate::queries::get_server_snapshot(&conn, &sid, "pl-1").unwrap(),
            Some(vec!["old".to_string()])
        );
    }

    /// Ticket 36: the smart flag round-trips from the server's OpenSubsonic
    /// signals through sync; readonly WITHOUT validUntil (shared playlist)
    /// stays a regular playlist.
    #[tokio::test]
    async fn sync_playlists_persists_smart_flag() {
        let mock = SyncMockApi {
            playlists: vec![
                Playlist {
                    id: "pl-smart".into(),
                    name: "Smart Mix".into(),
                    comment: None,
                    owner: Some("admin".into()),
                    song_count: Some(0),
                    duration: None,
                    created: None,
                    cover_art: None,
                    readonly: Some(true),
                    valid_until: Some("2026-01-01T00:00:00Z".into()),
                },
                Playlist {
                    id: "pl-shared".into(),
                    name: "Shared Mix".into(),
                    comment: None,
                    owner: Some("other".into()),
                    song_count: Some(0),
                    duration: None,
                    created: None,
                    cover_art: None,
                    readonly: Some(true),
                    valid_until: None,
                },
            ],
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        for (id, expected) in [("pl-smart", 1i64), ("pl-shared", 0i64)] {
            let smart: i64 = conn
                .query_row(
                    "SELECT smart FROM playlists WHERE id = ?1",
                    rusqlite::params![id],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(smart, expected, "smart flag for {id}");
        }
    }

    /// Ticket 38: the stored library selection rides every folder-scoped
    /// fetch of a delta sync as `musicFolderId`.
    #[tokio::test]
    async fn delta_sync_forwards_stored_music_folder_to_get_indexes() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'music_folder_id', '3')",
                rusqlite::params![test_auth().server_id()],
            )
            .unwrap();
        }
        let mock = SyncMockApi::empty();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        engine.delta_sync(&conn, &|_| {}).await.unwrap();
        assert_eq!(
            *mock.last_music_folder_id.lock().unwrap(),
            Some(Some(3)),
            "the stored music_folder_id must be forwarded as musicFolderId"
        );
    }

    /// Ticket 35 read-back: a server that omits `userRating` must NOT clear
    /// a locally set rating (COALESCE keeps the local column), while a server
    /// rating still wins when present.
    #[tokio::test]
    async fn sync_reconciles_ratings_without_clobbering_local() {
        let song = |id: &str, title: &str, user_rating: Option<i32>| AlbumSong {
            id: id.into(),
            title: title.into(),
            album: Some("OK Computer".into()),
            artist: Some("Radiohead".into()),
            track: Some(1),
            year: Some(1997),
            genre: None,
            cover_art: None,
            size: None,
            duration: Some(200),
            bit_rate: None,
            path: None,
            album_id: Some("al-1".into()),
            artist_id: Some("ar-1".into()),
            starred: None,
            replay_gain: None,
            user_rating,
            ..Default::default()
        };
        let mut album_details = HashMap::new();
        album_details.insert(
            "al-1".into(),
            AlbumDetail {
                // Server says nothing about tr-nor, rates tr-srv 5.
                song: vec![
                    song("tr-nor", "No Rating", None),
                    song("tr-srv", "Rated", Some(5)),
                    song("tr-third", "Third", None),
                ],
                ..Default::default()
            },
        );
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(1),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                // 3 server songs vs 2 local rows → the album is a track
                // candidate (the resumable-failure case), so the tracks
                // phase refetches it and the rating COALESCEs run.
                song_count: Some(3),
                duration: Some(3200),
                created: None,
                cover_art: None,
                year: Some(1997),
                genre: None,
                starred: None,
                user_rating: None, // server knows nothing about the album rating
            }],
            album_details,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute_batch(
                "INSERT INTO artists (server_id, id, name) VALUES ('http://localhost:4533::test', 'ar-1', 'Radiohead');
                 INSERT INTO albums (server_id, id, name, artist, artist_id, rating)
                   VALUES ('http://localhost:4533::test', 'al-1', 'OK Computer', 'Radiohead', 'ar-1', 3);
                 INSERT INTO tracks (server_id, id, title, duration, album_id, artist_id, rating)
                   VALUES ('http://localhost:4533::test', 'tr-nor', 'No Rating', 200, 'al-1', 'ar-1', 4),
                          ('http://localhost:4533::test', 'tr-srv', 'Rated', 200, 'al-1', 'ar-1', 1);",
            )
            .unwrap();
        }
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        let rating_of = |table: &str, id: &str| -> Option<i32> {
            conn.query_row(
                &format!("SELECT rating FROM {table} WHERE id = ?1"),
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(
            rating_of("tracks", "tr-nor"),
            Some(4),
            "server omission must not clear the local rating"
        );
        assert_eq!(rating_of("tracks", "tr-srv"), Some(5), "server rating wins");
        assert_eq!(
            rating_of("albums", "al-1"),
            Some(3),
            "server album omission must not clear the local rating"
        );
    }

    #[tokio::test]
    async fn sync_all_emits_progress() {
        let album_details = HashMap::from([
            (
                "al-1".into(),
                AlbumDetail {
                    song: vec![AlbumSong {
                        id: "tr-1".into(),
                        title: "Paranoid Android".into(),
                        album: Some("OK Computer".into()),
                        artist: Some("Radiohead".into()),
                        track: Some(2),
                        year: Some(1997),
                        genre: None,
                        cover_art: None,
                        size: None,
                        duration: Some(382),
                        bit_rate: None,
                        path: None,
                        album_id: Some("al-1".into()),
                        artist_id: Some("ar-1".into()),
                        starred: None,
                        replay_gain: None,
                        user_rating: None,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ),
            (
                "al-2".into(),
                AlbumDetail {
                    song: vec![],
                    ..Default::default()
                },
            ),
        ]);
        let mock = SyncMockApi {
            artists: vec![
                Artist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    album_count: Some(1),
                    cover_art: None,
                    artist_image_url: None,
                    starred: None,
                },
                Artist {
                    id: "ar-2".into(),
                    name: "Björk".into(),
                    album_count: Some(1),
                    cover_art: None,
                    artist_image_url: None,
                    starred: None,
                },
            ],
            albums: vec![
                Album {
                    id: "al-1".into(),
                    name: "OK Computer".into(),
                    artist: "Radiohead".into(),
                    artist_id: "ar-1".into(),
                    song_count: Some(1),
                    duration: Some(3200),
                    created: Some("2024-01-01".into()),
                    cover_art: Some("al-1".into()),
                    year: Some(1997),
                    genre: Some("Alternative Rock".into()),
                    starred: None,
                    user_rating: None,
                },
                Album {
                    id: "al-2".into(),
                    name: "Homogenic".into(),
                    artist: "Björk".into(),
                    artist_id: "ar-2".into(),
                    song_count: Some(1),
                    duration: Some(2400),
                    created: Some("2024-01-02".into()),
                    cover_art: Some("al-2".into()),
                    year: Some(1997),
                    genre: None,
                    starred: None,
                    user_rating: None,
                },
            ],
            album_details,
            playlists: vec![Playlist {
                id: "pl-1".into(),
                name: "Favorites".into(),
                comment: None,
                owner: None,
                song_count: Some(0),
                duration: None,
                created: None,
                cover_art: None,
                readonly: None,
                valid_until: None,
            }],
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        engine
            .sync_all(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await
            .unwrap();

        let p = progress.lock().unwrap();

        // Every phase still reports a human-readable label.
        for label in [
            "Artists",
            "Albums",
            "Tracks",
            "Playlists",
            "Favorites",
            "Complete",
        ] {
            assert!(
                p.iter()
                    .any(|e| e.message.as_deref().is_some_and(|m| m.contains(label))),
                "no progress event carried the {label:?} label"
            );
        }

        // Numeric contract: counts are per-phase and never inverted.
        assert!(
            p.iter().all(|e| e.completed <= e.total),
            "completed must never exceed total"
        );

        // Evidence for the report: one stamped mid-phase payload, as the
        // frontend receives it.
        if let Some(example) = p
            .iter()
            .find(|e| e.phase == SyncPhase::Tracks && e.completed > 0 && e.completed < e.total)
        {
            eprintln!(
                "progress payload example: {}",
                serde_json::to_string(example).unwrap()
            );
            assert!(
                serde_json::to_value(example)
                    .unwrap()
                    .get("elapsed_ms")
                    .is_some(),
                "wrapper-emitted events must carry elapsed_ms"
            );
        }

        // Starts with a nonzero total when work exists.
        let first = p.first().unwrap();
        assert_eq!(first.phase, SyncPhase::Artists);
        assert_eq!(first.completed, 0);
        assert_eq!(first.total, 2);

        // Phase totals are meaningful for that phase: tracks count albums,
        // not a leftover artist total, and the count advances.
        let tracks: Vec<&SyncProgressEvent> =
            p.iter().filter(|e| e.phase == SyncPhase::Tracks).collect();
        assert!(
            tracks.iter().any(|e| e.completed == 0 && e.total == 2),
            "tracks phase must start 0 of <album count>"
        );
        assert!(tracks.iter().any(|e| e.completed == 1));
        let last_track = tracks.last().unwrap();
        assert_eq!(last_track.completed, last_track.total);

        // Always terminates on the complete event.
        let last = p.last().unwrap();
        assert_eq!(last.phase, SyncPhase::Complete);
        assert_eq!((last.completed, last.total), (1, 1));
    }

    #[tokio::test]
    async fn sync_all_empty_library_reports_zero_core_totals_then_completes() {
        let mock = SyncMockApi::empty();
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        engine
            .sync_all(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await
            .unwrap();

        let p = progress.lock().unwrap();
        for phase in [SyncPhase::Artists, SyncPhase::Albums, SyncPhase::Tracks] {
            assert!(
                p.iter()
                    .filter(|e| e.phase == phase)
                    .all(|e| e.completed == 0 && e.total == 0),
                "empty library must not invent counts for {phase:?}"
            );
        }
        assert!(p.iter().all(|e| e.completed <= e.total));
        let last = p.last().unwrap();
        assert_eq!(last.phase, SyncPhase::Complete);
        assert_eq!((last.completed, last.total), (1, 1));
    }

    #[tokio::test]
    async fn sync_all_error_emits_error_event_with_last_counts() {
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(1),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        // Force a mid-phase failure: the artist write hits a missing table.
        conn.lock()
            .unwrap()
            .execute_batch("DROP TABLE artists")
            .unwrap();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        let result = engine
            .sync_all(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await;
        assert!(
            result.is_err(),
            "sync must surface the failure to the caller"
        );

        let p = progress.lock().unwrap();
        let last = p.last().unwrap();
        assert_eq!(last.phase, SyncPhase::Error);
        assert!(
            last.message
                .as_deref()
                .is_some_and(|m| m.contains("Database error")),
            "error event must carry the failure"
        );
        // Counts are the last progress reported: artists phase had 1 total.
        assert_eq!((last.completed, last.total), (0, 1));
        assert!(
            !p.iter().any(|e| e.phase == SyncPhase::Complete),
            "failed sync must not report completion"
        );
    }

    /// Locks the wire shape consumed by `SyncProgressEvent` in
    /// `src/lib/services/sync.ts` (phase 1 contract — rename/reshape both).
    #[test]
    fn sync_progress_event_serializes_to_the_contract_shape() {
        let event = SyncProgressEvent::new(SyncPhase::Tracks, 12, 300, LABEL_TRACKS);
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["phase"], "tracks");
        assert_eq!(json["completed"].as_u64(), Some(12));
        assert_eq!(json["total"].as_u64(), Some(300));
        assert_eq!(json["message"], "Syncing Tracks...");

        let complete = serde_json::to_value(SyncProgressEvent::complete("Sync Complete")).unwrap();
        assert_eq!(complete["phase"], "complete");
        assert_eq!(complete["completed"].as_u64(), Some(1));
        assert_eq!(complete["total"].as_u64(), Some(1));

        let error = serde_json::to_value(SyncProgressEvent::error("boom", 3, 10)).unwrap();
        assert_eq!(error["phase"], "error");
        assert_eq!(error["completed"].as_u64(), Some(3));
        assert_eq!(error["total"].as_u64(), Some(10));

        // `message` is optional on the TS side — absent, not null, when unset.
        let silent = SyncProgressEvent {
            phase: SyncPhase::Artists,
            completed: 0,
            total: 0,
            message: None,
            elapsed_ms: None,
            eta_ms: None,
        };
        assert!(serde_json::to_value(&silent)
            .unwrap()
            .get("message")
            .is_none());

        // Timing fields are stamped by the run wrapper — absent until then.
        assert!(json.get("elapsed_ms").is_none());
        assert!(json.get("eta_ms").is_none());
    }

    /// `elapsed_ms` is stamped on every wrapper-emitted event; `eta_ms` only
    /// appears while the tracks phase can extrapolate a rate.
    #[test]
    fn sync_progress_stamps_elapsed_and_eta() {
        let started = Instant::now();

        let mut mid = SyncProgressEvent::new(SyncPhase::Tracks, 25, 100, LABEL_TRACKS);
        mid.stamp(started);
        let json = serde_json::to_value(&mid).unwrap();
        let elapsed = json["elapsed_ms"].as_u64().expect("elapsed_ms stamped");
        // eta = elapsed * (100-25) / 25 = 3 * elapsed (exact integer math).
        assert_eq!(json["eta_ms"].as_u64(), Some(elapsed.saturating_mul(3)));

        // Saturated counts have nothing left to estimate.
        let mut done = SyncProgressEvent::new(SyncPhase::Tracks, 100, 100, LABEL_TRACKS);
        done.stamp(started);
        let json = serde_json::to_value(&done).unwrap();
        assert!(json["elapsed_ms"].is_u64());
        assert!(json.get("eta_ms").is_none(), "no eta at 100%");

        // Zero progress has no rate yet.
        let mut start = SyncProgressEvent::new(SyncPhase::Tracks, 0, 100, LABEL_TRACKS);
        start.stamp(started);
        assert!(serde_json::to_value(&start)
            .unwrap()
            .get("eta_ms")
            .is_none());

        // Non-tracks phases never estimate (their totals aren't a workload).
        let mut albums = SyncProgressEvent::new(SyncPhase::Albums, 5, 10, LABEL_ALBUMS);
        albums.stamp(started);
        let json = serde_json::to_value(&albums).unwrap();
        assert!(json["elapsed_ms"].is_u64());
        assert!(json.get("eta_ms").is_none());

        // Terminals carry elapsed (total run time) but no eta.
        let mut complete = SyncProgressEvent::complete("Sync Complete");
        complete.stamp(started);
        let json = serde_json::to_value(&complete).unwrap();
        assert!(json["elapsed_ms"].is_u64());
        assert!(json.get("eta_ms").is_none());
    }

    #[tokio::test]
    async fn sync_starred_reconciles_starred_flags() {
        use crate::subsonic_client::Starred2;
        let starred = Starred2 {
            artist: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: None,
                cover_art: None,
                artist_image_url: None,
                starred: Some("2024-06-01T00:00:00Z".into()),
            }],
            album: vec![],
            song: vec![AlbumSong {
                id: "tr-1".into(),
                title: "Karma Police".into(),
                album: Some("OK Computer".into()),
                artist: Some("Radiohead".into()),
                track: Some(6),
                year: None,
                genre: None,
                cover_art: None,
                size: None,
                duration: Some(200),
                bit_rate: None,
                path: None,
                album_id: None,
                artist_id: None,
                starred: Some("2024-06-02T00:00:00Z".into()),
                replay_gain: None,
                user_rating: None,
                ..Default::default()
            }],
        };
        let mock = SyncMockApi {
            starred2: starred,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute_batch(
                "INSERT OR IGNORE INTO artists (server_id, id, name) VALUES ('http://localhost:4533::test', 'ar-1', 'Radiohead');
                 INSERT OR IGNORE INTO artists (server_id, id, name) VALUES ('http://localhost:4533::test', 'ar-2', 'Björk');
                 INSERT OR IGNORE INTO albums (server_id, id, name, artist, artist_id) VALUES ('http://localhost:4533::test', 'al-1', 'OK Computer', 'Radiohead', 'ar-1');
                 INSERT OR IGNORE INTO tracks (server_id, id, title, duration) VALUES ('http://localhost:4533::test', 'tr-1', 'Karma Police', 200);
                 INSERT OR IGNORE INTO tracks (server_id, id, title, duration) VALUES ('http://localhost:4533::test', 'tr-2', 'Let Down', 200);
                 UPDATE artists SET starred = 'stale' WHERE server_id = 'http://localhost:4533::test' AND id = 'ar-2';
                 UPDATE tracks SET starred = 'stale' WHERE server_id = 'http://localhost:4533::test' AND id = 'tr-2';",
            )
            .unwrap();
        }
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let ar1: Option<String> = c
            .query_row("SELECT starred FROM artists WHERE id = 'ar-1'", [], |r| {
                r.get(0)
            })
            .ok();
        let ar2: Option<String> = c
            .query_row("SELECT starred FROM artists WHERE id = 'ar-2'", [], |r| {
                r.get(0)
            })
            .ok();
        let tr1: Option<String> = c
            .query_row("SELECT starred FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .ok();
        let tr2: Option<String> = c
            .query_row("SELECT starred FROM tracks WHERE id = 'tr-2'", [], |r| {
                r.get(0)
            })
            .ok();
        assert_eq!(ar1.as_deref(), Some("2024-06-01T00:00:00Z"));
        assert_eq!(ar2, None, "unstarred artist cleared");
        assert_eq!(tr1.as_deref(), Some("2024-06-02T00:00:00Z"));
        assert_eq!(tr2, None, "unstarred track cleared");
    }

    #[tokio::test]
    async fn delta_sync_returns_default_when_scanning() {
        let mock = SyncMockApi {
            scanning: true,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        let result = engine
            .delta_sync(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        assert_eq!(result.artists_added, 0);
        assert_eq!(result.albums_added, 0);
        let p = progress.lock().unwrap();
        assert!(p.iter().any(|e| e
            .message
            .as_deref()
            .is_some_and(|m| m.contains("scan in progress"))));
    }

    #[tokio::test]
    async fn delta_sync_adds_new_artists_and_albums() {
        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(2),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: "al-1".into(),
                        title: "OK Computer".into(),
                        album: None,
                        artist: Some("Radiohead".into()),
                        cover_art: Some("al-1".into()),
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        };
        let mock = SyncMockApi {
            indexes,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        seed_baseline(&conn);
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        let result = engine
            .delta_sync(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        assert_eq!(result.artists_added, 1);
        assert_eq!(result.albums_added, 1);
        assert_eq!(result.artists_updated, 0);
        assert_eq!(result.albums_updated, 0);

        let conn = conn.lock().unwrap();
        let artist_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM artists", [], |row| row.get(0))
            .unwrap();
        assert_eq!(artist_count, 1);
        let album_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM albums", [], |row| row.get(0))
            .unwrap();
        assert_eq!(album_count, 1);
    }

    #[tokio::test]
    async fn delta_sync_updates_existing_artists_and_albums() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO artists (server_id, id, name, album_count) VALUES ('http://localhost:4533::test', 'ar-1', 'Radiohead', 9)",
                [],
            )
            .unwrap();
            c.execute("INSERT INTO albums (server_id, id, name, artist, artist_id) VALUES ('http://localhost:4533::test', 'al-1', 'OK Computer', 'Radiohead', 'ar-1')", []).unwrap();
        }

        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(10),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: "al-1".into(),
                        title: "OK Computer".into(),
                        album: None,
                        artist: Some("Radiohead".into()),
                        cover_art: Some("al-1".into()),
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        };
        let mock = SyncMockApi {
            indexes,
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        let result = engine.delta_sync(&conn, &|_| {}).await.unwrap();

        assert_eq!(result.artists_added, 0);
        assert_eq!(result.artists_updated, 1);
        assert_eq!(result.albums_added, 0);
        assert_eq!(result.albums_updated, 1);
    }

    #[tokio::test]
    async fn delta_sync_stores_last_sync_timestamp() {
        // Non-empty index so the run stays on the delta path (an empty result
        // would legitimately fall back to a full sync, which stores its own
        // baseline and mask what this test means to check).
        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(1),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: "al-1".into(),
                        title: "OK Computer".into(),
                        album: None,
                        artist: Some("Radiohead".into()),
                        cover_art: None,
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        };
        let mock = SyncMockApi {
            indexes,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        seed_baseline(&conn);
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        let ts: String = conn
            .query_row(
                "SELECT value FROM sync_state WHERE server_id = ?1 AND key = 'last_sync_ts'",
                [test_auth().server_id()],
                |row| row.get(0),
            )
            .unwrap();
        // Advanced past the seeded baseline, and scoped to this server.
        assert!(ts.parse::<i64>().unwrap() > 1_700_000_000);
    }

    #[tokio::test]
    async fn delta_sync_passes_timestamp_to_get_indexes() {
        let conn = in_memory_db();
        seed_baseline(&conn);

        let mock = SyncMockApi::empty();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        assert_eq!(
            *mock.last_indexes_since.lock().unwrap(),
            Some(Some(1_700_000_000)),
            "the stored baseline must be forwarded as ifModifiedSince"
        );
    }

    #[tokio::test]
    async fn delta_sync_preserves_album_star_when_get_starred2_fails() {
        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(1),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: "al-1".into(),
                        title: "OK Computer".into(),
                        album: None,
                        artist: Some("Radiohead".into()),
                        cover_art: None,
                        // Index payload often omits starred — must not clobber local star.
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        };
        let mock = SyncMockApi {
            indexes,
            fail_starred2: true,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            c.execute_batch(
                "INSERT INTO artists (server_id, id, name) VALUES ('http://localhost:4533::test', 'ar-1', 'Radiohead');
                 INSERT INTO albums (server_id, id, name, artist, artist_id, starred)
                 VALUES ('http://localhost:4533::test', 'al-1', 'OK Computer', 'Radiohead', 'ar-1', '2024-06-01T00:00:00Z');",
            )
            .unwrap();
        }
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let starred: Option<String> = c
            .query_row("SELECT starred FROM albums WHERE id = 'al-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            starred.as_deref(),
            Some("2024-06-01T00:00:00Z"),
            "local album star must survive delta upsert when getStarred2 fails"
        );
    }

    #[tokio::test]
    async fn delta_sync_reconciles_stars_from_get_starred2() {
        use crate::subsonic_client::Starred2;
        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(1),
                    album: vec![],
                }],
            }],
        };
        let mock = SyncMockApi {
            indexes,
            starred2: Starred2 {
                artist: vec![],
                album: vec![],
                song: vec![crate::subsonic_client::AlbumSong {
                    id: "tr-1".into(),
                    title: "Karma Police".into(),
                    album: None,
                    artist: None,
                    track: None,
                    year: None,
                    genre: None,
                    cover_art: None,
                    size: None,
                    duration: Some(200),
                    bit_rate: None,
                    path: None,
                    album_id: None,
                    artist_id: None,
                    starred: Some("2024-06-02T00:00:00Z".into()),
                    replay_gain: None,
                    user_rating: None,
                    ..Default::default()
                }],
            },
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            c.execute_batch(
                "INSERT INTO artists (server_id, id, name) VALUES ('http://localhost:4533::test', 'ar-1', 'Radiohead');
                 INSERT INTO albums (server_id, id, name, artist, artist_id, song_count)
                 VALUES ('http://localhost:4533::test', 'al-1', 'OK Computer', 'Radiohead', 'ar-1', 12);
                 INSERT INTO tracks (server_id, id, title, duration) VALUES ('http://localhost:4533::test', 'tr-1', 'Karma Police', 200);
                 UPDATE tracks SET starred = 'stale' WHERE server_id = 'http://localhost:4533::test' AND id = 'tr-1';",
            )
            .unwrap();
        }
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let starred: Option<String> = c
            .query_row("SELECT starred FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(starred.as_deref(), Some("2024-06-02T00:00:00Z"));
    }

    #[tokio::test]
    async fn delta_sync_emits_progress() {
        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "R".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(1),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: "al-1".into(),
                        title: "OK Computer".into(),
                        album: None,
                        artist: Some("Radiohead".into()),
                        cover_art: None,
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        };
        let mock = SyncMockApi {
            indexes,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        seed_baseline(&conn);
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        engine
            .delta_sync(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        let p = progress.lock().unwrap();
        assert!(p.iter().any(|e| e
            .message
            .as_deref()
            .is_some_and(|m| m.contains("Delta sync complete"))));
        assert_eq!(p.last().unwrap().phase, SyncPhase::Complete);
        // The phases a delta actually runs are all represented, in order.
        let phases: Vec<SyncPhase> = p.iter().map(|e| e.phase).collect();
        for phase in [
            SyncPhase::Artists,
            SyncPhase::Albums,
            SyncPhase::Tracks,
            SyncPhase::Finalizing,
        ] {
            assert!(phases.contains(&phase), "missing {phase:?} phase");
        }
        let first = |phase: SyncPhase| phases.iter().position(|p| *p == phase).unwrap();
        assert!(first(SyncPhase::Artists) < first(SyncPhase::Albums));
        assert!(first(SyncPhase::Albums) < first(SyncPhase::Tracks));
        assert!(first(SyncPhase::Tracks) < first(SyncPhase::Finalizing));
    }

    /// A getIndexes payload with one artist (`ar-1`, Radiohead) and the given
    /// `(album id, title)` pairs — the delta-shaped fixture most tests here need.
    fn delta_indexes(albums: &[(&str, &str)]) -> crate::subsonic_client::Indexes {
        crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "R".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(albums.len() as i32),
                    album: albums
                        .iter()
                        .map(|(id, title)| crate::subsonic_client::IndexChild {
                            id: (*id).into(),
                            title: (*title).into(),
                            album: None,
                            artist: Some("Radiohead".into()),
                            cover_art: Some((*id).into()),
                            starred: None,
                            duration: Some(3200),
                            created_at: Some("2024-01-01T00:00:00Z".into()),
                        })
                        .collect(),
                }],
            }],
        }
    }

    /// A getAlbum payload for `album_id` carrying `song_count` songs.
    fn detail_with_songs(album_id: &str, song_count: usize) -> AlbumDetail {
        AlbumDetail {
            id: Some(album_id.into()),
            name: Some("OK Computer".into()),
            song_count: Some(song_count as i32),
            duration: Some(3200),
            year: Some(1997),
            genre: Some("Alternative Rock".into()),
            song: (0..song_count)
                .map(|i| AlbumSong {
                    id: format!("{album_id}-tr-{}", i + 1),
                    title: format!("Song {}", i + 1),
                    album: Some("OK Computer".into()),
                    artist: Some("Radiohead".into()),
                    track: Some(i as i32 + 1),
                    year: Some(1997),
                    genre: None,
                    cover_art: None,
                    size: None,
                    duration: Some(200),
                    bit_rate: None,
                    path: None,
                    album_id: Some(album_id.into()),
                    artist_id: Some("ar-1".into()),
                    starred: None,
                    replay_gain: None,
                    user_rating: None,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// Read the stored delta baseline (`None` when no run has recorded one).
    fn stored_baseline(conn: &Mutex<Connection>) -> Option<String> {
        conn.lock()
            .unwrap()
            .query_row(
                "SELECT value FROM sync_state WHERE server_id = ?1 AND key = 'last_sync_ts'",
                [test_auth().server_id()],
                |row| row.get::<_, String>(0),
            )
            .ok()
    }

    /// P1-2: a transient `getAlbum` failure is retried with backoff instead of
    /// abandoning the album — the run still lands every track.
    #[tokio::test]
    async fn delta_sync_retries_transient_album_fetch_failure() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        let mut details = HashMap::new();
        details.insert("al-1".into(), detail_with_songs("al-1", 2));
        let mock = SyncMockApi {
            indexes: delta_indexes(&[("al-1", "OK Computer")]),
            album_details: details,
            ..SyncMockApi::empty()
        };
        // First two attempts time out, the third succeeds.
        mock.fail_get_album_times
            .lock()
            .unwrap()
            .insert("al-1".into(), 2);

        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let result = engine.delta_sync(&conn, &|_| {}).await.unwrap();

        assert_eq!(
            mock.attempts_for("al-1"),
            3,
            "two failures + one success = three attempts"
        );
        assert_eq!(result.tracks_synced, 2);
        let conn = conn.lock().unwrap();
        let count: i32 = conn
            .query_row(
                "SELECT COUNT(*) FROM tracks WHERE album_id = 'al-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 2, "retries must end with the tracks written");
    }

    /// After `ALBUM_FETCH_ATTEMPTS` failures the album is skipped: the run
    /// completes and the previously cached track rows are left untouched.
    #[tokio::test]
    async fn sync_all_gives_up_after_three_attempts_and_keeps_cached_tracks() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute_batch(
                "INSERT INTO artists (server_id, id, name) VALUES ('http://localhost:4533::test', 'ar-1', 'Radiohead');
                 INSERT INTO albums (server_id, id, name, artist, artist_id, song_count)
                 VALUES ('http://localhost:4533::test', 'al-1', 'OK Computer', 'Radiohead', 'ar-1', 12);
                 INSERT INTO tracks (server_id, id, title, album_id, duration)
                 VALUES ('http://localhost:4533::test', 'tr-old', 'Cached Title', 'al-1', 200);",
            )
            .unwrap();
        }
        let mut mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(1),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(12),
                duration: Some(3200),
                created: Some("2024-01-01".into()),
                cover_art: None,
                year: Some(1997),
                genre: None,
                starred: None,
                user_rating: None,
            }],
            ..SyncMockApi::empty()
        };
        mock.fail_get_album_forever.push("al-1".into());
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        engine
            .sync_all(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await
            .unwrap();

        assert_eq!(
            mock.attempts_for("al-1"),
            3,
            "initial attempt + two retries, then give up"
        );
        let c = conn.lock().unwrap();
        let title: String = c
            .query_row("SELECT title FROM tracks WHERE id = 'tr-old'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(
            title, "Cached Title",
            "a failed fetch must not touch cached rows"
        );
        let p = progress.lock().unwrap();
        assert_eq!(
            p.last().unwrap().phase,
            SyncPhase::Complete,
            "per-album failures are non-fatal"
        );
    }

    /// P1-2: album fetches overlap (the old loop was strictly sequential) but
    /// never exceed [`ALBUM_FETCH_CONCURRENCY`] in flight.
    #[tokio::test]
    async fn sync_all_bounds_album_fetch_concurrency() {
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(10),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: (0..10)
                .map(|i| Album {
                    id: format!("al-{i}"),
                    name: format!("Album {i}"),
                    artist: "Radiohead".into(),
                    artist_id: "ar-1".into(),
                    song_count: Some(1),
                    duration: None,
                    created: None,
                    cover_art: None,
                    year: None,
                    genre: None,
                    starred: None,
                    user_rating: None,
                })
                .collect(),
            // Long enough that the six buffered slots genuinely overlap.
            get_album_delay: Duration::from_millis(300),
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let peak = mock.max_inflight.load(Ordering::SeqCst);
        assert!(peak > 1, "album fetches must overlap, saw peak of {peak}");
        assert!(
            peak <= ALBUM_FETCH_CONCURRENCY,
            "peak in-flight {peak} exceeds the bound of {ALBUM_FETCH_CONCURRENCY}"
        );
    }

    /// Builds a mock whose whole library is `n` one-song albums named
    /// `bulk-0000`…`bulk-{n-1}`, details included (real details matter: the
    /// candidate query converges only when `count >= song_count` after a
    /// successful write).
    fn bulk_mock(n: usize) -> SyncMockApi {
        let albums: Vec<Album> = (0..n)
            .map(|i| Album {
                id: format!("bulk-{i:04}"),
                name: format!("Album {i}"),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(1),
                duration: None,
                created: None,
                cover_art: None,
                year: None,
                genre: None,
                starred: None,
                user_rating: None,
            })
            .collect();
        let album_details: HashMap<String, AlbumDetail> = (0..n)
            .map(|i| {
                let id = format!("bulk-{i:04}");
                let detail = detail_with_songs(&id, 1);
                (id, detail)
            })
            .collect();
        SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(n as i32),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums,
            album_details,
            ..SyncMockApi::empty()
        }
    }

    fn count_tracks(conn: &Mutex<Connection>) -> i64 {
        let conn = conn.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
            .unwrap()
    }

    /// Ticket 11 (batch-commit + resume + cancellation): the tracks phase
    /// flushes [`TRACK_WRITE_BATCH`] albums in one transaction, a cancel
    /// aborts *after* that flush (nothing already fetched is thrown away),
    /// the resume cursor rides the same transaction, and the next run —
    /// driven by the missing-data candidate query — refetches exactly the
    /// album the batch boundary never let land.
    #[tokio::test]
    async fn sync_all_batch_commits_and_resumes_after_cancel() {
        // One full batch plus one straggler.
        let n = TRACK_WRITE_BATCH + 1;
        let mut mock = bulk_mock(n);
        let cancel = SyncCancel::new();
        {
            // Fetches run in id order, so the TRACK_WRITE_BATCH-th getAlbum
            // is the last album of batch 1 (bulk-0499).
            let calls = AtomicU32::new(0);
            let cancel = cancel.clone();
            mock.on_get_album = Some(Box::new(move || {
                if calls.fetch_add(1, Ordering::Relaxed) + 1 == TRACK_WRITE_BATCH as u32 {
                    cancel.cancel();
                }
            }));
        }

        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth).with_cancel(cancel);

        let err = engine
            .sync_all(&conn, &|_| {})
            .await
            .expect_err("a cancelled run must not report success");
        assert!(
            err.to_string().contains(SYNC_CANCELLED),
            "cancel must surface as SYNC_CANCELLED, got: {err}"
        );

        // Batch 1 landed whole: exactly TRACK_WRITE_BATCH albums written,
        // zero half-written, the straggler untouched.
        assert_eq!(
            count_tracks(&conn),
            i64::try_from(TRACK_WRITE_BATCH).unwrap(),
            "batch 1 must commit as a unit, nothing more"
        );
        assert_eq!(
            mock.attempts_for("bulk-0000"),
            1,
            "first album fetched once"
        );
        assert_eq!(
            mock.attempts_for("bulk-0499"),
            1,
            "batch's last album fetched once"
        );
        assert_eq!(
            mock.attempts_for("bulk-0500"),
            0,
            "batch 2 must never start"
        );
        assert_eq!(
            engine.read_tracks_resume_cursor(&conn).as_deref(),
            Some("bulk-0499"),
            "the committed batch's cursor must be visible"
        );
        assert_eq!(
            stored_baseline(&conn).as_deref(),
            None,
            "a cancelled run must not store a baseline"
        );

        // Resume: fresh engine (fresh cancel token), same server. Only the
        // missing album is fetched; batch 1 is never touched again.
        mock.on_get_album = None;
        let resumed = SyncEngine::new(&mock, &auth);
        resumed
            .sync_all(&conn, &|_| {})
            .await
            .expect("resume must finish");

        assert_eq!(
            count_tracks(&conn),
            i64::try_from(n).unwrap(),
            "resume completes the library"
        );
        assert_eq!(
            mock.attempts_for("bulk-0000"),
            1,
            "resumed run must not refetch committed albums"
        );
        assert_eq!(
            mock.attempts_for("bulk-0500"),
            1,
            "the straggler is fetched exactly once"
        );
        assert_eq!(
            resumed.read_tracks_resume_cursor(&conn),
            None,
            "a completed phase clears the resume cursor"
        );
        assert!(
            stored_baseline(&conn).is_some(),
            "successful resume stores a baseline"
        );
    }

    /// Ticket 11 (timing): 2000 one-song albums through the whole sync must
    /// finish in seconds. The old design paced every getAlbum start ≥50ms
    /// apart — 2000 × 50ms of gate sleeps alone guaranteed ≥100s, before any
    /// network or DB work.
    #[tokio::test]
    async fn sync_all_2000_albums_completes_within_time_budget() {
        const N: usize = 2000;
        let mock = bulk_mock(N);
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        let started = Instant::now();
        engine
            .sync_all(&conn, &|_| {})
            .await
            .expect("sync must finish");
        let elapsed = started.elapsed();

        assert_eq!(
            count_tracks(&conn),
            i64::try_from(N).unwrap(),
            "every album synced"
        );
        eprintln!(
            "ticket-11 throughput: {N} albums in {elapsed:?} ({:.0} albums/s)",
            N as f64 / elapsed.as_secs_f64()
        );
        assert!(
            elapsed < Duration::from_secs(20),
            "2000 albums took {elapsed:?}; budget is 20s"
        );
    }

    /// A cancelled run closes with the `error` terminal event carrying
    /// `SYNC_CANCELLED` and must not advance the baseline — the next delta
    /// re-offers whatever this run never finished.
    #[tokio::test]
    async fn delta_sync_cancel_mid_fetch_reports_cancelled_and_keeps_baseline() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        let mut details = HashMap::new();
        details.insert("al-1".into(), detail_with_songs("al-1", 1));
        details.insert("al-2".into(), detail_with_songs("al-2", 1));
        let mut mock = SyncMockApi {
            indexes: delta_indexes(&[("al-1", "OK Computer"), ("al-2", "Homogenic")]),
            album_details: details,
            ..SyncMockApi::empty()
        };
        // Cancel from inside the very first getAlbum — as if the user hit
        // Cancel while the tracks phase was streaming.
        let cancel = SyncCancel::new();
        {
            let cancel = cancel.clone();
            mock.on_get_album = Some(Box::new(move || cancel.cancel()));
        }

        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth).with_cancel(cancel);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        let err = engine
            .delta_sync(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await
            .expect_err("a cancelled run must not report success");
        assert!(
            err.to_string().contains(SYNC_CANCELLED),
            "cancel must surface as the SYNC_CANCELLED payload, got: {err}"
        );

        {
            let p = progress.lock().unwrap();
            let last = p.last().unwrap();
            assert_eq!(last.phase, SyncPhase::Error, "cancel must close the bar");
            assert!(
                last.message
                    .as_deref()
                    .is_some_and(|m| m.contains(SYNC_CANCELLED)),
                "terminal event must carry the cancellation"
            );
            assert!(
                !p.iter().any(|e| e.phase == SyncPhase::Complete),
                "a cancelled run must not report completion"
            );
        }
        assert_eq!(
            stored_baseline(&conn).as_deref(),
            Some("1700000000"),
            "a cancelled run must not advance the baseline"
        );
    }

    /// A failed delta closes the run with exactly one `error` terminal event
    /// and leaves the baseline alone.
    #[tokio::test]
    async fn delta_sync_error_emits_terminal_error_and_keeps_baseline() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        let mock = SyncMockApi {
            fail_get_indexes: true,
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        let err = engine
            .delta_sync(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await
            .expect_err("an unreachable getIndexes must surface");
        assert!(err.to_string().contains("getIndexes unreachable"));

        {
            let p = progress.lock().unwrap();
            let terminals = p
                .iter()
                .filter(|e| matches!(e.phase, SyncPhase::Complete | SyncPhase::Error))
                .count();
            assert_eq!(terminals, 1, "exactly one terminal event closes the run");
            let last = p.last().unwrap();
            assert_eq!(last.phase, SyncPhase::Error);
            assert!(
                last.message
                    .as_deref()
                    .is_some_and(|m| m.contains("getIndexes unreachable")),
                "the error event must carry the failure"
            );
        }
        assert_eq!(
            stored_baseline(&conn).as_deref(),
            Some("1700000000"),
            "a failed run must not advance the baseline"
        );
    }

    /// Running the same delta twice is harmless: the second pass reports
    /// updates instead of adds and never duplicates rows.
    #[tokio::test]
    async fn delta_sync_is_idempotent_across_repeated_runs() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        let mut details = HashMap::new();
        details.insert("al-1".into(), detail_with_songs("al-1", 2));
        let mock = SyncMockApi {
            indexes: delta_indexes(&[("al-1", "OK Computer")]),
            album_details: details,
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        let first = engine.delta_sync(&conn, &|_| {}).await.unwrap();
        assert_eq!(first.artists_added, 1);
        assert_eq!(first.albums_added, 1);
        assert_eq!(first.tracks_synced, 2);

        let second = engine.delta_sync(&conn, &|_| {}).await.unwrap();
        assert_eq!(second.artists_added, 0);
        assert_eq!(second.albums_added, 0);
        assert_eq!(second.artists_updated, 1);
        assert_eq!(second.albums_updated, 1);
        assert_eq!(
            second.tracks_synced, 0,
            "an album that already has tracks is not refetched"
        );

        let c = conn.lock().unwrap();
        for (table, expected) in [("artists", 1), ("albums", 1), ("tracks", 2)] {
            let count: i32 = c
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap();
            assert_eq!(count, expected, "{table} must not accumulate duplicates");
        }
    }

    /// The resumability contract: album rows an interrupted run left without
    /// tracks (`song_count IS NULL`) are picked up by the next delta, while a
    /// genuinely empty album (`song_count = 0`) is never refetched.
    #[tokio::test]
    async fn delta_sync_resumes_album_left_trackless_by_an_interrupted_run() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            c.execute_batch(
                "INSERT INTO artists (server_id, id, name) VALUES ('http://localhost:4533::test', 'ar-1', 'Radiohead');
                 INSERT INTO albums (server_id, id, name, artist, artist_id, song_count)
                 VALUES ('http://localhost:4533::test', 'al-1', 'OK Computer', 'Radiohead', 'ar-1', NULL);
                 INSERT INTO albums (server_id, id, name, artist, artist_id, song_count)
                 VALUES ('http://localhost:4533::test', 'al-empty', 'Genuinely Empty', 'Radiohead', 'ar-1', 0);",
            )
            .unwrap();
        }
        let mut details = HashMap::new();
        details.insert("al-1".into(), detail_with_songs("al-1", 3));
        // Empty index: nothing changed server-side. The run still has to pick
        // up the album the interrupted run never fetched.
        let mock = SyncMockApi {
            album_details: details,
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        let result = engine
            .delta_sync(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await
            .unwrap();

        assert_eq!(
            result.tracks_synced, 3,
            "the interrupted album's tracks must land on the next run"
        );
        assert_eq!(
            mock.attempts_for("al-empty"),
            0,
            "a genuinely empty album must not be refetched every run"
        );
        {
            let p = progress.lock().unwrap();
            assert!(
                p.iter().any(|e| e
                    .message
                    .as_deref()
                    .is_some_and(|m| m.contains("Delta sync complete"))),
                "library is non-empty, so the run must stay on the delta path"
            );
        }
        let c = conn.lock().unwrap();
        let count: i32 = c
            .query_row(
                "SELECT COUNT(*) FROM tracks WHERE album_id = 'al-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 3);
    }

    /// Guard rail: a delta that would leave the library empty falls back to a
    /// full sync, and that fallback closes the run exactly once.
    #[tokio::test]
    async fn delta_sync_falls_back_to_full_sync_when_library_stays_empty() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(1),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(1),
                duration: Some(3200),
                created: Some("2024-01-01".into()),
                cover_art: None,
                year: Some(1997),
                genre: None,
                starred: None,
                user_rating: None,
            }],
            // `indexes` stays empty: the server reported no changes, but the
            // local library is empty too, so the delta path would strand the user.
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<SyncProgressEvent>::new());

        engine
            .delta_sync(&conn, &|event| {
                progress.lock().unwrap().push(event);
            })
            .await
            .unwrap();

        {
            let p = progress.lock().unwrap();
            let terminals = p
                .iter()
                .filter(|e| matches!(e.phase, SyncPhase::Complete | SyncPhase::Error))
                .count();
            assert_eq!(
                terminals, 1,
                "the fallback closes the run; the wrapper must not double-emit"
            );
            assert_eq!(p.last().unwrap().phase, SyncPhase::Complete);
            assert!(
                p.iter().any(|e| e
                    .message
                    .as_deref()
                    .is_some_and(|m| m.contains("Sync Complete"))),
                "the full pipeline must have run"
            );
        }
        let c = conn.lock().unwrap();
        let albums: i32 = c
            .query_row("SELECT COUNT(*) FROM albums", [], |row| row.get(0))
            .unwrap();
        assert_eq!(albums, 1, "the user must not be left with an empty library");
    }

    /// A successful full sync records the delta baseline, so the next run can
    /// take the incremental path instead of bootstrapping into another full scan.
    #[tokio::test]
    async fn sync_all_records_delta_baseline_for_next_run() {
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(1),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(1),
                duration: Some(3200),
                created: Some("2024-01-01".into()),
                cover_art: None,
                year: Some(1997),
                genre: None,
                starred: None,
                user_rating: None,
            }],
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let ts = stored_baseline(&conn).expect("full sync must record a baseline");
        assert!(
            ts.parse::<i64>().unwrap() > 1_700_000_000,
            "baseline must be the run's start time, got {ts}"
        );
    }

    /// End-to-end wiring: the baseline a full sync recorded is exactly what the
    /// next delta hands to `getIndexes` as `ifModifiedSince`.
    #[tokio::test]
    async fn full_sync_then_delta_passes_recorded_baseline_to_get_indexes() {
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(1),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(1),
                duration: Some(3200),
                created: Some("2024-01-01".into()),
                cover_art: None,
                year: Some(1997),
                genre: None,
                starred: None,
                user_rating: None,
            }],
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();
        let stored: i64 = stored_baseline(&conn)
            .expect("full sync must record a baseline")
            .parse()
            .unwrap();

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        assert_eq!(
            *mock.last_indexes_since.lock().unwrap(),
            Some(Some(stored)),
            "the full sync's baseline must gate the next delta"
        );
    }

    /// The process-wide registry: a re-invoked sync supersedes (cancels) the
    /// stale one, `request_active_cancel` reports whether anything was running,
    /// and dropping the guard clears the slot.
    ///
    /// Holds [`crate::test_helpers::shared::ACTIVE_SYNC_TEST_LOCK`] because the
    /// registry is a global shared with the command-level cancel tests.
    #[test]
    fn active_sync_registry_supersedes_and_cancels_lifecycle() {
        let _lock = crate::test_helpers::shared::ACTIVE_SYNC_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let first = begin_active_sync();
        let token_a = first.token();
        assert!(!token_a.is_cancelled());
        assert!(
            request_active_cancel(),
            "a registered sync must be cancellable"
        );
        assert!(token_a.is_cancelled());

        // A second run claims the slot and starts un-cancelled; the first run's
        // guard dropping must not clear the newer registration.
        let second = begin_active_sync();
        let token_b = second.token();
        assert!(!token_b.is_cancelled(), "the superseding run starts fresh");
        drop(first);
        assert!(request_active_cancel(), "the newer run is still registered");
        assert!(token_b.is_cancelled());

        drop(second);
        assert!(
            !request_active_cancel(),
            "nothing registered means nothing to cancel"
        );
    }

    // --- slice 10: deletion reconciliation --------------------------------

    fn artist(id: &str) -> Artist {
        Artist {
            id: id.into(),
            name: id.into(),
            album_count: Some(1),
            cover_art: None,
            artist_image_url: None,
            starred: None,
        }
    }

    fn album(id: &str, artist_id: &str, song_count: Option<i32>) -> Album {
        Album {
            id: id.into(),
            name: id.into(),
            artist: artist_id.into(),
            artist_id: artist_id.into(),
            song_count,
            duration: Some(3200),
            created: Some("2024-01-01".into()),
            cover_art: None,
            year: Some(1997),
            genre: None,
            starred: None,
            user_rating: None,
        }
    }

    fn playlist(id: &str) -> Playlist {
        Playlist {
            id: id.into(),
            name: id.into(),
            comment: None,
            owner: None,
            song_count: Some(1),
            duration: None,
            created: None,
            cover_art: None,
            readonly: None,
            valid_until: None,
        }
    }

    /// A single-artist / single-album `getIndexes` payload (the subset a
    /// delta legitimately receives).
    fn indexes_for(artist_id: &str, album_id: &str) -> crate::subsonic_client::Indexes {
        crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: artist_id.into(),
                    name: artist_id.into(),
                    albumCount: Some(1),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: album_id.into(),
                        title: album_id.into(),
                        album: None,
                        artist: Some(artist_id.into()),
                        cover_art: None,
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        }
    }

    fn seed_artist(conn: &Connection, id: &str) {
        conn.execute(
            "INSERT INTO artists (server_id, id, name, album_count) VALUES (?1, ?2, ?2, 1)",
            rusqlite::params![test_auth().server_id(), id],
        )
        .unwrap();
    }

    fn seed_album(conn: &Connection, artist_id: &str, id: &str, song_count: Option<i32>) {
        conn.execute(
            "INSERT INTO albums (server_id, id, name, artist, artist_id, song_count)
             VALUES (?1, ?2, ?2, ?3, ?3, ?4)",
            rusqlite::params![test_auth().server_id(), id, artist_id, song_count],
        )
        .unwrap();
    }

    fn seed_track(conn: &Connection, artist_id: &str, album_id: &str, id: &str) {
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration, album_id, artist_id)
             VALUES (?1, ?2, ?2, 200, ?3, ?4)",
            rusqlite::params![test_auth().server_id(), id, album_id, artist_id],
        )
        .unwrap();
    }

    fn library_counts(conn: &Connection) -> (i64, i64, i64) {
        conn.query_row(
            "SELECT (SELECT COUNT(*) FROM artists),
                    (SELECT COUNT(*) FROM albums),
                    (SELECT COUNT(*) FROM tracks)",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn full_sync_deletes_artists_and_albums_the_server_dropped() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(1));
            seed_track(&c, "ar-1", "al-1", "al-1-tr-1");
            // Deleted on the server since the last sync:
            seed_artist(&c, "ar-2");
            seed_album(&c, "ar-2", "al-2", Some(1));
            seed_track(&c, "ar-2", "al-2", "al-2-tr-1");
        }
        let mock = SyncMockApi {
            artists: vec![artist("ar-1")],
            albums: vec![album("al-1", "ar-1", Some(1))],
            album_details: HashMap::from([("al-1".to_string(), detail_with_songs("al-1", 1))]),
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        assert_eq!(
            library_counts(&c),
            (1, 1, 1),
            "server-deleted ar-2/al-2 and its track must be gone (FK cascade), ar-1's rows kept"
        );
        let kept: String = c
            .query_row("SELECT id FROM tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, "al-1-tr-1");
    }

    #[tokio::test]
    async fn full_sync_refuses_to_wipe_local_rows_when_the_fetch_comes_back_empty() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(1));
            seed_track(&c, "ar-1", "al-1", "al-1-tr-1");
        }
        // The server reports a *complete* but empty library — the guard must
        // treat that as suspicious rather than mirror it (local play stats
        // ride these rows; wiping is *Delete All Data*, not a glitch).
        let mock = SyncMockApi::empty();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        assert_eq!(
            library_counts(&c),
            (1, 1, 1),
            "an empty complete fetch must never delete local rows"
        );
    }

    #[tokio::test]
    async fn full_sync_drops_local_tracks_a_shrunk_album_no_longer_reports() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(12));
            for i in 1..=12 {
                seed_track(&c, "ar-1", "al-1", &format!("al-1-tr-{i}"));
            }
        }
        let mock = SyncMockApi {
            artists: vec![artist("ar-1")],
            // The server dropped two tracks since the last sync (12 → 10).
            albums: vec![album("al-1", "ar-1", Some(10))],
            album_details: HashMap::from([("al-1".to_string(), detail_with_songs("al-1", 10))]),
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let tracks: i64 = c
            .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(
            tracks, 10,
            "the refetch's set-diff must drop the two extras"
        );
        let extras: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM tracks WHERE id IN ('al-1-tr-11', 'al-1-tr-12')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(extras, 0);
        let song_count: i64 = c
            .query_row(
                "SELECT song_count FROM albums WHERE id = 'al-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(song_count, 10);
    }

    #[tokio::test]
    async fn full_sync_empties_a_local_album_the_server_emptied() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(10));
            for i in 1..=3 {
                seed_track(&c, "ar-1", "al-1", &format!("al-1-tr-{i}"));
            }
        }
        let mock = SyncMockApi {
            artists: vec![artist("ar-1")],
            // Every track was deleted server-side; the album itself remains.
            albums: vec![album("al-1", "ar-1", Some(0))],
            album_details: HashMap::from([("al-1".to_string(), detail_with_songs("al-1", 0))]),
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let tracks: i64 = c
            .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(tracks, 0, "an emptied album loses all its local tracks");
        let albums: i64 = c
            .query_row("SELECT COUNT(*) FROM albums", [], |row| row.get(0))
            .unwrap();
        assert_eq!(albums, 1, "the (still existing) album row itself stays");
    }

    #[tokio::test]
    async fn delta_sync_never_deletes_rows_absent_from_a_subset_index() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(1));
            seed_track(&c, "ar-1", "al-1", "al-1-tr-1");
            seed_artist(&c, "ar-2");
            seed_album(&c, "ar-2", "al-2", Some(1));
            seed_track(&c, "ar-2", "al-2", "al-2-tr-1");
        }
        // The delta index legitimately only carries ar-1 (ifModifiedSince
        // subset semantics) — ar-2's absence proves nothing about deletion,
        // so the delta must leave it alone.
        let mock = SyncMockApi {
            indexes: indexes_for("ar-1", "al-1"),
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        assert_eq!(
            library_counts(&c),
            (2, 2, 2),
            "a subset index has no authority to delete — rows it doesn't mention must survive"
        );
    }

    #[tokio::test]
    async fn delta_sync_delegates_to_a_full_sync_when_the_full_marker_is_missing() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            // A pre-marker install: baseline exists, reconciling-full marker
            // doesn't.
            c.execute("DELETE FROM sync_state WHERE key = 'last_full_sync_ts'", [])
                .unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(1));
            seed_track(&c, "ar-1", "al-1", "al-1-tr-1");
        }
        let mock = SyncMockApi {
            // getIndexes reports nothing (a delta would change nothing)…
            indexes: Default::default(),
            // …while the full pipeline's endpoints carry a replacement
            // library only a full run consults.
            artists: vec![artist("ar-9")],
            albums: vec![album("al-9", "ar-9", Some(0))],
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let ar9: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM artists WHERE id = 'ar-9'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            ar9, 1,
            "the stale-marker delegation must run the full pipeline"
        );
        let ar1: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM artists WHERE id = 'ar-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(ar1, 0, "the full run's set-diff applies (mirror semantics)");
        let marker: Option<String> = c
            .query_row(
                "SELECT value FROM sync_state WHERE server_id = ?1 AND key = 'last_full_sync_ts'",
                [auth.server_id()],
                |row| row.get(0),
            )
            .ok();
        assert!(
            marker.is_some_and(|v| v.parse::<i64>().is_ok_and(|ts| ts > 0)),
            "the delegated full sync must stamp the marker for the next cadence"
        );
    }

    #[tokio::test]
    async fn delta_sync_stays_a_delta_when_the_full_marker_is_fresh() {
        let conn = in_memory_db();
        seed_baseline(&conn); // includes a far-future last_full_sync_ts
        let mock = SyncMockApi {
            // New content arriving over the everyday delta path…
            indexes: indexes_for("ar-3", "al-3"),
            // …while get_artists (full-only) reports nothing: if this run
            // wrongly delegated to a full sync, ar-3 would never appear
            // (empty artist fetch → guard refuses to touch the library).
            artists: vec![],
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let ar3: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM artists WHERE id = 'ar-3'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(ar3, 1, "a fresh marker must keep the run on the delta path");
        let marker: String = c
            .query_row(
                "SELECT value FROM sync_state WHERE server_id = ?1 AND key = 'last_full_sync_ts'",
                [auth.server_id()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            marker, "4102444800",
            "no full sync ran, so the marker must be untouched"
        );
    }

    #[tokio::test]
    async fn delta_sync_removes_playlists_the_server_dropped() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(1));
            seed_track(&c, "ar-1", "al-1", "al-1-tr-1");
            let sid = test_auth().server_id();
            for (id, name) in [("pl-1", "Keep me"), ("pl-2", "Deleted server-side")] {
                c.execute(
                    "INSERT INTO playlists (server_id, id, name) VALUES (?1, ?2, ?3)",
                    rusqlite::params![sid, id, name],
                )
                .unwrap();
                c.execute(
                    "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
                     VALUES (?1, ?2, 'al-1-tr-1', 0)",
                    rusqlite::params![sid, id],
                )
                .unwrap();
            }
        }
        // getPlaylists is a complete list on every run — delta included —
        // so the everyday "Sync" learns playlist deletions too.
        let mock = SyncMockApi {
            playlists: vec![playlist("pl-1")],
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let (kept, dropped, dropped_entries): (i64, i64, i64) = c
            .query_row(
                "SELECT (SELECT COUNT(*) FROM playlists WHERE id = 'pl-1'),
                        (SELECT COUNT(*) FROM playlists WHERE id = 'pl-2'),
                        (SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = 'pl-2')",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(kept, 1, "the surviving playlist stays");
        assert_eq!(dropped, 0, "the server-deleted playlist is gone");
        assert_eq!(dropped_entries, 0, "its entries go with it");
    }

    #[tokio::test]
    async fn a_failed_playlist_fetch_keeps_the_cached_playlist() {
        let conn = in_memory_db();
        seed_baseline(&conn);
        {
            let c = conn.lock().unwrap();
            seed_artist(&c, "ar-1");
            seed_album(&c, "ar-1", "al-1", Some(1));
            seed_track(&c, "ar-1", "al-1", "al-1-tr-1");
            let sid = test_auth().server_id();
            c.execute(
                "INSERT INTO playlists (server_id, id, name) VALUES (?1, 'pl-1', 'Cached')",
                [&sid],
            )
            .unwrap();
            c.execute(
                "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
                 VALUES (?1, 'pl-1', 'al-1-tr-1', 0)",
                [&sid],
            )
            .unwrap();
        }
        // The playlist exists in the complete getPlaylists set, but its
        // per-playlist fetch fails: failure keeps cache (same philosophy as
        // a failed album fetch) — the set-diff must NOT interpret the failed
        // fetch as a deletion.
        let mock = SyncMockApi {
            playlists: vec![playlist("pl-1")],
            fail_get_playlist: true,
            ..SyncMockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let kept: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM playlists WHERE id = 'pl-1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(kept, 1, "a failed fetch keeps the cached playlist");
    }
}
