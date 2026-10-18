use crate::error::{AppError, AppResult};
use crate::subsonic_client::{build_url, AuthConfig};
use futures_util::StreamExt;
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::Emitter;
use tauri::Manager;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, Semaphore};

const DEFAULT_MAX_CONCURRENT: usize = 3;
const DEFAULT_MAX_CACHE_SIZE: i64 = 5 * 1024 * 1024 * 1024; // 5 GB
/// Album downloads run this many tracks at once (ticket 15: ≥2 parallel).
/// The per-download semaphore caps global concurrency at
/// [`DEFAULT_MAX_CONCURRENT`] too, so an album never exceeds either bound.
const ALBUM_DOWNLOAD_CONCURRENCY: usize = 3;
/// Rows selected per eviction pass (kept small so each DB lock phase is short).
const EVICTION_BATCH_SIZE: i64 = 5;
/// Progress is emitted at most this often (ticket 15: ≤10 Hz), plus a forced
/// event before the first body byte and after the final one.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// Default age limit for completed downloads (ticket 15, user-configurable).
pub const DEFAULT_DOWNLOAD_TTL_DAYS: u64 = 30;
/// How often the startup task sweeps expired downloads and stale partials.
pub const TTL_SWEEP_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// Allowed TTL range in days (validated in `configure_download_ttl`).
const MIN_DOWNLOAD_TTL_DAYS: u64 = 1;
const MAX_DOWNLOAD_TTL_DAYS: u64 = 3650;
/// Extension of a resumable partial download; final files keep their own.
/// A fresh `.part` belongs to a possibly-running download, so only partials
/// older than the TTL are swept.
const PART_EXTENSION: &str = "part";
/// Partial extension from before resume support: nothing can resume these,
/// so the orphan sweep always deletes them.
const LEGACY_PARTIAL_EXTENSION: &str = "download";

/// Sink for throttled progress events. The production sink wraps the Tauri
/// `AppHandle` (event `download-progress`); tests record into a `Vec`.
pub type ProgressSink = Arc<dyn Fn(DownloadProgress) + Send + Sync>;

#[derive(Clone)]
pub struct DownloadManager {
    client: reqwest::Client,
    semaphore: Arc<Semaphore>,
    /// In-flight downloads by track id. A `std` mutex: the sync progress
    /// callback below updates it and must never hold a guard across an await.
    active: Arc<std::sync::Mutex<HashMap<String, DownloadTask>>>,
    emit: ProgressSink,
    /// The directory new downloads are written to. A `std` mutex, not a tokio
    /// one: every read is a short clone with no `await` inside the guard (the
    /// settings command swaps it while downloads may be reading it). An
    /// `Arc` so the setting applies to the state Tauri holds, not a copy.
    downloads_dir: Arc<std::sync::Mutex<PathBuf>>,
    /// The directory the app would use with no override — an application
    /// *cache* directory. Kept so "Reset to default" and the settings copy can
    /// name it, and so an override is recognisably an override.
    default_downloads_dir: PathBuf,
    max_cache_size: Arc<Mutex<i64>>,
    download_ttl_days: Arc<Mutex<u64>>,
}

/// The downloads-directory setting as the settings UI needs it: what is in use,
/// what the default would be, and whether they differ.
#[derive(Clone, Debug, serde::Serialize)]
pub struct DownloadsDirInfo {
    pub path: String,
    pub default_path: String,
    pub is_default: bool,
}

struct DownloadTask {
    bytes_downloaded: u64,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct DownloadProgress {
    pub track_id: String,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
}

#[derive(serde::Serialize)]
pub struct StorageUsage {
    pub cache_size_bytes: i64,
    pub track_count: i64,
}

/// Stable per-server directory segment (hex hash of server_id).
/// Files for different servers never collide; path stored in DB so hasher
/// stability across versions is not required.
fn server_dir_name(server_id: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    server_id.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// Builds a download path under a per-server subdir, rejecting track ids
/// that could escape downloads_dir (CWE-22).
fn safe_download_path(downloads_dir: &Path, server_id: &str, track_id: &str) -> AppResult<PathBuf> {
    if track_id.is_empty()
        || track_id.contains('/')
        || track_id.contains('\\')
        || track_id.contains("..")
    {
        return Err(AppError::Storage(format!("Invalid track id: {track_id}")));
    }
    Ok(downloads_dir
        .join(server_dir_name(server_id))
        .join(format!("{track_id}.mp3")))
}

/// Validate a user-chosen downloads directory before it is adopted.
///
/// The base directory is now user input, so it is checked here rather than at
/// the first download: it must be non-empty and **absolute** (a process's
/// working directory is not something a user can reason about, and a relative
/// path would silently resolve elsewhere on the next launch), and if something
/// already exists at the path it must be a directory. The traversal guard that
/// matters — the untrusted `track_id` in `safe_download_path` — is unchanged and
/// still applies under any base.
fn validate_downloads_dir(path: &str) -> AppResult<PathBuf> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(AppError::Storage(
            "downloads directory must not be empty".to_string(),
        ));
    }
    let dir = Path::new(trimmed);
    if !dir.is_absolute() {
        return Err(AppError::Storage(format!(
            "downloads directory must be an absolute path: {trimmed}"
        )));
    }
    if dir.exists() && !dir.is_dir() {
        return Err(AppError::Storage(format!(
            "downloads directory is an existing file: {trimmed}"
        )));
    }
    Ok(dir.to_path_buf())
}

/// Create the directory if needed and, on Unix, restrict it to the owner —
/// the same posture `ensure_downloads_dir` takes for the default.
fn prepare_downloads_dir(dir: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dir)
        .map_err(|e| AppError::Storage(format!("could not create {}: {e}", dir.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// The one HTTP client every download uses — production and tests share it,
/// so the configuration under test is the shipped one.
fn build_client() -> reqwest::Client {
    #[allow(clippy::expect_used)]
    reqwest::Client::builder()
        .timeout(Duration::from_secs(300)) // 5 min for large files
        .connect_timeout(Duration::from_secs(10))
        // Same-host redirect only (SSRF hardening), max 3 hops.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > 3 {
                return attempt.error("too many redirects");
            }
            // previous()[0] is the original request URL (origin host).
            let origin_host = attempt
                .previous()
                .first()
                .and_then(|u| u.host_str())
                .map(|s| s.to_string());
            let next_host = attempt.url().host_str().map(|s| s.to_string());
            match (origin_host, next_host) {
                (Some(a), Some(b)) if a == b => attempt.follow(),
                _ => attempt.error("cross-host redirect blocked"),
            }
        }))
        .build()
        .expect("Failed to create HTTP client")
}

impl DownloadManager {
    pub fn new(app_handle: tauri::AppHandle) -> Self {
        // Default to an application *cache* directory. That is a deliberate
        // choice with a consequence the settings UI states: a cache directory
        // is one the OS (or a cleaner) may remove, so an offline download kept
        // under it can vanish. The user-facing fix is the override below.
        let default_downloads_dir = app_handle
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("downloads");

        let handle = app_handle.clone();
        let emit: ProgressSink = Arc::new(move |progress| {
            let _ = handle.emit("download-progress", progress);
        });

        Self {
            client: build_client(),
            semaphore: Arc::new(Semaphore::new(DEFAULT_MAX_CONCURRENT)),
            active: Arc::new(std::sync::Mutex::new(HashMap::new())),
            emit,
            downloads_dir: Arc::new(std::sync::Mutex::new(default_downloads_dir.clone())),
            default_downloads_dir,
            max_cache_size: Arc::new(Mutex::new(DEFAULT_MAX_CACHE_SIZE)),
            download_ttl_days: Arc::new(Mutex::new(DEFAULT_DOWNLOAD_TTL_DAYS)),
        }
    }

    /// Test constructor: explicit downloads dir + progress sink, no Tauri
    /// handle (this crate has no `tauri` test feature to build one).
    #[cfg(test)]
    pub fn for_test(downloads_dir: PathBuf, emit: ProgressSink) -> Self {
        Self {
            client: build_client(),
            semaphore: Arc::new(Semaphore::new(DEFAULT_MAX_CONCURRENT)),
            active: Arc::new(std::sync::Mutex::new(HashMap::new())),
            emit,
            default_downloads_dir: downloads_dir.clone(),
            downloads_dir: Arc::new(std::sync::Mutex::new(downloads_dir)),
            max_cache_size: Arc::new(Mutex::new(DEFAULT_MAX_CACHE_SIZE)),
            download_ttl_days: Arc::new(Mutex::new(DEFAULT_DOWNLOAD_TTL_DAYS)),
        }
    }

    /// The directory in use right now (a short clone; no lock held across call).
    pub fn current_downloads_dir(&self) -> PathBuf {
        self.downloads_dir
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The directory in use, the default, and whether an override is active.
    pub fn downloads_dir_info(&self) -> DownloadsDirInfo {
        let path = self.current_downloads_dir();
        DownloadsDirInfo {
            is_default: path == self.default_downloads_dir,
            path: path.to_string_lossy().into_owned(),
            default_path: self.default_downloads_dir.to_string_lossy().into_owned(),
        }
    }

    /// Validate, create and adopt a user-chosen downloads directory. Existing
    /// downloads keep their recorded absolute paths, so changing this does not
    /// move or orphan anything already on disk — only new files land here.
    pub fn set_downloads_dir(&self, path: &str) -> AppResult<PathBuf> {
        let dir = validate_downloads_dir(path)?;
        prepare_downloads_dir(&dir)?;
        *self.downloads_dir.lock().unwrap_or_else(|e| e.into_inner()) = dir.clone();
        Ok(dir)
    }

    /// Persist + apply a downloads-directory override.
    pub async fn configure_downloads_dir(
        &self,
        path: &str,
        conn: &std::sync::Mutex<Connection>,
    ) -> AppResult<()> {
        let dir = self.set_downloads_dir(path)?;
        Self::with_conn(conn, |c| {
            write_app_setting(c, KEY_DOWNLOADS_DIR, &dir.to_string_lossy())
        })?;
        Ok(())
    }

    /// Drop any override: back to the default directory and forget the setting.
    pub async fn reset_downloads_dir(&self, conn: &std::sync::Mutex<Connection>) -> AppResult<()> {
        *self.downloads_dir.lock().unwrap_or_else(|e| e.into_inner()) =
            self.default_downloads_dir.clone();
        Self::with_conn(conn, |c| delete_app_setting(c, KEY_DOWNLOADS_DIR))?;
        Ok(())
    }

    /// Download one track into `dest_path`, resuming a sibling `.part` file
    /// where the server supports it (ticket 15). Progress is throttled inside
    /// [`fetch_to_path`] and forwarded through the sink after updating the
    /// `active` map; the `active` entry is dropped on every exit path.
    pub async fn download_track(
        &self,
        auth: &AuthConfig,
        track_id: &str,
        dest_path: PathBuf,
    ) -> AppResult<()> {
        let permit = self
            .semaphore
            .clone()
            .acquire_owned()
            .await
            .map_err(|e| AppError::System(e.to_string()))?;

        let url = format!(
            "{}&id={}",
            build_url(auth, "download"),
            urlencoding::encode(track_id)
        );

        {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            active.insert(
                track_id.to_string(),
                DownloadTask {
                    bytes_downloaded: 0,
                },
            );
        }

        // One sync callback keeps `active` current and forwards to the sink
        // (the production sink emits the Tauri event).
        let emit = self.emit.clone();
        let active = self.active.clone();
        let track_id_key = track_id.to_string();
        let mut on_progress = move |progress: DownloadProgress| {
            {
                let mut active = active.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(task) = active.get_mut(&track_id_key) {
                    task.bytes_downloaded = progress.bytes_downloaded;
                }
            }
            (emit)(progress);
        };

        let result =
            fetch_to_path(&self.client, &url, track_id, &dest_path, &mut on_progress).await;

        {
            let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
            active.remove(track_id);
        }
        drop(permit);
        result
    }

    pub fn ensure_downloads_dir(&self) -> AppResult<()> {
        prepare_downloads_dir(&self.current_downloads_dir())
    }

    /// Startup + periodic sweep of partial downloads (ticket 15):
    /// - legacy `.download` partials (pre-resume) are always deleted —
    ///   nothing can resume them;
    /// - `.part` partials older than the configured TTL are deleted (a fresh
    ///   partial belongs to a download that may still be running);
    /// - finished files are never touched.
    ///
    /// The only cross-path hazard is a partial that outlives the TTL while
    /// its download is still writing (≥1 day of no progress) — the sweep
    /// would unlink it and the download would fail on rename. Acceptable.
    pub async fn cleanup_orphaned_files(&self) -> AppResult<()> {
        let ttl_days = *self.download_ttl_days.lock().await;
        let stale_after = Duration::from_secs(ttl_days * 86_400);
        let current = self.current_downloads_dir();
        sweep_partial_files(&current, stale_after)?;
        // An override leaves the default directory behind; a `.part` stranded
        // there by the switch would otherwise never be swept (finished files are
        // recorded absolutely, so only partials are at risk).
        if current != self.default_downloads_dir {
            sweep_partial_files(&self.default_downloads_dir, stale_after)?;
        }
        Ok(())
    }

    /// Evict cached tracks when the total cache size exceeds the configured
    /// maximum. The cap is **global** (summed across every server); each row's
    /// delete stays scoped to its own `(server_id, track_id)`.
    ///
    /// Call this only **after** a download's completion bookkeeping has been
    /// committed, so the active download's row/file is never removed before
    /// it is recorded.
    ///
    /// Eviction failures are logged with `tracing` and swallowed — the return
    /// type is `()` by construction, so a failed eviction can never turn an
    /// already-successful download into an error.
    pub async fn evict_if_needed(&self, conn: &std::sync::Mutex<Connection>) {
        let max_size = self.get_max_cache_size().await;
        evict_cache_quietly(conn, max_size).await;
    }

    /// Set the configured maximum cache size and immediately enforce the new
    /// limit by running eviction (failures logged + swallowed, as in
    /// `evict_if_needed`). The Settings command persists first via
    /// `configure_max_cache_size`; this method applies the in-memory value.
    pub async fn set_max_cache_size(&self, max_size: i64, conn: &std::sync::Mutex<Connection>) {
        set_max_cache_size_and_evict(&self.max_cache_size, max_size, conn).await;
    }

    pub async fn get_max_cache_size(&self) -> i64 {
        let size = self.max_cache_size.lock().await;
        *size
    }

    /// Configured download TTL in days (hydrated from `sync_state` at
    /// startup; default [`DEFAULT_DOWNLOAD_TTL_DAYS`]).
    pub async fn get_download_ttl_days(&self) -> u64 {
        *self.download_ttl_days.lock().await
    }

    /// Persist + apply a new cache cap (ticket 15: configurable in Settings),
    /// then enforce it immediately by evicting down to the new limit.
    pub async fn configure_max_cache_size(
        &self,
        max_size: i64,
        conn: &std::sync::Mutex<Connection>,
    ) -> AppResult<()> {
        if max_size <= 0 {
            return Err(AppError::System(format!(
                "max cache size must be positive, got {max_size}"
            )));
        }
        Self::with_conn(conn, |c| {
            write_app_setting(c, KEY_MAX_CACHE_SIZE, &max_size.to_string())
        })?;
        self.set_max_cache_size(max_size, conn).await;
        Ok(())
    }

    /// Persist + apply a new download TTL, then sweep everything already
    /// past it so the new limit takes effect right away.
    pub async fn configure_download_ttl(
        &self,
        ttl_days: u64,
        conn: &std::sync::Mutex<Connection>,
    ) -> AppResult<()> {
        if !(MIN_DOWNLOAD_TTL_DAYS..=MAX_DOWNLOAD_TTL_DAYS).contains(&ttl_days) {
            return Err(AppError::System(format!(
                "download TTL must be {MIN_DOWNLOAD_TTL_DAYS}..={MAX_DOWNLOAD_TTL_DAYS} days, got {ttl_days}"
            )));
        }
        Self::with_conn(conn, |c| {
            write_app_setting(c, KEY_DOWNLOAD_TTL_DAYS, &ttl_days.to_string())
        })?;
        *self.download_ttl_days.lock().await = ttl_days;
        cleanup_expired_downloads(conn, ttl_days)?;
        Ok(())
    }

    /// Restore the persisted cap/TTL after a restart (startup task). Invalid
    /// or corrupt stored values fall back to the defaults. Ends with one
    /// eviction pass so a cap persisted smaller than the current cache
    /// applies even before any download runs.
    pub async fn hydrate_settings(&self, conn: &std::sync::Mutex<Connection>) -> AppResult<()> {
        let (max_size, ttl_days, downloads_dir) = Self::with_conn(conn, |c| {
            Ok((
                read_app_setting(c, KEY_MAX_CACHE_SIZE)?,
                read_app_setting(c, KEY_DOWNLOAD_TTL_DAYS)?,
                read_app_setting(c, KEY_DOWNLOADS_DIR)?,
            ))
        })?;

        if let Some(raw) = max_size {
            match raw.parse::<i64>() {
                Ok(v) if v > 0 => *self.max_cache_size.lock().await = v,
                _ => {
                    tracing::warn!(target: "download", "ignoring invalid persisted max cache size")
                }
            }
        }
        if let Some(raw) = ttl_days {
            match raw.parse::<u64>() {
                Ok(v) if (MIN_DOWNLOAD_TTL_DAYS..=MAX_DOWNLOAD_TTL_DAYS).contains(&v) => {
                    *self.download_ttl_days.lock().await = v;
                }
                _ => tracing::warn!(target: "download", "ignoring invalid persisted download TTL"),
            }
        }

        // A persisted downloads directory may be gone (a removable drive) or
        // still be a file; either way, fall back to the default rather than
        // failing every future download against a directory that cannot exist.
        if let Some(raw) = downloads_dir {
            if let Err(error) = self.set_downloads_dir(&raw) {
                tracing::warn!(
                    target: "download",
                    "ignoring persisted downloads directory: {error}"
                );
            }
        }

        self.evict_if_needed(conn).await;
        Ok(())
    }

    /// Sweep completed downloads older than the configured TTL now. The
    /// startup task repeats this every [`TTL_SWEEP_INTERVAL`]; the
    /// `cleanup_downloads` command exposes it on demand.
    pub async fn cleanup_expired(&self, conn: &std::sync::Mutex<Connection>) -> AppResult<u64> {
        let ttl_days = *self.download_ttl_days.lock().await;
        cleanup_expired_downloads(conn, ttl_days)
    }

    /// Acquire a connection lock, run the closure, return the result.
    fn with_conn<F, T>(conn: &std::sync::Mutex<Connection>, f: F) -> AppResult<T>
    where
        F: FnOnce(&Connection) -> AppResult<T>,
    {
        let conn = conn.lock().map_err(|e| AppError::System(e.to_string()))?;
        f(&conn)
    }

    /// Download a single track and record it in the DB.
    /// Derives file extension from the response Content-Type header,
    /// falling back to .mp3 for missing or unsupported types.
    pub async fn download_track_recorded(
        &self,
        auth: &AuthConfig,
        track_id: &str,
        conn: &std::sync::Mutex<Connection>,
    ) -> AppResult<()> {
        let server_id = auth.server_id();
        let dest_path = safe_download_path(&self.current_downloads_dir(), &server_id, track_id)?;
        if let Some(parent) = dest_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| AppError::Storage(e.to_string()))?;
        }
        self.download_track(auth, track_id, dest_path.clone())
            .await?;

        let file_size = std::fs::metadata(&dest_path)
            .map(|m| m.len() as i64)
            .unwrap_or(0);

        Self::with_conn(conn, |c| {
            update_download_status(
                c,
                &server_id,
                track_id,
                "completed",
                &dest_path.to_string_lossy(),
                file_size,
            )
        })?;

        // Completion bookkeeping is committed above, so — and only so — may
        // eviction now consider this download's row and file. Eviction
        // failures are logged and swallowed inside `evict_if_needed`, so a
        // completed download is never reported as failed.
        self.evict_if_needed(conn).await;
        Ok(())
    }

    /// Download all tracks in an album, skipping already-downloaded ones.
    ///
    /// Eviction runs inside `download_track_recorded` after each track's
    /// completion bookkeeping, so a successful album download is covered too
    /// (the just-committed track is always the newest LRU candidate, never
    /// the first victim) and the cache cannot overshoot the cap by more than
    /// one track per step.
    ///
    /// Ticket 15: pending tracks download `ALBUM_DOWNLOAD_CONCURRENCY` at a
    /// time instead of one by one. The first failure aborts the batch —
    /// in-flight `.part` files stay on disk and resume on retry. On success
    /// every pending track was recorded, so the id list is returned in
    /// album-track order (no completion-order shuffle for the UI).
    pub async fn download_album_recorded(
        &self,
        auth: &AuthConfig,
        album_id: &str,
        conn: &std::sync::Mutex<Connection>,
    ) -> AppResult<Vec<String>> {
        let server_id = auth.server_id();
        // One batch read replaces the previous per-track `is_track_downloaded`
        // round trips: every album track not yet recorded as completed.
        let pending: Vec<String> = Self::with_conn(conn, |c| {
            let mut stmt = c.prepare(
                "SELECT t.id FROM tracks t
                 WHERE t.server_id = ?1 AND t.album_id = ?2
                   AND NOT EXISTS (
                       SELECT 1 FROM track_downloads d
                       WHERE d.server_id = t.server_id AND d.track_id = t.id
                         AND d.status = 'completed')
                 ORDER BY t.rowid",
            )?;
            let ids: Vec<String> = stmt
                .query_map(rusqlite::params![server_id, album_id], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ids)
        })?;

        // `async move` owns the cloned id, so the closure's output does not
        // borrow its argument — without that, rustc cannot give this closure
        // the higher-ranked `Fn` impl Tauri's command macro demands.
        let mut stream =
            futures_util::stream::iter(pending.iter().cloned().map(|track_id| async move {
                self.download_track_recorded(auth, &track_id, conn).await
            }))
            .buffer_unordered(ALBUM_DOWNLOAD_CONCURRENCY);

        while let Some(result) = stream.next().await {
            // First failure drops the rest of the stream: their permits are
            // released on drop and their partial files stay resumable.
            result?;
        }
        drop(stream); // release the borrow of `pending` before returning it
        Ok(pending)
    }

    /// Get all downloaded tracks, optionally re-sorted (allowlisted —
    /// ticket 31).
    pub fn get_all_downloaded(
        conn: &std::sync::Mutex<Connection>,
        server_id: &str,
        sort_by: Option<&str>,
        sort_dir: Option<&str>,
    ) -> AppResult<Vec<DownloadedTrack>> {
        Self::with_conn(conn, |c| {
            get_downloaded_tracks(c, server_id, sort_by, sort_dir)
        })
    }

    /// Delete a downloaded file and its DB record (active server only).
    pub fn delete_download_file(
        conn: &std::sync::Mutex<Connection>,
        server_id: &str,
        track_id: &str,
    ) -> AppResult<()> {
        Self::with_conn(conn, |c| {
            let file_path: Option<String> = c
                .query_row(
                    "SELECT file_path FROM track_downloads WHERE server_id = ?1 AND track_id = ?2",
                    rusqlite::params![server_id, track_id],
                    |row| row.get(0),
                )
                .ok();
            if let Some(path) = file_path {
                let _ = std::fs::remove_file(&path);
            }
            remove_download(c, server_id, track_id)
        })
    }

    /// Clear the cache of ONE server: delete its files + DB records.
    /// Other servers' rows and files are untouched (download files already
    /// live in per-server directories via `safe_download_path`).
    pub fn clear_server_cache(
        conn: &std::sync::Mutex<Connection>,
        server_id: &str,
    ) -> AppResult<()> {
        Self::with_conn(conn, |c| {
            let mut stmt =
                c.prepare("SELECT file_path FROM track_downloads WHERE server_id = ?1")?;
            let paths: Vec<String> = stmt
                .query_map(rusqlite::params![server_id], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);
            for path in paths {
                let _ = std::fs::remove_file(path);
            }
            c.execute(
                "DELETE FROM track_downloads WHERE server_id = ?1",
                rusqlite::params![server_id],
            )?;
            Ok(())
        })
    }

    /// Clear all cache across every server: delete files + DB records.
    /// Used by the global wipe (`wipe_all_data`), NOT by the per-server
    /// `clear_cache` command.
    pub fn clear_all_cache(conn: &std::sync::Mutex<Connection>) -> AppResult<()> {
        Self::with_conn(conn, |c| {
            let mut stmt = c.prepare("SELECT file_path FROM track_downloads")?;
            let paths: Vec<String> = stmt
                .query_map([], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);
            for path in paths {
                let _ = std::fs::remove_file(path);
            }
            c.execute("DELETE FROM track_downloads", [])?;
            Ok(())
        })
    }

    /// Storage usage of ONE server (active server for the settings UI).
    pub fn storage_usage(
        conn: &std::sync::Mutex<Connection>,
        server_id: &str,
    ) -> AppResult<StorageUsage> {
        Self::with_conn(conn, |c| {
            let cache_size: i64 = c.query_row(
                "SELECT COALESCE(SUM(file_size), 0) FROM track_downloads
                 WHERE server_id = ?1 AND status = 'completed'",
                rusqlite::params![server_id],
                |row| row.get(0),
            )?;
            let track_count: i64 = c.query_row(
                "SELECT COUNT(*) FROM track_downloads
                 WHERE server_id = ?1 AND status = 'completed'",
                rusqlite::params![server_id],
                |row| row.get(0),
            )?;
            Ok(StorageUsage {
                cache_size_bytes: cache_size,
                track_count,
            })
        })
    }
}

/// Download `url` into `dest_path`, resuming the sibling `.part` file when
/// the server honours `Range` (ticket 15):
///
/// - partial present → `Range: bytes=<len>-`; `206` appends, `200` restarts
///   from zero (server ignored the range), `416` deletes the partial and
///   retries once without a range;
/// - progress goes through `on_progress`: one forced event before the body,
///   then at most one per [`PROGRESS_INTERVAL`] (≤10 Hz), then one forced
///   final event after the rename so the UI always lands on 100%;
/// - the partial is flushed and closed before the rename, both files are
///   owner-only (unix).
async fn fetch_to_path(
    client: &reqwest::Client,
    url: &str,
    track_id: &str,
    dest_path: &Path,
    on_progress: &mut (dyn FnMut(DownloadProgress) + Send),
) -> AppResult<()> {
    let part_path = dest_path.with_extension(PART_EXTENSION);
    let mut existing = fs::metadata(&part_path).await.map_or(0, |m| m.len());
    let mut retried_416 = false;

    loop {
        let mut request = client.get(url);
        if existing > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={existing}-"));
        }
        let response = request.send().await?;
        let status = response.status();

        // Stale partial (or a range the server will not accept): drop it and
        // fetch the whole file once, without a Range header.
        if status.as_u16() == 416 && existing > 0 && !retried_416 {
            drop(response);
            let _ = fs::remove_file(&part_path).await;
            existing = 0;
            retried_416 = true;
            continue;
        }
        if !status.is_success() {
            return Err(AppError::Network(format!(
                "download failed with HTTP status {status}"
            )));
        }

        // `206` resumes at the partial's length; any other success (a `200`
        // answer to a Range request included) restarts from byte zero.
        let resumed = status.as_u16() == 206;
        let start = if resumed { existing } else { 0 };
        let total_bytes = if resumed {
            content_range_total(response.headers())
        } else {
            response.content_length().unwrap_or(0)
        };

        let mut file = if resumed {
            fs::OpenOptions::new().append(true).open(&part_path).await?
        } else {
            fs::File::create(&part_path).await?
        };
        set_owner_only(&part_path);

        on_progress(DownloadProgress {
            track_id: track_id.to_string(),
            bytes_downloaded: start,
            total_bytes,
        });
        let mut last_emit = Instant::now();

        let mut downloaded = start;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            if last_emit.elapsed() >= PROGRESS_INTERVAL {
                last_emit = Instant::now();
                on_progress(DownloadProgress {
                    track_id: track_id.to_string(),
                    bytes_downloaded: downloaded,
                    total_bytes,
                });
            }
        }
        file.flush().await?;
        drop(file); // close the partial before renaming it away

        fs::rename(&part_path, dest_path).await?;
        set_owner_only(dest_path);

        // Forced final event: the last chunk may have arrived inside the
        // throttle window, and the UI must still land on 100%.
        on_progress(DownloadProgress {
            track_id: track_id.to_string(),
            bytes_downloaded: downloaded,
            total_bytes,
        });
        return Ok(());
    }
}

/// Total size from a `Content-Range: bytes <start>-<end>/<total>` header,
/// `0` when the server omitted or malformed it (progress total unknown).
fn content_range_total(headers: &reqwest::header::HeaderMap) -> u64 {
    headers
        .get(reqwest::header::CONTENT_RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit_once('/').map(|(_, total)| total))
        .and_then(|total| total.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Owner-only permissions on a download file (unix; best-effort, like every
/// other permission set in this module).
fn set_owner_only(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Recursively sweep the downloads dir: legacy `.download` partials are
/// always deleted, `.part` partials older than `stale_after` are deleted,
/// everything else (finished files, fresh partials) is left alone.
fn sweep_partial_files(dir: &Path, stale_after: Duration) -> AppResult<()> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        // Nothing to sweep before the first run creates the directory.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(AppError::Storage(e.to_string())),
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sweep_partial_files(&path, stale_after)?;
            continue;
        }
        match path.extension().and_then(|e| e.to_str()) {
            Some(LEGACY_PARTIAL_EXTENSION) => {
                let _ = std::fs::remove_file(&path);
            }
            Some(PART_EXTENSION) => {
                // Unreadable mtime counts as stale: it is not an active,
                // well-behaved partial.
                let stale = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_none_or(|age| age > stale_after);
                if stale {
                    let _ = std::fs::remove_file(&path);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Reserved `sync_state` scope for app-wide (not per-server) settings. It
/// can never collide with a real server id — those always contain `::` —
/// and `backfill_legacy_server_id` only claims the empty scope. Accepted
/// consequence: `wipe_all_data` clears `sync_state`, so Delete All Data
/// resets the configured cap, TTL and downloads directory to their defaults
/// **on the next hydration** — the live `DownloadManager` keeps the values it
/// is holding until then, exactly as it already did for the cap and TTL.
const APP_SETTINGS_SCOPE: &str = "__app__";
const KEY_MAX_CACHE_SIZE: &str = "max_cache_size_bytes";
const KEY_DOWNLOAD_TTL_DAYS: &str = "download_ttl_days";
/// A user-chosen downloads directory. Absent = use the default cache dir.
const KEY_DOWNLOADS_DIR: &str = "downloads_dir";

fn read_app_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    let value = conn.query_row(
        "SELECT value FROM sync_state WHERE server_id = ?1 AND key = ?2",
        rusqlite::params![APP_SETTINGS_SCOPE, key],
        |row| row.get::<_, Option<String>>(0),
    );
    match value {
        Ok(value) => Ok(value),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn write_app_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (server_id, key, value) VALUES (?1, ?2, ?3)",
        rusqlite::params![APP_SETTINGS_SCOPE, key, value],
    )?;
    Ok(())
}

fn delete_app_setting(conn: &Connection, key: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM sync_state WHERE server_id = ?1 AND key = ?2",
        rusqlite::params![APP_SETTINGS_SCOPE, key],
    )?;
    Ok(())
}

/// TTL sweep (ticket 15): delete completed downloads older than `ttl_days`,
/// in batches of [`EVICTION_BATCH_SIZE`] so the writer lock is never held
/// long. A row whose file cannot be unlinked (other than "already gone") is
/// kept for the next sweep rather than losing track of it, and the sweep
/// stops as soon as a whole batch makes no progress.
pub fn cleanup_expired_downloads(
    conn: &std::sync::Mutex<Connection>,
    ttl_days: u64,
) -> AppResult<u64> {
    let modifier = format!("-{ttl_days} days");
    let mut removed_total = 0u64;

    loop {
        let expired: Vec<(String, String, String)> = DownloadManager::with_conn(conn, |c| {
            let mut stmt = c.prepare(
                "SELECT server_id, track_id, file_path FROM track_downloads
                 WHERE status = 'completed' AND downloaded_at < datetime('now', ?1)
                 ORDER BY rowid LIMIT ?2",
            )?;
            let rows = stmt
                .query_map(rusqlite::params![modifier, EVICTION_BATCH_SIZE], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })?;
        if expired.is_empty() {
            break;
        }

        let mut removed = 0u64;
        for (server_id, track_id, file_path) in &expired {
            match std::fs::remove_file(file_path) {
                Ok(()) => {}
                // Already gone: the bytes are off disk, drop the stale row.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    // Never log file paths here (they reveal the local
                    // library layout); keep the row so the file stays tracked.
                    tracing::warn!(target: "download", error = %e, track_id = %track_id, "TTL sweep could not remove file; keeping its DB row");
                    continue;
                }
            }
            DownloadManager::with_conn(conn, |c| remove_download(c, server_id, track_id))?;
            removed += 1;
        }
        removed_total += removed;
        if removed == 0 {
            break; // every remaining row is stuck; retry next sweep
        }
    }
    Ok(removed_total)
}

/// Core cache eviction (CS-2A).
///
/// Enforces the **global** cache cap: when the summed size of all completed
/// downloads (across every server) exceeds `max_size`, least-recently-used
/// entries are removed until usage falls back to 90% of the cap (the margin
/// avoids re-evicting on every subsequent download).
///
/// Locking discipline: the `std::sync::Mutex<Connection>` guard is only ever
/// held in short synchronous phases — (1) read the cache size, (2) select a
/// batch of LRU rows, (3) drop each removed row. File IO runs with no guard
/// held, so no guard is ever held across an `.await` (that would make the
/// future non-`Send` and fail to compile inside `#[tauri::command] async fn`).
/// `Self::with_conn` acquires and releases the guard synchronously.
///
/// Every row is deleted with `remove_download`, which is scoped to its own
/// `(server_id, track_id)`: unrelated servers' rows are never touched even
/// though the cap itself is global.
async fn evict_cache_to_limit(conn: &std::sync::Mutex<Connection>, max_size: i64) -> AppResult<()> {
    let current_size = DownloadManager::with_conn(conn, get_cache_size)?;
    if current_size <= max_size {
        return Ok(());
    }

    // Trim to 90% of the cap so consecutive downloads do not each trigger a
    // full eviction pass.
    let target_size = (max_size as f64 * 0.9) as i64;
    let mut bytes_to_evict = current_size - target_size;

    while bytes_to_evict > 0 {
        // (2) Short guard: select the next LRU batch (owned data), release.
        let tracks = DownloadManager::with_conn(conn, |c| {
            get_lru_tracks_for_eviction(c, EVICTION_BATCH_SIZE)
        })?;
        if tracks.is_empty() {
            break;
        }

        let mut removed = 0usize;
        for track in &tracks {
            if bytes_to_evict <= 0 {
                break;
            }

            // File IO with no DB guard held.
            let file_gone = match fs::remove_file(&track.file_path).await {
                Ok(()) => true,
                // Already gone: the bytes are off disk, so drop the stale row.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
                Err(e) => {
                    // Never log file paths here (they reveal the local
                    // library layout); keep the row so the file stays tracked.
                    tracing::warn!(target: "download", error = %e, track_id = %track.track_id, "eviction could not remove file; keeping its DB row");
                    false
                }
            };
            if !file_gone {
                continue;
            }

            // (3) Short guard: scoped delete of exactly this
            // (server_id, track_id) — other servers are never affected.
            DownloadManager::with_conn(conn, |c| {
                remove_download(c, &track.server_id, &track.track_id)
            })?;
            removed += 1;
            bytes_to_evict -= track.file_size;
        }

        if removed == 0 {
            // No candidate could be removed (all files stuck): stop instead
            // of spinning over the same rows forever.
            break;
        }
    }

    Ok(())
}

/// Runs `evict_cache_to_limit`, logging and swallowing any failure.
///
/// CS-2A requirement: a failed eviction must never turn an already-successful
/// download into an error. Failures are reported via `tracing` (no file
/// paths, no credentials/URLs) and the caller receives a plain `()` — the
/// download result is unaffected by construction.
async fn evict_cache_quietly(conn: &std::sync::Mutex<Connection>, max_size: i64) {
    if let Err(e) = evict_cache_to_limit(conn, max_size).await {
        tracing::warn!(target: "download", error = %e, "cache eviction failed; ignored (download result is unaffected)");
    }
}

/// Sets the configured maximum cache size, then immediately enforces the new
/// limit by running eviction. Failures are logged and swallowed exactly as in
/// `evict_cache_quietly`. The guard on `limit` is dropped before eviction
/// runs (no lock held across `.await`).
async fn set_max_cache_size_and_evict(
    limit: &tokio::sync::Mutex<i64>,
    max_size: i64,
    conn: &std::sync::Mutex<Connection>,
) {
    *limit.lock().await = max_size;
    evict_cache_quietly(conn, max_size).await;
}

pub fn update_download_status(
    conn: &Connection,
    server_id: &str,
    track_id: &str,
    status: &str,
    file_path: &str,
    file_size: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT OR REPLACE INTO track_downloads (server_id, track_id, file_path, file_size, downloaded_at, status)
         VALUES (?1, ?2, ?3, ?4, datetime('now'), ?5)",
        rusqlite::params![server_id, track_id, file_path, file_size, status],
    )?;
    Ok(())
}

pub fn remove_download(conn: &Connection, server_id: &str, track_id: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM track_downloads WHERE server_id = ?1 AND track_id = ?2",
        rusqlite::params![server_id, track_id],
    )?;
    Ok(())
}

pub fn is_track_downloaded(conn: &Connection, server_id: &str, track_id: &str) -> AppResult<bool> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM track_downloads WHERE server_id = ?1 AND track_id = ?2 AND status = 'completed')",
        rusqlite::params![server_id, track_id],
        |row| row.get(0),
    )?;
    Ok(exists)
}

/// Default downloads order: newest download first (matches the frontend's
/// `DOWNLOAD_SORT_DEFAULT`, `downloaded desc`).
pub(crate) const DOWNLOADED_DEFAULT_ORDER: &str = "td.downloaded_at DESC";

/// List SQL for downloaded tracks (`td` = `track_downloads`, `t` = `tracks`
/// join aliases). `order` is an allowlisted body from
/// [`crate::queries::sort`] (or [`DOWNLOADED_DEFAULT_ORDER`]) — never caller
/// text.
pub(crate) fn downloaded_tracks_sql(order: &str) -> String {
    format!(
        "SELECT td.track_id, t.title, t.artist, t.album, td.file_path, td.file_size, td.downloaded_at
         FROM track_downloads td
         JOIN tracks t ON t.server_id = td.server_id AND td.track_id = t.id
         WHERE td.server_id = ?1 AND td.status = 'completed'
         ORDER BY {order}"
    )
}

pub fn get_downloaded_tracks(
    conn: &Connection,
    server_id: &str,
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
) -> AppResult<Vec<DownloadedTrack>> {
    let order =
        crate::queries::sort::order_by(crate::queries::sort::DOWNLOAD_KEYS, sort_by, sort_dir)?
            .unwrap_or_else(|| DOWNLOADED_DEFAULT_ORDER.into());
    let sql = downloaded_tracks_sql(&order);

    let mut stmt = conn.prepare(&sql)?;

    let tracks = stmt
        .query_map(rusqlite::params![server_id], |row| {
            Ok(DownloadedTrack {
                track_id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                album: row.get(3)?,
                file_path: row.get(4)?,
                file_size: row.get(5)?,
                downloaded_at: row.get(6)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(tracks)
}

pub fn get_cache_size(conn: &Connection) -> AppResult<i64> {
    let size: i64 = conn.query_row(
        "SELECT COALESCE(SUM(file_size), 0) FROM track_downloads WHERE status = 'completed'",
        [],
        |row| row.get(0),
    )?;
    Ok(size)
}

/// LRU eviction is a global cache policy (cross-server), but each row keeps
/// its server_id so the per-row delete stays correctly scoped.
///
/// Ordering: `last_played_at ASC NULLS FIRST` is the documented primary key
/// (never-played is coldest). `last_played_at` is written by no production
/// code today, so every row is NULL in practice — without a tiebreaker the
/// order would be arbitrary and the track just downloaded could be picked
/// first. `downloaded_at ASC` makes the never-played case deterministic:
/// oldest download evicted first, newest (the just-committed track) last.
/// `rowid ASC` breaks remaining ties between rows committed within the same
/// `datetime('now')` second.
pub fn get_lru_tracks_for_eviction(conn: &Connection, count: i64) -> AppResult<Vec<LruTrack>> {
    let mut stmt = conn.prepare(
        "SELECT server_id, track_id, file_path, file_size
         FROM track_downloads
         WHERE status = 'completed'
         ORDER BY last_played_at ASC NULLS FIRST, downloaded_at ASC, rowid ASC
         LIMIT ?1",
    )?;

    let tracks = stmt
        .query_map(rusqlite::params![count], |row| {
            Ok(LruTrack {
                server_id: row.get(0)?,
                track_id: row.get(1)?,
                file_path: row.get(2)?,
                file_size: row.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(tracks)
}

#[derive(serde::Serialize)]
pub struct DownloadedTrack {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub file_path: String,
    pub file_size: i64,
    pub downloaded_at: String,
}

#[derive(serde::Serialize)]
pub struct LruTrack {
    pub server_id: String,
    pub track_id: String,
    pub file_path: String,
    pub file_size: i64,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;
    use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
    use std::net::SocketAddr;

    #[test]
    fn test_safe_download_path_rejects_traversal() {
        let dir = PathBuf::from("/cache/downloads");
        assert!(safe_download_path(&dir, "srv", "../evil").is_err());
        assert!(safe_download_path(&dir, "srv", "a/b").is_err());
        assert!(safe_download_path(&dir, "srv", "a\\b").is_err());
        assert!(safe_download_path(&dir, "srv", "..").is_err());
        assert!(safe_download_path(&dir, "srv", "").is_err());
        assert_eq!(
            safe_download_path(&dir, "srv", "t1").unwrap(),
            dir.join(server_dir_name("srv")).join("t1.mp3")
        );
        assert_eq!(
            safe_download_path(&dir, "srv", "123-abc_DEF").unwrap(),
            dir.join(server_dir_name("srv")).join("123-abc_DEF.mp3")
        );
    }

    /// The base directory is user input now, so it is validated before it is
    /// adopted — and the traversal guard on the untrusted `track_id` under it is
    /// unchanged.
    #[test]
    fn test_validate_downloads_dir_rules() {
        assert!(validate_downloads_dir("").is_err(), "empty is not a folder");
        assert!(
            validate_downloads_dir("   ").is_err(),
            "whitespace is not a folder"
        );
        assert!(
            validate_downloads_dir("relative/downloads").is_err(),
            "a relative path would resolve differently on the next launch"
        );

        let dir = temp_downloads_dir("validate");
        let ok = dir.to_string_lossy().into_owned();
        assert_eq!(validate_downloads_dir(&ok).unwrap(), dir);
        assert_eq!(
            validate_downloads_dir(&format!("  {ok}  ")).unwrap(),
            dir,
            "surrounding whitespace is trimmed, not fatal"
        );

        // A path that is an existing *file* is rejected rather than adopted.
        let file = dir.join("not-a-dir");
        std::fs::write(&file, b"x").unwrap();
        assert!(
            validate_downloads_dir(file.to_str().unwrap()).is_err(),
            "an existing file is not a downloads folder"
        );

        // ...and the traversal guard still holds under any base.
        assert!(safe_download_path(&dir, "srv", "../escape").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The review's finding: the default is an application *cache* directory,
    /// so an offline download kept there can be cleared by the OS. An override
    /// must move new files, survive a restart, and be reversible — while
    /// leaving already-recorded paths alone.
    #[tokio::test]
    async fn downloads_dir_override_applies_to_new_downloads_and_persists() {
        let default_dir = temp_downloads_dir("dir-default");
        let chosen_dir = temp_downloads_dir("dir-chosen");
        let body = patterned_body(500);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            ..Default::default()
        });
        let auth = auth_to(server.addr);
        let conn = setup_album_db(&auth.server_id(), "al1", &["t1"]);
        let mutex = std::sync::Mutex::new(conn);

        let dm = DownloadManager::for_test(default_dir.clone(), null_sink());
        assert!(dm.downloads_dir_info().is_default, "starts on the default");

        dm.configure_downloads_dir(chosen_dir.to_str().unwrap(), &mutex)
            .await
            .unwrap();
        let info = dm.downloads_dir_info();
        assert!(!info.is_default);
        assert_eq!(dm.current_downloads_dir(), chosen_dir);

        dm.download_track_recorded(&auth, "t1", &mutex)
            .await
            .unwrap();

        let expected = safe_download_path(&chosen_dir, &auth.server_id(), "t1").unwrap();
        assert!(
            expected.exists(),
            "the new download must land in the chosen directory ({})",
            expected.display()
        );
        assert_eq!(std::fs::read(&expected).unwrap(), body);
        assert!(
            !default_dir
                .join(server_dir_name(&auth.server_id()))
                .exists(),
            "nothing new may be written under the abandoned default"
        );

        // A restart hydrates the persisted override from the DB.
        let restarted = DownloadManager::for_test(default_dir.clone(), null_sink());
        restarted.hydrate_settings(&mutex).await.unwrap();
        assert_eq!(restarted.current_downloads_dir(), chosen_dir);
        assert!(!restarted.downloads_dir_info().is_default);

        // Reset returns to the default AND forgets the setting — proven by a
        // third manager hydrating after the reset.
        restarted.reset_downloads_dir(&mutex).await.unwrap();
        assert!(restarted.downloads_dir_info().is_default);
        let after_reset = DownloadManager::for_test(default_dir.clone(), null_sink());
        after_reset.hydrate_settings(&mutex).await.unwrap();
        assert!(
            after_reset.downloads_dir_info().is_default,
            "the reset must be persisted, not just applied in memory"
        );

        let _ = std::fs::remove_dir_all(&default_dir);
        let _ = std::fs::remove_dir_all(&chosen_dir);
    }

    /// A persisted directory that cannot be used (gone, a file, or nonsense)
    /// must fall back to the default rather than fail every future download.
    #[tokio::test]
    async fn hydrate_ignores_an_unusable_persisted_downloads_dir() {
        let dir = temp_downloads_dir("dir-bad");
        let conn = db::in_memory_db();
        write_app_setting(&conn, KEY_DOWNLOADS_DIR, "not/absolute").unwrap();
        let mutex = std::sync::Mutex::new(conn);

        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        dm.hydrate_settings(&mutex).await.unwrap();
        assert!(
            dm.downloads_dir_info().is_default,
            "an unusable persisted directory must be ignored"
        );
        assert_eq!(dm.current_downloads_dir(), dir);

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn setup_db() -> Connection {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (id, title, album, artist, duration) VALUES ('t1', 'Song 1', 'Album 1', 'Artist 1', 180)",
            [],
        )
        .unwrap();
        conn
    }

    fn setup_db_with_tracks(ids: &[&str]) -> Connection {
        let conn = db::in_memory_db();
        for (i, id) in ids.iter().enumerate() {
            conn.execute(
                "INSERT INTO tracks (id, title, album, artist, duration) VALUES (?1, ?2, 'Album', 'Artist', 180)",
                rusqlite::params![id, format!("Song {}", i)],
            )
            .unwrap();
        }
        conn
    }

    #[test]
    fn test_update_and_check_download() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        assert!(is_track_downloaded(&conn, "", "t1").unwrap());
        assert!(!is_track_downloaded(&conn, "", "nonexistent").unwrap());
    }

    #[test]
    fn test_remove_download() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        remove_download(&conn, "", "t1").unwrap();
        assert!(!is_track_downloaded(&conn, "", "t1").unwrap());
    }

    #[test]
    fn test_get_downloaded_tracks() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let tracks = get_downloaded_tracks(&conn, "", None, None).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track_id, "t1");
    }

    #[test]
    fn test_get_cache_size() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let size = get_cache_size(&conn).unwrap();
        assert_eq!(size, 1024);
    }

    #[test]
    fn test_get_lru_tracks() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file1.mp3", 1024).unwrap();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file2.mp3", 2048).unwrap();
        let tracks = get_lru_tracks_for_eviction(&conn, 10).unwrap();
        assert_eq!(tracks.len(), 1);
    }

    #[test]
    fn test_get_all_downloaded() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        let tracks = DownloadManager::get_all_downloaded(&mutex_conn, "", None, None).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track_id, "t1");
    }

    #[test]
    fn test_delete_download_file() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        DownloadManager::delete_download_file(&mutex_conn, "", "t1").unwrap();
        let conn = mutex_conn.into_inner().unwrap();
        assert!(!is_track_downloaded(&conn, "", "t1").unwrap());
    }

    #[test]
    fn test_clear_all_cache() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/a.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        DownloadManager::clear_all_cache(&mutex_conn).unwrap();
        let conn = mutex_conn.into_inner().unwrap();
        assert!(!is_track_downloaded(&conn, "", "t1").unwrap());
    }

    #[test]
    fn test_storage_usage() {
        let conn = setup_db();
        update_download_status(&conn, "", "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        let usage = DownloadManager::storage_usage(&mutex_conn, "").unwrap();
        assert_eq!(usage.cache_size_bytes, 1024);
        assert_eq!(usage.track_count, 1);
    }

    #[test]
    fn test_cache_size_multiple_tracks() {
        let conn = setup_db_with_tracks(&["t1", "t2", "t3"]);
        update_download_status(&conn, "", "t1", "completed", "/a.mp3", 1000).unwrap();
        update_download_status(&conn, "", "t2", "completed", "/b.mp3", 2000).unwrap();
        update_download_status(&conn, "", "t3", "completed", "/c.mp3", 3000).unwrap();
        let size = get_cache_size(&conn).unwrap();
        assert_eq!(size, 6000);
    }

    #[test]
    fn test_storage_usage_multiple_tracks() {
        let conn = setup_db_with_tracks(&["t1", "t2"]);
        update_download_status(&conn, "", "t1", "completed", "/a.mp3", 1000).unwrap();
        update_download_status(&conn, "", "t2", "completed", "/b.mp3", 2000).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        let usage = DownloadManager::storage_usage(&mutex_conn, "").unwrap();
        assert_eq!(usage.cache_size_bytes, 3000);
        assert_eq!(usage.track_count, 2);
    }

    // --- Ticket 07: server-scoped clear / usage ---------------------------

    /// Two-server fixture: same track id under both servers, real files on
    /// disk for each. Mirrors the open-connection pragmas (secure_delete).
    fn setup_two_server_fixture(dir: &Path) -> (Connection, PathBuf, PathBuf) {
        let conn = db::in_memory_db();
        for sid in ["srv-a", "srv-b"] {
            conn.execute(
                "INSERT INTO tracks (server_id, id, title, duration) VALUES (?1, 't1', 'Song', 180)",
                rusqlite::params![sid],
            )
            .unwrap();
        }
        let file_a = write_real_file(dir, "a.mp3", 100);
        let file_b = write_real_file(dir, "b.mp3", 200);
        update_download_status(
            &conn,
            "srv-a",
            "t1",
            "completed",
            file_a.to_str().unwrap(),
            100,
        )
        .unwrap();
        update_download_status(
            &conn,
            "srv-b",
            "t1",
            "completed",
            file_b.to_str().unwrap(),
            200,
        )
        .unwrap();
        (conn, file_a, file_b)
    }

    /// secure_delete must be ON on the connections these commands use
    /// (set by `in_memory_db` / `init_db` on every open).
    #[test]
    fn two_server_fixture_has_secure_delete_on() {
        let dir = temp_downloads_dir("scoped");
        let (conn, _a, _b) = setup_two_server_fixture(&dir);
        let secure: i64 = conn
            .query_row("PRAGMA secure_delete", [], |r| r.get(0))
            .unwrap();
        assert_eq!(secure, 1, "secure_delete must be ON");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ticket 07: clear(A) must not touch B's rows or files.
    #[test]
    fn clear_server_cache_leaves_other_server_intact() {
        let dir = temp_downloads_dir("scoped");
        let (conn, file_a, file_b) = setup_two_server_fixture(&dir);
        let mutex_conn = std::sync::Mutex::new(conn);

        DownloadManager::clear_server_cache(&mutex_conn, "srv-a").unwrap();

        let conn = mutex_conn.into_inner().unwrap();
        // A: row + file gone.
        assert!(!is_track_downloaded(&conn, "srv-a", "t1").unwrap());
        assert!(!file_a.exists(), "server A's file must be deleted");
        // B: row + file intact.
        assert!(is_track_downloaded(&conn, "srv-b", "t1").unwrap());
        assert!(file_b.exists(), "server B's file must survive clear(A)");
        let b_size: i64 = conn
            .query_row(
                "SELECT file_size FROM track_downloads WHERE server_id = 'srv-b'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(b_size, 200);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ticket 07: storage usage reports per-server figures.
    #[test]
    fn storage_usage_counts_only_requested_server() {
        let dir = temp_downloads_dir("scoped");
        let (conn, _a, _b) = setup_two_server_fixture(&dir);
        let mutex_conn = std::sync::Mutex::new(conn);

        let usage_a = DownloadManager::storage_usage(&mutex_conn, "srv-a").unwrap();
        assert_eq!(usage_a.cache_size_bytes, 100);
        assert_eq!(usage_a.track_count, 1);

        let usage_b = DownloadManager::storage_usage(&mutex_conn, "srv-b").unwrap();
        assert_eq!(usage_b.cache_size_bytes, 200);
        assert_eq!(usage_b.track_count, 1);

        // An unknown server reports zero, not the global total.
        let usage_x = DownloadManager::storage_usage(&mutex_conn, "srv-x").unwrap();
        assert_eq!(usage_x.cache_size_bytes, 0);
        assert_eq!(usage_x.track_count, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The global wipe path still clears every server.
    #[test]
    fn clear_all_cache_still_clears_every_server() {
        let dir = temp_downloads_dir("scoped");
        let (conn, file_a, file_b) = setup_two_server_fixture(&dir);
        let mutex_conn = std::sync::Mutex::new(conn);

        DownloadManager::clear_all_cache(&mutex_conn).unwrap();

        let conn = mutex_conn.into_inner().unwrap();
        assert!(!is_track_downloaded(&conn, "srv-a", "t1").unwrap());
        assert!(!is_track_downloaded(&conn, "srv-b", "t1").unwrap());
        assert!(!file_a.exists());
        assert!(!file_b.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lru_orders_by_last_played_nulls_first() {
        let conn = setup_db_with_tracks(&["t1", "t2"]);
        // Insert tracks with different last_played_at values
        update_download_status(&conn, "", "t1", "completed", "/a.mp3", 1000).unwrap();
        conn.execute(
            "UPDATE track_downloads SET last_played_at = '2024-01-02' WHERE track_id = 't1'",
            [],
        )
        .unwrap();
        update_download_status(&conn, "", "t2", "completed", "/b.mp3", 2000).unwrap();
        // t2 has NULL last_played_at, should come first
        let tracks = get_lru_tracks_for_eviction(&conn, 10).unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].track_id, "t2");
        assert_eq!(tracks[1].track_id, "t1");
    }

    #[test]
    fn test_lru_respects_limit() {
        let conn = setup_db_with_tracks(&["t1", "t2", "t3"]);
        update_download_status(&conn, "", "t1", "completed", "/a.mp3", 1000).unwrap();
        update_download_status(&conn, "", "t2", "completed", "/b.mp3", 2000).unwrap();
        update_download_status(&conn, "", "t3", "completed", "/c.mp3", 3000).unwrap();
        let tracks = get_lru_tracks_for_eviction(&conn, 2).unwrap();
        assert_eq!(tracks.len(), 2);
    }

    #[test]
    fn test_lru_excludes_non_completed() {
        let conn = setup_db_with_tracks(&["t1", "t2"]);
        update_download_status(&conn, "", "t1", "completed", "/a.mp3", 1000).unwrap();
        update_download_status(&conn, "", "t2", "pending", "/b.mp3", 2000).unwrap();
        let tracks = get_lru_tracks_for_eviction(&conn, 10).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track_id, "t1");
    }

    #[test]
    fn test_cache_size_empty_is_zero() {
        let conn = setup_db();
        let size = get_cache_size(&conn).unwrap();
        assert_eq!(size, 0);
    }

    #[test]
    fn test_get_lru_empty_is_empty() {
        let conn = setup_db();
        let tracks = get_lru_tracks_for_eviction(&conn, 10).unwrap();
        assert!(tracks.is_empty());
    }

    // --- CS-2A: eviction helpers ------------------------------------------

    /// Temp dir with real files so `fs::remove_file` actually runs in eviction.
    /// Unique per call: several tests share one tag and would otherwise race
    /// each other's `create_dir_all` / `remove_dir_all` under `cargo test`'s
    /// parallel harness.
    fn temp_downloads_dir(tag: &str) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "resonance-cs2a-{}-{tag}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes a file of exactly `len` bytes and returns its path.
    fn write_real_file(dir: &Path, name: &str, len: usize) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, vec![0u8; len]).unwrap();
        path
    }

    /// Seeds a completed-download row with an explicit `downloaded_at` so the
    /// LRU order is deterministic in tests (`datetime('now')` has 1s
    /// granularity, so several inserts can land in the same second).
    fn seed_completed(
        conn: &Connection,
        server_id: &str,
        track_id: &str,
        path: &Path,
        size: i64,
        downloaded_at: &str,
    ) {
        update_download_status(
            conn,
            server_id,
            track_id,
            "completed",
            &path.to_string_lossy(),
            size,
        )
        .unwrap();
        conn.execute(
            "UPDATE track_downloads SET downloaded_at = ?1 WHERE server_id = ?2 AND track_id = ?3",
            rusqlite::params![downloaded_at, server_id, track_id],
        )
        .unwrap();
    }

    /// Inserts a `tracks` row for an arbitrary server (FK target of
    /// `track_downloads`).
    fn insert_track(conn: &Connection, server_id: &str, track_id: &str) {
        conn.execute(
            "INSERT OR IGNORE INTO tracks (server_id, id, title, album, artist, duration)
             VALUES (?1, ?2, 'Song', 'Album', 'Artist', 180)",
            rusqlite::params![server_id, track_id],
        )
        .unwrap();
    }

    // --- Ticket 15: download fixtures --------------------------------------

    /// Sink that swallows every progress event.
    fn null_sink() -> ProgressSink {
        Arc::new(|_progress| {})
    }

    /// Auth pointing at a local stub server (its own unique `server_id`, so
    /// each test's DB rows are isolated).
    fn auth_to(addr: SocketAddr) -> AuthConfig {
        AuthConfig {
            server_url: format!("http://{addr}"),
            username: "test".into(),
            token: "abc".into(),
            salt: "def".into(),
        }
    }

    /// Minimal artist → album → tracks tree for `download_album_recorded`
    /// (FKs are ON in `in_memory_db`, hence the insert order).
    fn setup_album_db(server_id: &str, album_id: &str, track_ids: &[&str]) -> Connection {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES (?1, 'ar1', 'Artist')",
            rusqlite::params![server_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO albums (server_id, id, name, artist, artist_id)
             VALUES (?1, ?2, 'Album', 'Artist', 'ar1')",
            rusqlite::params![server_id, album_id],
        )
        .unwrap();
        for (i, track_id) in track_ids.iter().enumerate() {
            conn.execute(
                "INSERT INTO tracks (server_id, id, album_id, artist_id, title, duration)
                 VALUES (?1, ?2, ?3, 'ar1', ?4, 180)",
                rusqlite::params![server_id, track_id, album_id, format!("Song {i}")],
            )
            .unwrap();
        }
        conn
    }

    /// Backdate a file's mtime (stale-partial fixtures).
    fn set_file_age(path: &Path, age: Duration) {
        let file = std::fs::File::options().write(true).open(path).unwrap();
        let times = std::fs::FileTimes::new().set_modified(std::time::SystemTime::now() - age);
        file.set_times(times).unwrap();
    }

    // --- CS-2A: eviction tests --------------------------------------------

    #[tokio::test]
    async fn eviction_removes_oldest_when_over_limit() {
        let conn = setup_db_with_tracks(&["t1", "t2", "t3"]);
        let dir = temp_downloads_dir("over-limit");
        let f1 = write_real_file(&dir, "t1.mp3", 400);
        let f2 = write_real_file(&dir, "t2.mp3", 400);
        let f3 = write_real_file(&dir, "t3.mp3", 400);
        // Production reality: last_played_at is NULL on every row; the order
        // is made deterministic by downloaded_at.
        seed_completed(&conn, "", "t1", &f1, 400, "2024-01-01 00:00:00");
        seed_completed(&conn, "", "t2", &f2, 400, "2024-01-02 00:00:00");
        seed_completed(&conn, "", "t3", &f3, 400, "2024-01-03 00:00:00");
        let mutex = std::sync::Mutex::new(conn);

        // 1200 bytes over a 700-byte cap → trim to 90% (630):
        // evict t1 (400) → 170 left to evict → evict t2 (400) → done.
        evict_cache_to_limit(&mutex, 700).await.unwrap();

        let conn = mutex.into_inner().unwrap();
        assert_eq!(get_cache_size(&conn).unwrap(), 400);
        assert!(!is_track_downloaded(&conn, "", "t1").unwrap());
        assert!(!is_track_downloaded(&conn, "", "t2").unwrap());
        assert!(is_track_downloaded(&conn, "", "t3").unwrap());
        assert!(!f1.exists(), "evicted file must be removed from disk");
        assert!(!f2.exists(), "evicted file must be removed from disk");
        assert!(f3.exists(), "newest download must survive");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn eviction_is_noop_while_under_the_limit() {
        let conn = setup_db_with_tracks(&["t1"]);
        let dir = temp_downloads_dir("under-limit");
        let f1 = write_real_file(&dir, "t1.mp3", 400);
        seed_completed(&conn, "", "t1", &f1, 400, "2024-01-01 00:00:00");
        let mutex = std::sync::Mutex::new(conn);

        evict_cache_to_limit(&mutex, DEFAULT_MAX_CACHE_SIZE)
            .await
            .unwrap();

        let conn = mutex.into_inner().unwrap();
        assert_eq!(get_cache_size(&conn).unwrap(), 400);
        assert!(is_track_downloaded(&conn, "", "t1").unwrap());
        assert!(f1.exists(), "nothing may be removed while under the cap");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn lru_order_is_deterministic_for_never_played_tracks() {
        let conn = setup_db_with_tracks(&["t1", "t2", "t3"]);
        let dir = temp_downloads_dir("lru-order");
        let f1 = write_real_file(&dir, "t1.mp3", 10);
        let f2 = write_real_file(&dir, "t2.mp3", 10);
        let f3 = write_real_file(&dir, "t3.mp3", 10);
        // Insert out of chronological order, all last_played_at NULL (the
        // production case): ordering must come from downloaded_at, not from
        // insertion order, so the oldest download is evicted first.
        seed_completed(&conn, "", "t3", &f3, 10, "2024-01-03 00:00:00");
        seed_completed(&conn, "", "t1", &f1, 10, "2024-01-01 00:00:00");
        seed_completed(&conn, "", "t2", &f2, 10, "2024-01-02 00:00:00");

        let order: Vec<String> = get_lru_tracks_for_eviction(&conn, 10)
            .unwrap()
            .into_iter()
            .map(|t| t.track_id)
            .collect();
        assert_eq!(order, ["t1", "t2", "t3"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn lru_still_prefers_never_played_over_played() {
        let conn = setup_db_with_tracks(&["t1", "t2"]);
        update_download_status(&conn, "", "t1", "completed", "/a.mp3", 1000).unwrap();
        conn.execute(
            "UPDATE track_downloads SET last_played_at = '2024-06-01 00:00:00' WHERE track_id = 't1'",
            [],
        )
        .unwrap();
        update_download_status(&conn, "", "t2", "completed", "/b.mp3", 2000).unwrap();
        // t2 was downloaded after t1 but has never been played: NULLS FIRST
        // must still win over the downloaded_at tiebreaker.
        let order: Vec<String> = get_lru_tracks_for_eviction(&conn, 10)
            .unwrap()
            .into_iter()
            .map(|t| t.track_id)
            .collect();
        assert_eq!(order, ["t2", "t1"]);
    }

    #[tokio::test]
    async fn limit_is_respected_after_recorded_downloads() {
        let ids = ["t1", "t2", "t3", "t4", "t5"];
        let conn = setup_db_with_tracks(&ids);
        let dir = temp_downloads_dir("recorded");
        let mutex = std::sync::Mutex::new(conn);
        let max_size = 700i64;

        for (i, id) in ids.iter().enumerate() {
            let path = write_real_file(&dir, &format!("{id}.mp3"), 300);
            // Mirror download_track_recorded: commit the completion
            // bookkeeping first, then run eviction.
            {
                let c = mutex.lock().unwrap();
                seed_completed(
                    &c,
                    "",
                    id,
                    &path,
                    300,
                    &format!("2024-02-{:02} 00:00:00", i + 1),
                );
            }
            evict_cache_to_limit(&mutex, max_size).await.unwrap();

            let c = mutex.lock().unwrap();
            assert!(
                get_cache_size(&c).unwrap() <= max_size,
                "cache over the configured limit after recording {id}"
            );
        }

        {
            let c = mutex.lock().unwrap();
            // The just-recorded track is never the first victim.
            assert!(is_track_downloaded(&c, "", "t5").unwrap());
            assert!(!is_track_downloaded(&c, "", "t1").unwrap());
        }
        assert!(!dir.join("t1.mp3").exists());
        assert!(dir.join("t5.mp3").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn changing_max_cache_size_triggers_eviction() {
        let conn = setup_db_with_tracks(&["t1", "t2"]);
        let dir = temp_downloads_dir("max-change");
        let f1 = write_real_file(&dir, "t1.mp3", 500);
        let f2 = write_real_file(&dir, "t2.mp3", 500);
        seed_completed(&conn, "", "t1", &f1, 500, "2024-01-01 00:00:00");
        seed_completed(&conn, "", "t2", &f2, 500, "2024-01-02 00:00:00");
        let conn = std::sync::Mutex::new(conn);
        let limit = tokio::sync::Mutex::new(DEFAULT_MAX_CACHE_SIZE);

        // At the default (5 GB) limit nothing is evicted.
        set_max_cache_size_and_evict(&limit, DEFAULT_MAX_CACHE_SIZE, &conn).await;
        assert_eq!(*limit.lock().await, DEFAULT_MAX_CACHE_SIZE);
        {
            let c = conn.lock().unwrap();
            assert_eq!(get_cache_size(&c).unwrap(), 1000);
        }
        assert!(f1.exists() && f2.exists());

        // Lowering the configured maximum below current usage evicts now.
        set_max_cache_size_and_evict(&limit, 700, &conn).await;
        assert_eq!(*limit.lock().await, 700);

        {
            let c = conn.lock().unwrap();
            // 1000 over a 700 cap → trim to 630: evict t1 (500) → 500 left.
            assert_eq!(get_cache_size(&c).unwrap(), 500);
            assert!(!is_track_downloaded(&c, "", "t1").unwrap());
            assert!(is_track_downloaded(&c, "", "t2").unwrap());
        }
        assert!(!f1.exists(), "lowering the cap must evict immediately");
        assert!(f2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn eviction_is_global_cap_but_scoped_per_server_row() {
        // Two servers using the same track ids.
        let conn = setup_db_with_tracks(&["t1", "t2"]); // server ""
        insert_track(&conn, "srv-b", "t1");
        insert_track(&conn, "srv-b", "t2");
        let dir = temp_downloads_dir("multi-server");
        let a1 = write_real_file(&dir, "a-t1.mp3", 400);
        let a2 = write_real_file(&dir, "a-t2.mp3", 400);
        let b1 = write_real_file(&dir, "b-t1.mp3", 400);
        let b2 = write_real_file(&dir, "b-t2.mp3", 400);
        // server "" rows are the oldest (LRU victims); srv-b rows are newest.
        seed_completed(&conn, "", "t1", &a1, 400, "2024-01-01 00:00:00");
        seed_completed(&conn, "", "t2", &a2, 400, "2024-01-02 00:00:00");
        seed_completed(&conn, "srv-b", "t1", &b1, 400, "2024-03-01 00:00:00");
        seed_completed(&conn, "srv-b", "t2", &b2, 400, "2024-03-02 00:00:00");
        let conn = std::sync::Mutex::new(conn);

        // Global cap of 900 over 1600 total bytes → evict the two oldest rows.
        evict_cache_to_limit(&conn, 900).await.unwrap();
        {
            let c = conn.lock().unwrap();
            assert!(!is_track_downloaded(&c, "", "t1").unwrap());
            assert!(!is_track_downloaded(&c, "", "t2").unwrap());
            // The same track_id on another server must survive a scoped
            // (server_id, track_id) delete.
            assert!(is_track_downloaded(&c, "srv-b", "t1").unwrap());
            assert!(is_track_downloaded(&c, "srv-b", "t2").unwrap());
            assert_eq!(get_cache_size(&c).unwrap(), 800);
        }
        assert!(!a1.exists() && !a2.exists());
        assert!(b1.exists() && b2.exists());

        // The cap is global, not per-server: shrinking it further evicts the
        // other server's rows too — still one (server_id, track_id) at a time.
        evict_cache_to_limit(&conn, 100).await.unwrap();
        {
            let c = conn.lock().unwrap();
            assert!(!is_track_downloaded(&c, "srv-b", "t1").unwrap());
            assert!(!is_track_downloaded(&c, "srv-b", "t2").unwrap());
            assert_eq!(get_cache_size(&c).unwrap(), 0);
        }
        assert!(!b1.exists() && !b2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn failed_eviction_does_not_fail_completed_download() {
        let conn = setup_db_with_tracks(&["t1"]);
        let mutex = Arc::new(std::sync::Mutex::new(conn));

        // The download's completion bookkeeping is committed first, exactly
        // as download_track_recorded does before it invokes eviction.
        {
            let c = mutex.lock().unwrap();
            update_download_status(&c, "", "t1", "completed", "/a.mp3", 1000).unwrap();
        }

        // Force every eviction DB access to fail: poison the connection mutex.
        let other = mutex.clone();
        let panicked = std::thread::spawn(move || {
            let _guard = other.lock().unwrap();
            panic!("induce poisoned connection mutex");
        })
        .join();
        assert!(panicked.is_err());
        assert!(mutex.lock().is_err(), "mutex should be poisoned");

        // The core surfaces the failure...
        assert!(
            evict_cache_to_limit(&mutex, 0).await.is_err(),
            "a poisoned mutex must surface as an eviction error"
        );
        // ...while the wrapper the download path calls swallows it: it has no
        // Result to propagate, so no eviction failure can reach the download
        // result (logged with tracing instead).
        evict_cache_quietly(&mutex, 0).await;

        // The completed download is still reported as downloaded.
        let c = mutex.lock().unwrap_or_else(|e| e.into_inner());
        assert!(is_track_downloaded(&c, "", "t1").unwrap());
    }

    /// Forces the *file-removal* failure branch (`evict_cache_to_limit`
    /// warns and keeps the DB row): a row whose `file_path` is a directory
    /// cannot be unlinked with `remove_file` (EISDIR — deliberately not
    /// `NotFound`, which would drop the row as already-gone).
    ///
    /// Simulated failure: `file_path` for t1 points at a directory.
    #[tokio::test]
    async fn file_removal_failure_keeps_row_and_eviction_completes() {
        let conn = setup_db_with_tracks(&["t1", "t2"]);
        let dir = temp_downloads_dir("stuck-file");
        let stuck = dir.join("t1-stuck");
        std::fs::create_dir(&stuck).unwrap();
        // Sanity: this is genuinely the non-NotFound failure branch.
        assert!(
            std::fs::remove_file(&stuck).is_err(),
            "unlink of a directory must fail with an error other than NotFound"
        );
        let f2 = write_real_file(&dir, "t2.mp3", 400);

        // Completion bookkeeping committed first, exactly as
        // `download_track_recorded` does before invoking eviction.
        seed_completed(&conn, "", "t1", &stuck, 400, "2024-01-01 00:00:00");
        seed_completed(&conn, "", "t2", &f2, 400, "2024-01-02 00:00:00");
        let mutex = std::sync::Mutex::new(conn);

        // The core reports Ok: a stuck file is a warn, not an error...
        evict_cache_to_limit(&mutex, 0).await.unwrap();
        // ...and the wrapper the download path calls returns `()` with no
        // Result to propagate, so no eviction failure can reach the download
        // result. It also terminates instead of spinning on the stuck row.
        evict_cache_quietly(&mutex, 0).await;

        let conn = mutex.into_inner().unwrap();
        // The unremovable row keeps its bookkeeping (still tracked)...
        assert!(is_track_downloaded(&conn, "", "t1").unwrap());
        assert!(stuck.exists(), "the unremovable path must stay untouched");
        assert_eq!(get_cache_size(&conn).unwrap(), 400);
        // ...while the removable row in the same LRU batch is still evicted.
        assert!(!is_track_downloaded(&conn, "", "t2").unwrap());
        assert!(!f2.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Compile-time proof of the three-phase locking discipline: if a
    /// `std::sync::MutexGuard` were held across any `.await`, these futures
    /// would be `!Send` and this test would not compile (the same bound
    /// `cargo check --all-targets` enforces for the Tauri async commands
    /// that await them).
    #[test]
    fn eviction_futures_are_send_no_guard_across_await() {
        fn assert_send<T: Send>(_: T) {}
        let conn = std::sync::Mutex::new(setup_db());
        let limit = tokio::sync::Mutex::new(DEFAULT_MAX_CACHE_SIZE);
        assert_send(evict_cache_to_limit(&conn, 0));
        assert_send(evict_cache_quietly(&conn, 0));
        assert_send(set_max_cache_size_and_evict(&limit, 0, &conn));
    }

    // --- Ticket 15: resume -------------------------------------------------

    fn patterned_body(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    /// A partial on disk resumes with `Range: bytes=<len>-` and the server's
    /// `206` tail appends to it — the final file is byte-identical to the
    /// whole body.
    #[tokio::test]
    async fn resume_sends_range_header_and_appends_the_remaining_bytes() {
        let dir = temp_downloads_dir("resume-206");
        let body = patterned_body(1000);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            chunk_size: 250,
            ..Default::default()
        });
        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        let dest = dir.join("resumed.mp3");
        let part = dest.with_extension(PART_EXTENSION);
        std::fs::write(&part, &body[..400]).unwrap();

        dm.download_track(&auth_to(server.addr), "tr-resume", dest.clone())
            .await
            .unwrap();

        assert_eq!(
            std::fs::read(&dest).unwrap(),
            body,
            "partial + remainder must equal the full body"
        );
        assert!(!part.exists(), "the partial must be renamed away");
        let hits = server.hits();
        assert_eq!(hits.len(), 1, "resume takes exactly one request: {hits:?}");
        assert!(
            hits[0].to_lowercase().contains("range: bytes=400-"),
            "resume must ask for the missing tail, got: {}",
            hits[0]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A server that ignores `Range` answers `200` with the FULL body: the
    /// client must restart the partial, never append (which would corrupt
    /// the file into prefix + full body).
    #[tokio::test]
    async fn server_ignoring_the_range_restarts_the_partial_from_scratch() {
        let dir = temp_downloads_dir("resume-200");
        let body = patterned_body(1000);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            honor_range: false,
            ..Default::default()
        });
        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        let dest = dir.join("restarted.mp3");
        std::fs::write(dest.with_extension(PART_EXTENSION), &body[..400]).unwrap();

        dm.download_track(&auth_to(server.addr), "tr-restart", dest.clone())
            .await
            .unwrap();

        assert_eq!(
            std::fs::read(&dest).unwrap(),
            body,
            "a 200 answer must restart the file, not append to the partial"
        );
        let hits = server.hits();
        assert_eq!(hits.len(), 1);
        assert!(
            hits[0].to_lowercase().contains("range:"),
            "the client must have offered a range first"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A `416` means the partial is stale: delete it and fetch the whole
    /// file once more — this time without a Range header.
    #[tokio::test]
    async fn stale_partial_is_discarded_after_416_and_refetched_fresh() {
        let dir = temp_downloads_dir("resume-416");
        let body = patterned_body(600);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            reject_range: true,
            ..Default::default()
        });
        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        let dest = dir.join("refetched.mp3");
        std::fs::write(dest.with_extension(PART_EXTENSION), &body[..200]).unwrap();

        dm.download_track(&auth_to(server.addr), "tr-416", dest.clone())
            .await
            .unwrap();

        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let hits = server.hits();
        assert_eq!(
            hits.len(),
            2,
            "stale-partial retry takes two requests: {hits:?}"
        );
        assert!(
            hits[0].to_lowercase().contains("range:"),
            "first request offers the stale range"
        );
        assert!(
            !hits[1].to_lowercase().contains("range:"),
            "retry must start clean without a range, got: {}",
            hits[1]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fresh download: no partial → no Range header, one request.
    #[tokio::test]
    async fn fresh_download_sends_no_range_header() {
        let dir = temp_downloads_dir("fresh-get");
        let body = patterned_body(500);
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            ..Default::default()
        });
        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        let dest = dir.join("fresh.mp3");

        dm.download_track(&auth_to(server.addr), "tr-fresh", dest.clone())
            .await
            .unwrap();

        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(!dest.with_extension(PART_EXTENSION).exists());
        let hits = server.hits();
        assert_eq!(hits.len(), 1);
        assert!(
            !hits[0].to_lowercase().contains("range:"),
            "without a partial there is nothing to resume: {}",
            hits[0]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Ticket 15: progress throttling ------------------------------------

    /// ≤10 Hz: one forced initial event, at most one mid-stream event per
    /// 100 ms, one forced final event — never one event per chunk.
    #[tokio::test]
    async fn progress_events_are_throttled_to_ten_hz() {
        let dir = temp_downloads_dir("throttle");
        let chunk_count = 200usize;
        let chunk_size = 64usize;
        let body = vec![b'q'; chunk_count * chunk_size];
        let server = DownloadServer::start(DownloadBehavior {
            body: body.clone(),
            chunk_size,
            chunk_delay: Duration::from_millis(2), // ≥400 ms of streaming
            ..Default::default()
        });

        let events: Arc<std::sync::Mutex<Vec<(DownloadProgress, Instant)>>> =
            Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink: ProgressSink = {
            let events = events.clone();
            Arc::new(move |progress| {
                events
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push((progress, Instant::now()));
            })
        };
        let dm = DownloadManager::for_test(dir.clone(), sink);
        let dest = dir.join("throttled.mp3");

        dm.download_track(&auth_to(server.addr), "tr-throttle", dest.clone())
            .await
            .unwrap();

        let captured = events.lock().unwrap_or_else(|e| e.into_inner());
        let n = captured.len();
        assert!(n >= 3, "expected initial + mid + final events, got {n}");
        assert!(
            n < chunk_count,
            "must not emit once per chunk: {n} events for {chunk_count} chunks"
        );
        let span = captured
            .last()
            .unwrap()
            .1
            .duration_since(captured.first().unwrap().1);
        // ≥100 ms separate every pair of mid-stream events, so
        // n ≤ 1 (initial) + span/100 + 1 (final) — i.e. never above 10 Hz.
        assert!(
            n as u128 <= span.as_millis() / 100 + 2,
            "emitted {n} progress events within {span:?} — faster than 10 Hz"
        );
        assert_eq!(
            captured.first().unwrap().0.bytes_downloaded,
            0,
            "first event is the forced initial emit"
        );
        assert_eq!(
            captured.last().unwrap().0.bytes_downloaded,
            body.len() as u64,
            "final event must report 100%"
        );
        assert_eq!(captured.last().unwrap().0.total_bytes, body.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Ticket 15: parallel album downloads -------------------------------

    /// ≥2 (≤3) album tracks in flight at once, all recorded, ids returned in
    /// album order, no leftovers in the active map.
    #[tokio::test]
    async fn album_download_runs_tracks_in_parallel_within_the_bound() {
        let dir = temp_downloads_dir("album-parallel");
        let track_ids = ["tr1", "tr2", "tr3", "tr4", "tr5", "tr6"];
        let server = DownloadServer::start(DownloadBehavior {
            body: vec![b'z'; 128],
            chunk_size: 128,
            head_delay: Duration::from_millis(250),
            ..Default::default()
        });
        let auth = auth_to(server.addr);
        let conn = std::sync::Mutex::new(setup_album_db(&auth.server_id(), "al-par", &track_ids));
        let dm = DownloadManager::for_test(dir.clone(), null_sink());

        let recorded = dm
            .download_album_recorded(&auth, "al-par", &conn)
            .await
            .unwrap();

        assert_eq!(recorded, track_ids, "ids come back in album order");
        let max = server.max_in_flight();
        assert!(
            (2..=3).contains(&max),
            "expected 2..=3 concurrent downloads, got {max}"
        );
        assert_eq!(server.hit_count(), 6);
        {
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            for id in track_ids {
                assert!(
                    is_track_downloaded(&c, &auth.server_id(), id).unwrap(),
                    "{id} must be recorded as completed"
                );
            }
        }
        assert!(
            dm.active
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_empty(),
            "the active map must be empty once the album finished"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Already-completed tracks are filtered out in one batch query: neither
    /// fetched again nor returned.
    #[tokio::test]
    async fn album_download_skips_tracks_already_completed() {
        let dir = temp_downloads_dir("album-skip");
        let track_ids = ["sk1", "sk2", "sk3", "sk4"];
        let server = DownloadServer::start(DownloadBehavior {
            body: vec![b'k'; 64],
            ..Default::default()
        });
        let auth = auth_to(server.addr);
        let sid = auth.server_id();
        let conn = std::sync::Mutex::new(setup_album_db(&sid, "al-skip", &track_ids));

        // sk1 + sk2 already downloaded (row + real file).
        let done_dir = dir.join("done");
        std::fs::create_dir_all(&done_dir).unwrap();
        for id in ["sk1", "sk2"] {
            let file = done_dir.join(format!("{id}.mp3"));
            std::fs::write(&file, b"done").unwrap();
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            update_download_status(&c, &sid, id, "completed", &file.to_string_lossy(), 4).unwrap();
        }

        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        let recorded = dm
            .download_album_recorded(&auth, "al-skip", &conn)
            .await
            .unwrap();

        assert_eq!(recorded, ["sk3", "sk4"]);
        assert_eq!(
            server.hit_count(),
            2,
            "already-completed tracks must not be re-fetched"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Ticket 15: TTL eviction -------------------------------------------

    /// Expired rows lose their file AND row; fresh rows survive; a missing
    /// file does not block the row's removal; the sweep is idempotent.
    #[test]
    fn ttl_sweep_evicts_expired_downloads_and_keeps_fresh_ones() {
        let dir = temp_downloads_dir("ttl-evict");
        let conn = setup_db_with_tracks(&["old", "fresh", "gone"]);
        let f_old = write_real_file(&dir, "old.mp3", 100);
        let f_fresh = write_real_file(&dir, "fresh.mp3", 100);
        seed_completed(&conn, "", "old", &f_old, 100, "2020-01-01 00:00:00");
        // Future stamp: never older than `now - 30 days`.
        seed_completed(&conn, "", "fresh", &f_fresh, 100, "2099-01-01 00:00:00");
        // Expired row whose file is already gone: the row must go too.
        seed_completed(
            &conn,
            "",
            "gone",
            &dir.join("missing.mp3"),
            100,
            "2020-01-02 00:00:00",
        );
        let mutex = std::sync::Mutex::new(conn);

        let removed = cleanup_expired_downloads(&mutex, 30).unwrap();
        assert_eq!(removed, 2, "old + gone are expired; fresh is not");

        {
            let c = mutex.lock().unwrap_or_else(|e| e.into_inner());
            assert!(!is_track_downloaded(&c, "", "old").unwrap());
            assert!(!is_track_downloaded(&c, "", "gone").unwrap());
            assert!(is_track_downloaded(&c, "", "fresh").unwrap());
        }
        assert!(!f_old.exists(), "expired file must be deleted");
        assert!(f_fresh.exists(), "fresh download must survive the sweep");
        // Idempotent: a second sweep finds nothing left to remove.
        assert_eq!(cleanup_expired_downloads(&mutex, 30).unwrap(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A row whose file cannot be unlinked (EISDIR — deliberately not
    /// NotFound) is kept for the next sweep, and the loop terminates instead
    /// of spinning on it.
    #[test]
    fn ttl_sweep_skips_rows_whose_files_cannot_be_removed() {
        let dir = temp_downloads_dir("ttl-stuck");
        let conn = setup_db_with_tracks(&["stuck", "ok"]);
        let stuck = dir.join("stuck-dir");
        std::fs::create_dir(&stuck).unwrap();
        let f_ok = write_real_file(&dir, "ok.mp3", 50);
        seed_completed(&conn, "", "stuck", &stuck, 50, "2020-01-01 00:00:00");
        seed_completed(&conn, "", "ok", &f_ok, 50, "2020-01-01 00:00:00");
        let mutex = std::sync::Mutex::new(conn);

        let removed = cleanup_expired_downloads(&mutex, 30).unwrap();
        assert_eq!(
            removed, 1,
            "the removable row is swept; the stuck one is not"
        );
        {
            let c = mutex.lock().unwrap_or_else(|e| e.into_inner());
            assert!(
                is_track_downloaded(&c, "", "stuck").unwrap(),
                "an unremovable file keeps its DB row"
            );
            assert!(!is_track_downloaded(&c, "", "ok").unwrap());
        }
        assert!(stuck.exists());
        assert!(!f_ok.exists());
        assert_eq!(
            cleanup_expired_downloads(&mutex, 30).unwrap(),
            0,
            "a stuck row must not cause an endless sweep"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Ticket 15: persisted settings -------------------------------------

    /// `set_max_cache_size` persists under the reserved `__app__` scope, and
    /// a restarted manager hydrates the value back (ticket 15: cap
    /// configurable in Settings, survives restarts).
    #[tokio::test]
    async fn configured_cache_cap_persists_and_survives_hydration() {
        let conn = std::sync::Mutex::new(setup_db_with_tracks(&["t1"]));
        let dir = temp_downloads_dir("cap-persist");
        let dm = DownloadManager::for_test(dir.clone(), null_sink());

        dm.configure_max_cache_size(1_000_000, &conn).await.unwrap();
        assert_eq!(dm.get_max_cache_size().await, 1_000_000);
        {
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(
                read_app_setting(&c, KEY_MAX_CACHE_SIZE).unwrap().as_deref(),
                Some("1000000"),
                "the cap must be persisted under the app settings scope"
            );
        }

        // Simulated restart: a fresh manager hydrates the persisted value.
        let restarted = DownloadManager::for_test(dir.clone(), null_sink());
        assert_eq!(
            restarted.get_max_cache_size().await,
            DEFAULT_MAX_CACHE_SIZE,
            "before hydration the default applies"
        );
        restarted.hydrate_settings(&conn).await.unwrap();
        assert_eq!(restarted.get_max_cache_size().await, 1_000_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Non-positive caps are rejected before anything is applied or stored.
    #[tokio::test]
    async fn configured_cache_cap_rejects_non_positive_values() {
        let conn = std::sync::Mutex::new(setup_db_with_tracks(&["t1"]));
        let dir = temp_downloads_dir("cap-reject");
        let dm = DownloadManager::for_test(dir.clone(), null_sink());

        for bad in [0, -1_i64] {
            let err = dm.configure_max_cache_size(bad, &conn).await.unwrap_err();
            assert!(matches!(err, AppError::System(_)), "got: {err:?}");
        }
        assert_eq!(
            dm.get_max_cache_size().await,
            DEFAULT_MAX_CACHE_SIZE,
            "the default must be untouched after rejections"
        );
        {
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(
                read_app_setting(&c, KEY_MAX_CACHE_SIZE).unwrap(),
                None,
                "nothing may be persisted for rejected values"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// TTL persists + hydrates like the cap; out-of-range values are
    /// rejected and leave the configured value alone.
    #[tokio::test]
    async fn configured_ttl_persists_hydrates_and_validates_its_range() {
        let conn = std::sync::Mutex::new(setup_db_with_tracks(&["t1"]));
        let dir = temp_downloads_dir("ttl-config");
        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        assert_eq!(dm.get_download_ttl_days().await, DEFAULT_DOWNLOAD_TTL_DAYS);

        dm.configure_download_ttl(7, &conn).await.unwrap();
        assert_eq!(dm.get_download_ttl_days().await, 7);
        {
            let c = conn.lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(
                read_app_setting(&c, KEY_DOWNLOAD_TTL_DAYS)
                    .unwrap()
                    .as_deref(),
                Some("7")
            );
        }

        // Simulated restart: hydrated from the DB.
        let restarted = DownloadManager::for_test(dir.clone(), null_sink());
        restarted.hydrate_settings(&conn).await.unwrap();
        assert_eq!(restarted.get_download_ttl_days().await, 7);

        for bad in [0u64, 3651] {
            let err = restarted
                .configure_download_ttl(bad, &conn)
                .await
                .unwrap_err();
            assert!(matches!(err, AppError::System(_)), "got: {err:?}");
        }
        assert_eq!(
            restarted.get_download_ttl_days().await,
            7,
            "rejected values must not change the configured TTL"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The startup/periodic sweep: legacy `.download` partials and partials
    /// past the TTL go; fresh partials and finished files stay.
    #[tokio::test]
    async fn orphan_sweep_removes_legacy_and_stale_partials_only() {
        let dir = temp_downloads_dir("orphans");
        let nested = dir.join("srv-subdir");
        std::fs::create_dir_all(&nested).unwrap();
        let legacy = nested.join("old.download");
        let stale = nested.join("stale.part");
        let fresh = nested.join("fresh.part");
        let finished = nested.join("done.mp3");
        std::fs::write(&legacy, b"legacy").unwrap();
        std::fs::write(&stale, b"stale").unwrap();
        std::fs::write(&fresh, b"fresh").unwrap();
        std::fs::write(&finished, b"finished").unwrap();
        // Age the stale partial well past the default 30-day TTL.
        set_file_age(&stale, Duration::from_secs(40 * 86_400));

        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        dm.cleanup_orphaned_files().await.unwrap();

        assert!(
            !legacy.exists(),
            "legacy .download partials can never resume"
        );
        assert!(!stale.exists(), "partials older than the TTL are swept");
        assert!(
            fresh.exists(),
            "a fresh partial may belong to a running download"
        );
        assert!(finished.exists(), "finished files are never touched");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- Ticket 15: compile-time locking proof -----------------------------

    /// Compile-time proof that the ticket 15 download futures are `Send`
    /// (a `std::sync::MutexGuard` held across an await would make them
    /// `!Send`, breaking every Tauri async command that awaits them).
    #[test]
    fn download_futures_are_send_no_guard_across_await() {
        fn assert_send<T: Send>(_: T) {}
        let conn = std::sync::Mutex::new(setup_db());
        let dir = PathBuf::from("/nonexistent/downloads"); // never polled
        let dm = DownloadManager::for_test(dir.clone(), null_sink());
        let auth = AuthConfig {
            server_url: "http://127.0.0.1:1".into(),
            username: "u".into(),
            token: "t".into(),
            salt: "s".into(),
        };
        let mut noop = |_progress: DownloadProgress| {};
        assert_send(dm.download_track(&auth, "t1", dir.join("t1.mp3")));
        assert_send(dm.download_track_recorded(&auth, "t1", &conn));
        assert_send(dm.download_album_recorded(&auth, "al1", &conn));
        assert_send(dm.hydrate_settings(&conn));
        assert_send(dm.cleanup_expired(&conn));
        assert_send(dm.cleanup_orphaned_files());
        assert_send(fetch_to_path(
            &dm.client,
            "http://127.0.0.1:1/rest/download.view",
            "t1",
            &dir.join("x.mp3"),
            &mut noop,
        ));
    }
}
