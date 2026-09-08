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
    track_id: String,
    bytes_downloaded: u64,
    total_bytes: u64,
}

#[derive(Clone, serde::Serialize)]
pub struct DownloadProgress {
    pub track_id: String,
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Completed,
    Failed,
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
                    track_id: track_id.to_string(),
                    bytes_downloaded: 0,
                    total_bytes: total_size,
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

    pub async fn get_active_downloads(&self) -> Vec<DownloadProgress> {
        let active = self.active.lock().await;
        active
            .values()
            .map(|task| DownloadProgress {
                track_id: task.track_id.clone(),
                bytes_downloaded: task.bytes_downloaded,
                total_bytes: task.total_bytes,
            })
            .collect()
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
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn setup_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                album TEXT,
                artist TEXT
            );
            CREATE TABLE track_downloads (
                track_id TEXT PRIMARY KEY,
                file_path TEXT NOT NULL,
                file_size INTEGER NOT NULL DEFAULT 0,
                downloaded_at TEXT NOT NULL,
                last_played_at TEXT,
                status TEXT NOT NULL DEFAULT 'completed',
                FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
            );",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (id, title, album, artist) VALUES ('t1', 'Song 1', 'Album 1', 'Artist 1')",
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
}
