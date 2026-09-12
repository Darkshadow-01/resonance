use crate::error::{AppError, AppResult};
use crate::subsonic_client::{build_url, AuthConfig};
use futures_util::StreamExt;
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::Emitter;
use tauri::Manager;
use tokio::fs;
use tokio::sync::{Mutex, Semaphore};

const DEFAULT_MAX_CONCURRENT: usize = 3;
const DEFAULT_MAX_CACHE_SIZE: i64 = 5 * 1024 * 1024 * 1024; // 5 GB

/// Maps a MIME type string to a safe file extension.
/// Returns "mp3" as conservative fallback for missing or unsupported types.
fn content_type_to_extension(content_type: &str) -> &'static str {
    let parsed: mime::Mime = match content_type.parse() {
        Ok(m) => m,
        Err(_) => return "mp3",
    };
    let t = parsed.type_();
    let s = parsed.subtype();
    let type_name: &str = t.as_ref();
    let sub_name: &str = s.as_ref();
    match (type_name, sub_name) {
        ("audio", "mpeg") => "mp3",
        ("audio", "flac") | ("audio", "x-flac") => "flac",
        ("audio", "ogg") | ("application", "ogg") => "ogg",
        ("audio", "mp4") | ("audio", "m4a") | ("audio", "aac") => "m4a",
        ("audio", "wav") | ("audio", "x-wav") => "wav",
        ("audio", "opus") => "opus",
        _ => "mp3",
    }
}

#[derive(Clone)]
pub struct DownloadManager {
    client: reqwest::Client,
    semaphore: Arc<Semaphore>,
    active: Arc<Mutex<HashMap<String, DownloadTask>>>,
    app_handle: tauri::AppHandle,
    downloads_dir: PathBuf,
    max_cache_size: Arc<Mutex<i64>>,
}

struct DownloadTask {
    bytes_downloaded: u64,
}

#[derive(Clone, serde::Serialize)]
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

impl DownloadManager {
    pub fn new(app_handle: tauri::AppHandle) -> Self {
        let downloads_dir = app_handle
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("downloads");

        #[allow(clippy::expect_used)]
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(300)) // 5 min for large files
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            semaphore: Arc::new(Semaphore::new(DEFAULT_MAX_CONCURRENT)),
            active: Arc::new(Mutex::new(HashMap::new())),
            app_handle,
            downloads_dir,
            max_cache_size: Arc::new(Mutex::new(DEFAULT_MAX_CACHE_SIZE)),
        }
    }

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

        let url = format!("{}&id={}", build_url(auth, "download"), track_id);

        let response = self.client.get(&url).send().await?;
        let total_size = response.content_length().unwrap_or(0);

        let tmp_path = dest_path.with_extension("download");
        let mut file = fs::File::create(&tmp_path).await?;
        let mut stream = response.bytes_stream();
        let mut downloaded: u64 = 0;

        {
            let mut active = self.active.lock().await;
            active.insert(
                track_id.to_string(),
                DownloadTask {
                    bytes_downloaded: 0,
                },
            );
        }

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            tokio::io::copy(&mut chunk.as_ref(), &mut file).await?;
            downloaded += chunk.len() as u64;

            {
                let mut active = self.active.lock().await;
                if let Some(task) = active.get_mut(track_id) {
                    task.bytes_downloaded = downloaded;
                }
            }

            let _ = self.app_handle.emit(
                "download-progress",
                DownloadProgress {
                    track_id: track_id.to_string(),
                    bytes_downloaded: downloaded,
                    total_bytes: total_size,
                },
            );
        }

        fs::rename(&tmp_path, &dest_path).await?;

        {
            let mut active = self.active.lock().await;
            active.remove(track_id);
        }

        drop(permit);
        Ok(())
    }

    pub fn get_downloads_dir(&self) -> &PathBuf {
        &self.downloads_dir
    }

    pub fn ensure_downloads_dir(&self) -> AppResult<()> {
        std::fs::create_dir_all(&self.downloads_dir)
            .map_err(|e| AppError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn cleanup_orphaned_files(&self) -> AppResult<()> {
        let mut entries = fs::read_dir(&self.downloads_dir)
            .await
            .map_err(|e| AppError::Storage(e.to_string()))?;

        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|e| AppError::Storage(e.to_string()))?
        {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("download") {
                let _ = fs::remove_file(&path).await;
            }
        }

        Ok(())
    }

    pub async fn evict_if_needed(&self, conn: &Connection) -> AppResult<()> {
        let current_size = get_cache_size(conn)?;
        let max_size = {
            let size = self.max_cache_size.lock().await;
            *size
        };

        if current_size <= max_size {
            return Ok(());
        }

        let target_size = (max_size as f64 * 0.9) as i64;
        let mut bytes_to_evict = current_size - target_size;

        while bytes_to_evict > 0 {
            let tracks = get_lru_tracks_for_eviction(conn, 5)?;
            if tracks.is_empty() {
                break;
            }

            for track in &tracks {
                if bytes_to_evict <= 0 {
                    break;
                }

                let _ = fs::remove_file(&track.file_path).await;
                remove_download(conn, &track.track_id)?;
                bytes_to_evict -= track.file_size;
            }
        }

        Ok(())
    }

    pub async fn set_max_cache_size(&self, max_size: i64) {
        let mut size = self.max_cache_size.lock().await;
        *size = max_size;
    }

    pub async fn get_max_cache_size(&self) -> i64 {
        let size = self.max_cache_size.lock().await;
        *size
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
        // Download to a temp path (no extension) so we can read Content-Type
        // and rename with the correct extension afterward.
        let tmp_dest = self.get_downloads_dir().join(format!("{}.tmp", track_id));
        self.download_track(auth, track_id, tmp_dest.clone())
            .await?;

        // Read Content-Type from the response to determine the file extension.
        let url = format!("{}&id={}", build_url(auth, "download"), track_id);
        let content_type = self
            .client
            .head(&url)
            .send()
            .await
            .ok()
            .and_then(|r| r.headers().get("content-type").cloned())
            .and_then(|v| v.to_str().ok().map(String::from))
            .unwrap_or_default();
        let ext = content_type_to_extension(&content_type);

        // Rename from .tmp to the final extension.
        let dest_path = self
            .get_downloads_dir()
            .join(format!("{}.{}", track_id, ext));
        fs::rename(&tmp_dest, &dest_path).await?;

        let file_size = std::fs::metadata(&dest_path)
            .map(|m| m.len() as i64)
            .unwrap_or(0);

        Self::with_conn(conn, |c| {
            update_download_status(
                c,
                track_id,
                "completed",
                &dest_path.to_string_lossy(),
                file_size,
            )
        })
    }

    /// Download all tracks in an album, skipping already-downloaded ones.
    pub async fn download_album_recorded(
        &self,
        auth: &AuthConfig,
        album_id: &str,
        conn: &std::sync::Mutex<Connection>,
    ) -> AppResult<Vec<String>> {
        let track_ids = Self::with_conn(conn, |c| {
            let mut stmt = c.prepare("SELECT id FROM tracks WHERE album_id = ?1")?;
            let ids: Vec<String> = stmt
                .query_map(rusqlite::params![album_id], |row| row.get(0))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ids)
        })?;

        let mut enqueued = Vec::new();
        for track_id in &track_ids {
            let is_down = Self::with_conn(conn, |c| is_track_downloaded(c, track_id))?;
            if !is_down {
                self.download_track_recorded(auth, track_id, conn).await?;
                enqueued.push(track_id.clone());
            }
        }
        Ok(enqueued)
    }

    /// Get all downloaded tracks.
    pub fn get_all_downloaded(
        conn: &std::sync::Mutex<Connection>,
    ) -> AppResult<Vec<DownloadedTrack>> {
        Self::with_conn(conn, get_downloaded_tracks)
    }

    /// Delete a downloaded file and its DB record.
    pub fn delete_download_file(
        conn: &std::sync::Mutex<Connection>,
        track_id: &str,
    ) -> AppResult<()> {
        Self::with_conn(conn, |c| {
            let file_path: Option<String> = c
                .query_row(
                    "SELECT file_path FROM track_downloads WHERE track_id = ?1",
                    rusqlite::params![track_id],
                    |row| row.get(0),
                )
                .ok();
            if let Some(path) = file_path {
                let _ = std::fs::remove_file(&path);
            }
            remove_download(c, track_id)
        })
    }

    /// Clear all cache: delete files + DB records.
    pub fn clear_all_cache(conn: &std::sync::Mutex<Connection>) -> AppResult<()> {
        Self::with_conn(conn, |c| {
            let tracks = get_downloaded_tracks(c)?;
            for track in &tracks {
                let _ = std::fs::remove_file(&track.file_path);
            }
            c.execute("DELETE FROM track_downloads", [])?;
            Ok(())
        })
    }

    /// Get storage usage summary.
    pub fn storage_usage(conn: &std::sync::Mutex<Connection>) -> AppResult<StorageUsage> {
        Self::with_conn(conn, |c| {
            let cache_size = get_cache_size(c)?;
            let track_count: i64 = c.query_row(
                "SELECT COUNT(*) FROM track_downloads WHERE status = 'completed'",
                [],
                |row| row.get(0),
            )?;
            Ok(StorageUsage {
                cache_size_bytes: cache_size,
                track_count,
            })
        })
    }

    /// Get LRU tracks for eviction.
    pub fn lru_tracks(conn: &std::sync::Mutex<Connection>, count: i64) -> AppResult<Vec<LruTrack>> {
        Self::with_conn(conn, |c| get_lru_tracks_for_eviction(c, count))
    }
}

pub fn update_download_status(
    conn: &Connection,
    track_id: &str,
    status: &str,
    file_path: &str,
    file_size: i64,
) -> AppResult<()> {
    conn.execute(
        "INSERT OR REPLACE INTO track_downloads (track_id, file_path, file_size, downloaded_at, status)
         VALUES (?1, ?2, ?3, datetime('now'), ?4)",
        rusqlite::params![track_id, file_path, file_size, status],
    )?;
    Ok(())
}

pub fn remove_download(conn: &Connection, track_id: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM track_downloads WHERE track_id = ?1",
        rusqlite::params![track_id],
    )?;
    Ok(())
}

pub fn is_track_downloaded(conn: &Connection, track_id: &str) -> AppResult<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM track_downloads WHERE track_id = ?1 AND status = 'completed'",
        rusqlite::params![track_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

pub fn get_downloaded_tracks(conn: &Connection) -> AppResult<Vec<DownloadedTrack>> {
    let mut stmt = conn.prepare(
        "SELECT td.track_id, t.title, t.artist, t.album, td.file_path, td.file_size, td.downloaded_at
         FROM track_downloads td
         JOIN tracks t ON td.track_id = t.id
         WHERE td.status = 'completed'
         ORDER BY td.downloaded_at DESC",
    )?;

    let tracks = stmt
        .query_map([], |row| {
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

pub fn get_lru_tracks_for_eviction(conn: &Connection, count: i64) -> AppResult<Vec<LruTrack>> {
    let mut stmt = conn.prepare(
        "SELECT track_id, file_path, file_size
         FROM track_downloads
         WHERE status = 'completed'
         ORDER BY last_played_at ASC NULLS FIRST
         LIMIT ?1",
    )?;

    let tracks = stmt
        .query_map(rusqlite::params![count], |row| {
            Ok(LruTrack {
                track_id: row.get(0)?,
                file_path: row.get(1)?,
                file_size: row.get(2)?,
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
    pub track_id: String,
    pub file_path: String,
    pub file_size: i64,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    fn setup_db() -> Connection {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO tracks (id, title, album, artist, duration) VALUES ('t1', 'Song 1', 'Album 1', 'Artist 1', 180)",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn test_update_and_check_download() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        assert!(is_track_downloaded(&conn, "t1").unwrap());
        assert!(!is_track_downloaded(&conn, "nonexistent").unwrap());
    }

    #[test]
    fn test_remove_download() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        remove_download(&conn, "t1").unwrap();
        assert!(!is_track_downloaded(&conn, "t1").unwrap());
    }

    #[test]
    fn test_get_downloaded_tracks() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let tracks = get_downloaded_tracks(&conn).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track_id, "t1");
    }

    #[test]
    fn test_get_cache_size() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let size = get_cache_size(&conn).unwrap();
        assert_eq!(size, 1024);
    }

    #[test]
    fn test_get_lru_tracks() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file1.mp3", 1024).unwrap();
        update_download_status(&conn, "t1", "completed", "/path/to/file2.mp3", 2048).unwrap();
        let tracks = get_lru_tracks_for_eviction(&conn, 10).unwrap();
        assert_eq!(tracks.len(), 1);
    }

    #[test]
    fn test_get_all_downloaded() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        let tracks = DownloadManager::get_all_downloaded(&mutex_conn).unwrap();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].track_id, "t1");
    }

    #[test]
    fn test_delete_download_file() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        DownloadManager::delete_download_file(&mutex_conn, "t1").unwrap();
        let conn = mutex_conn.into_inner().unwrap();
        assert!(!is_track_downloaded(&conn, "t1").unwrap());
    }

    #[test]
    fn test_clear_all_cache() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/a.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        DownloadManager::clear_all_cache(&mutex_conn).unwrap();
        let conn = mutex_conn.into_inner().unwrap();
        assert!(!is_track_downloaded(&conn, "t1").unwrap());
    }

    #[test]
    fn test_storage_usage() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        let usage = DownloadManager::storage_usage(&mutex_conn).unwrap();
        assert_eq!(usage.cache_size_bytes, 1024);
        assert_eq!(usage.track_count, 1);
    }

    #[test]
    fn test_lru_tracks_via_struct() {
        let conn = setup_db();
        update_download_status(&conn, "t1", "completed", "/path/to/file.mp3", 1024).unwrap();
        let mutex_conn = std::sync::Mutex::new(conn);
        let tracks = DownloadManager::lru_tracks(&mutex_conn, 10).unwrap();
        assert_eq!(tracks.len(), 1);
    }

    #[test]
    fn test_content_type_mp3() {
        assert_eq!(content_type_to_extension("audio/mpeg"), "mp3");
    }

    #[test]
    fn test_content_type_flac() {
        assert_eq!(content_type_to_extension("audio/flac"), "flac");
        assert_eq!(content_type_to_extension("audio/x-flac"), "flac");
    }

    #[test]
    fn test_content_type_ogg() {
        assert_eq!(content_type_to_extension("audio/ogg"), "ogg");
        assert_eq!(content_type_to_extension("application/ogg"), "ogg");
    }

    #[test]
    fn test_content_type_m4a() {
        assert_eq!(content_type_to_extension("audio/mp4"), "m4a");
        assert_eq!(content_type_to_extension("audio/m4a"), "m4a");
        assert_eq!(content_type_to_extension("audio/aac"), "m4a");
    }

    #[test]
    fn test_content_type_wav() {
        assert_eq!(content_type_to_extension("audio/wav"), "wav");
        assert_eq!(content_type_to_extension("audio/x-wav"), "wav");
    }

    #[test]
    fn test_content_type_opus() {
        assert_eq!(content_type_to_extension("audio/opus"), "opus");
    }

    #[test]
    fn test_content_type_with_parameters() {
        assert_eq!(
            content_type_to_extension("audio/mpeg; charset=utf-8"),
            "mp3"
        );
        assert_eq!(content_type_to_extension("audio/flac; codec=flac"), "flac");
    }

    #[test]
    fn test_content_type_empty_falls_back_to_mp3() {
        assert_eq!(content_type_to_extension(""), "mp3");
    }

    #[test]
    fn test_content_type_unknown_falls_back_to_mp3() {
        assert_eq!(content_type_to_extension("application/octet-stream"), "mp3");
        assert_eq!(content_type_to_extension("text/plain"), "mp3");
        assert_eq!(content_type_to_extension("video/mp4"), "mp3");
    }

    #[test]
    fn test_content_type_malformed_falls_back_to_mp3() {
        assert_eq!(content_type_to_extension("not a mime type"), "mp3");
        assert_eq!(content_type_to_extension(";;;"), "mp3");
    }
}
