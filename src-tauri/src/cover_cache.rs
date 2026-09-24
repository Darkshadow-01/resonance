use crate::error::{AppError, AppResult};
use crate::subsonic_client::{build_url, AuthConfig};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tauri::Manager;

/// Max cover-cache size on disk (bytes). Older entries evicted LRU.
const DEFAULT_MAX_COVER_BYTES: i64 = 100 * 1024 * 1024; // 100 MB
const COVER_FETCH_TIMEOUT: Duration = Duration::from_secs(15);
/// Reject cover ids that could escape the covers directory (CWE-22).
const MAX_COVER_ID_LEN: usize = 128;

/// Safe filesystem path for a cover cache entry. Rejects path traversal.
pub fn safe_cover_path(covers_dir: &Path, cover_id: &str, size: &str) -> AppResult<PathBuf> {
    if cover_id.is_empty()
        || cover_id.len() > MAX_COVER_ID_LEN
        || cover_id.contains('/')
        || cover_id.contains('\\')
        || cover_id.contains("..")
        || cover_id.contains('\0')
    {
        return Err(AppError::Storage(format!("Invalid cover id: {cover_id}")));
    }
    if size.is_empty() || size.len() > 8 || !size.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::Storage(format!("Invalid cover size: {size}")));
    }
    Ok(covers_dir.join(format!("{cover_id}_{size}.img")))
}

/// Build Subsonic getCoverArt URL (binary endpoint; f=json irrelevant but harmless).
pub fn cover_fetch_url(auth: &AuthConfig, cover_id: &str, size: &str) -> String {
    let base = build_url(auth, "getCoverArt");
    format!(
        "{}&id={}&size={}",
        base,
        urlencoding::encode(cover_id),
        urlencoding::encode(size)
    )
}

fn touch_lru(path: &Path) {
    let now = filetime_now();
    let _ = std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(now));
}

fn filetime_now() -> SystemTime {
    SystemTime::now()
}

fn dir_bytes(dir: &Path) -> i64 {
    let mut total = 0i64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total += meta.len() as i64;
                }
            }
        }
    }
    total
}

/// Evict least-recently-used cover files until under `max_bytes`.
/// `now` is passed for testability of ordering via mtimes already on disk.
pub fn evict_lru_covers(dir: &Path, max_bytes: i64) -> AppResult<()> {
    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        files.push((path, meta.len(), mtime));
    }

    let mut total: i64 = files.iter().map(|(_, s, _)| *s as i64).sum();
    if total <= max_bytes {
        return Ok(());
    }

    // Oldest mtime first (LRU).
    files.sort_by_key(|(_, _, m)| *m);
    for (path, size, _) in files {
        if total <= max_bytes {
            break;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= size as i64;
        }
    }
    Ok(())
}

#[derive(Clone)]
pub struct CoverCache {
    covers_dir: PathBuf,
    max_bytes: i64,
    client: reqwest::Client,
}

impl CoverCache {
    pub fn new(app_handle: &tauri::AppHandle) -> Self {
        let covers_dir = app_handle
            .path()
            .app_cache_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("covers");

        #[allow(clippy::expect_used)]
        let client = reqwest::Client::builder()
            .timeout(COVER_FETCH_TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
            // Same-host redirect only (SSRF hardening), max 3 hops.
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 3 {
                    return attempt.error("too many redirects");
                }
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
            .expect("Failed to create cover HTTP client");

        Self {
            covers_dir,
            max_bytes: DEFAULT_MAX_COVER_BYTES,
            client,
        }
    }

    pub fn ensure_dir(&self) -> AppResult<()> {
        std::fs::create_dir_all(&self.covers_dir).map_err(|e| AppError::Storage(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ =
                std::fs::set_permissions(&self.covers_dir, std::fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }

    pub fn covers_dir(&self) -> &Path {
        &self.covers_dir
    }

    /// Return cached cover bytes if present (and touch LRU), else fetch + store.
    pub async fn get_or_fetch(
        &self,
        auth: &AuthConfig,
        cover_id: &str,
        size: &str,
    ) -> AppResult<Vec<u8>> {
        self.ensure_dir()?;
        let path = safe_cover_path(&self.covers_dir, cover_id, size)?;

        if path.is_file() {
            let bytes = tokio::fs::read(&path).await?;
            if !bytes.is_empty() {
                touch_lru(&path);
                return Ok(bytes);
            }
        }

        let url = cover_fetch_url(auth, cover_id, size);
        let res = self.client.get(&url).send().await?;
        if !res.status().is_success() {
            return Err(AppError::Network(format!(
                "Cover fetch HTTP {}",
                res.status()
            )));
        }
        let bytes = res.bytes().await?;
        // Cap single cover at 10 MB to bound memory/disk abuse.
        if bytes.len() > 10 * 1024 * 1024 {
            return Err(AppError::Network("Cover image too large".into()));
        }

        // Atomic write: tmp then rename.
        let tmp = path.with_extension("img.tmp");
        tokio::fs::write(&tmp, &bytes).await?;
        tokio::fs::rename(&tmp, &path).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }

        let _ = evict_lru_covers(&self.covers_dir, self.max_bytes);
        Ok(bytes.to_vec())
    }

    /// Drop all cached covers (settings "clear cover cache").
    pub fn clear(&self) -> AppResult<()> {
        if self.covers_dir.is_dir() {
            std::fs::remove_dir_all(&self.covers_dir)
                .map_err(|e| AppError::Storage(e.to_string()))?;
        }
        self.ensure_dir()
    }

    pub fn cache_size_bytes(&self) -> i64 {
        dir_bytes(&self.covers_dir)
    }
}

/// Guess MIME from magic bytes; default jpeg.
pub fn sniff_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else {
        "image/jpeg"
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::test_helpers::shared::test_auth;

    #[test]
    fn safe_cover_path_rejects_traversal() {
        let dir = PathBuf::from("/cache/covers");
        assert!(safe_cover_path(&dir, "../evil", "300").is_err());
        assert!(safe_cover_path(&dir, "a/b", "300").is_err());
        assert!(safe_cover_path(&dir, "a\\b", "300").is_err());
        assert!(safe_cover_path(&dir, "..", "300").is_err());
        assert!(safe_cover_path(&dir, "", "300").is_err());
        assert!(safe_cover_path(&dir, "al-1", "abc").is_err());
        assert!(safe_cover_path(&dir, "al-1", "").is_err());
        let long = "x".repeat(MAX_COVER_ID_LEN + 1);
        assert!(safe_cover_path(&dir, &long, "300").is_err());
        assert_eq!(
            safe_cover_path(&dir, "al-1", "300").unwrap(),
            dir.join("al-1_300.img")
        );
    }

    #[test]
    fn cover_fetch_url_includes_auth_and_params() {
        let url = cover_fetch_url(&test_auth(), "al-1", "300");
        assert!(url.contains("getCoverArt"));
        assert!(url.contains("id=al-1"));
        assert!(url.contains("size=300"));
        assert!(url.contains("u=test"));
        assert!(url.contains("t=abc"));
        assert!(url.contains("s=def"));
    }

    #[test]
    fn sniff_mime_detects_png_jpeg_webp() {
        assert_eq!(sniff_image_mime(&[0x89, b'P', b'N', b'G', 0]), "image/png");
        assert_eq!(sniff_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
        // RIFF....WEBP
        let webp = b"RIFF\x00\x00\x00\x00WEBP".to_vec();
        assert_eq!(webp.len(), 12);
        assert_eq!(&webp[8..12], b"WEBP");
        assert_eq!(sniff_image_mime(&webp), "image/webp");
        assert_eq!(sniff_image_mime(b"GIF89a...."), "image/gif");
        assert_eq!(sniff_image_mime(b"unknown"), "image/jpeg");
    }

    #[test]
    fn evict_lru_removes_oldest_when_over_budget() {
        let dir = std::env::temp_dir().join(format!("cover-lru-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let old = dir.join("old.img");
        let new = dir.join("new.img");
        std::fs::write(&old, vec![0u8; 100]).unwrap();
        std::fs::write(&new, vec![0u8; 100]).unwrap();

        // Backdate old file mtime.
        let f = std::fs::File::options().write(true).open(&old).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();

        // Budget only fits one file.
        evict_lru_covers(&dir, 150).unwrap();

        assert!(!old.exists(), "old LRU file should be evicted");
        assert!(new.exists(), "recent file should survive");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn evict_lru_noop_under_budget() {
        let dir = std::env::temp_dir().join(format!("cover-lru-noop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.img");
        std::fs::write(&a, vec![0u8; 10]).unwrap();
        evict_lru_covers(&dir, 10_000).unwrap();
        assert!(a.exists());
        std::fs::remove_dir_all(&dir).ok();
    }
}
