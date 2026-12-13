//! Cover-art cache scoping (ticket 07 decision) + O(1) LRU index (ticket 14).
//!
//! Covers are a **shared, app-wide cache**, not per-server storage:
//! entries are keyed by `(cover_id, size)` and the cached bytes are artwork
//! only — no server URL, username, or token. A per-server directory would
//! refetch identical images after every server switch with no privacy gain.
//!
//! Consequences (deliberate):
//! - `DownloadManager::clear_server_cache(server_id)` (per-server "clear
//!   cache") never touches covers, so clear(A) cannot affect B's covers.
//! - Covers are deleted only by the explicit `clear_cover_cache` command,
//!   by `wipe_all_data` (Delete All Data → `CoverCache::clear`), and by the
//!   LRU size cap below.
//! - No refcounting: evicting a shared cover costs at most a refetch;
//!   there is nothing server-specific in a file for another server to leak.
//!
//! ponytail: shared cache, no refcount/dirs — ceiling = duplicate fetches of
//! the same artwork across servers; upgrade path = per-server subdir +
//! refcount if cover ids ever become server-unique.
//!
//! ## LRU without scans (ticket 14)
//!
//! An in-memory index — `HashMap` keyed by file name plus an intrusive
//! doubly-linked list (each entry stores its newer/older neighbor keys) —
//! makes every hot path O(1) and independent of the directory:
//!
//! - **hit**: one `read` (it serves *this caller's* bytes — the API returns
//!   bytes, not a path) and one mutex section for the LRU bookkeeping. No
//!   `stat`, no mtime write, no directory listing. The old code did
//!   stat + read + open-for-`set_modified` per hit.
//! - **miss**: fetch → atomic tmp+rename write (0600) → index insert →
//!   evict LRU-tail entries until under the byte cap. Victim *deletion*
//!   runs in `spawn_blocking`, so the async cover handler never performs
//!   sync file IO.
//! - **startup**: the index hydrates from a single directory listing on
//!   first use (via `spawn_blocking`, off the async request path), then
//!   stays authoritative — eviction never rescans the directory.
//! - **self-healing**: a cached entry whose file vanished (ENOENT) is
//!   dropped from the index and treated as a miss, so a stale index can
//!   never wedge the cache.
//!
//! ponytail: hand-rolled neighbor list instead of the `lru` crate — the
//! crate is *not* already in Cargo.lock and this is ~80 lines of bookkeeping
//! with no unsafe; ceiling = O(n) String-key neighbor lookups (negligible
//! under the 100 MB cap ≈ thousands of files); upgrade path = swap the
//! `CoverIndex` body for `lru::LruCache` without touching call sites.

use crate::error::{AppError, AppResult};
use crate::subsonic_client::{build_url, AuthConfig};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

/// Max cover-cache size on disk (bytes). Older entries evicted LRU.
const DEFAULT_MAX_COVER_BYTES: i64 = 100 * 1024 * 1024; // 100 MB
const COVER_FETCH_TIMEOUT: Duration = Duration::from_secs(15);
/// Reject cover ids that could escape the covers directory (CWE-22).
const MAX_COVER_ID_LEN: usize = 128;
/// Cap for a single fetched cover (bounds memory/disk abuse).
const MAX_COVER_IMAGE_BYTES: usize = 10 * 1024 * 1024;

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

/// Index key for a cache file: its bare file name (`{cover_id}_{size}.img`).
/// Derived only *after* `safe_cover_path` has validated the id/size, and the
/// same expression the directory hydrator uses, so lookups always agree.
fn entry_key(path: &Path) -> String {
    path.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// One indexed cache file. `newer` points toward the MRU head, `older`
/// toward the LRU tail (the eviction side).
struct IndexEntry {
    path: PathBuf,
    size: u64,
    newer: Option<String>,
    older: Option<String>,
}

/// In-memory LRU index: `HashMap` for O(1) lookup, intrusive doubly-linked
/// list (neighbor keys inside entries) for O(1) touch and LRU-tail eviction.
/// No directory scan happens once `hydrated` is set.
#[derive(Default)]
struct CoverIndex {
    entries: HashMap<String, IndexEntry>,
    /// Most recently used key.
    head: Option<String>,
    /// Least recently used key — next eviction victim.
    tail: Option<String>,
    total_bytes: i64,
    /// Set after the first directory hydration; later calls never re-list.
    hydrated: bool,
}

impl CoverIndex {
    /// Insert a new entry or refresh an existing one (size/path), then move
    /// it to the MRU head.
    fn insert(&mut self, key: &str, path: PathBuf, size: u64) {
        let existed = match self.entries.get_mut(key) {
            Some(old) => {
                self.total_bytes -= old.size as i64;
                old.path = path;
                old.size = size;
                self.total_bytes += size as i64;
                true
            }
            None => {
                self.entries.insert(
                    key.to_string(),
                    IndexEntry {
                        path,
                        size,
                        newer: None,
                        older: None,
                    },
                );
                self.total_bytes += size as i64;
                false
            }
        };
        if existed {
            self.unlink(key);
        }
        self.push_front(key);
    }

    /// Remove an entry (index only — the caller deletes the file).
    fn remove(&mut self, key: &str) -> Option<PathBuf> {
        if !self.entries.contains_key(key) {
            return None;
        }
        self.unlink(key);
        let entry = self.entries.remove(key)?;
        self.total_bytes -= entry.size as i64;
        Some(entry.path)
    }

    /// Pop LRU-tail entries until `total_bytes <= max_bytes`.
    /// Returns the files to delete — selection is pure index work; the
    /// actual `remove_file` calls happen outside the lock.
    fn evict_to_cap(&mut self, max_bytes: i64) -> Vec<PathBuf> {
        let mut victims = Vec::new();
        while self.total_bytes > max_bytes {
            let Some(tail_key) = self.tail.clone() else {
                break;
            };
            match self.remove(&tail_key) {
                Some(path) => victims.push(path),
                None => break, // broken chain — never loop forever
            }
        }
        victims
    }

    /// Rebuild the index from a single directory listing. Order by mtime
    /// ascending (newest inserted last → becomes MRU head), which matches
    /// the previous mtime-sorted eviction order. Errors (missing dir) leave
    /// an empty index — same behaviour as the old scan-based evictor.
    fn hydrate_dir(&mut self, dir: &Path) {
        self.reset();
        let mut files: Vec<(SystemTime, String, PathBuf, u64)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                files.push((
                    mtime,
                    entry.file_name().to_string_lossy().into_owned(),
                    entry.path(),
                    meta.len(),
                ));
            }
        }
        files.sort();
        for (_, name, path, size) in files {
            self.insert(&name, path, size);
        }
    }

    fn reset(&mut self) {
        self.entries.clear();
        self.head = None;
        self.tail = None;
        self.total_bytes = 0;
    }

    /// Detach `key` from the list, fixing both neighbors and the head/tail
    /// sentinels. The entry itself stays in the map.
    fn unlink(&mut self, key: &str) {
        let Some((newer, older)) = self
            .entries
            .get(key)
            .map(|e| (e.newer.clone(), e.older.clone()))
        else {
            return;
        };
        match &newer {
            Some(n) => {
                if let Some(ne) = self.entries.get_mut(n) {
                    ne.older = older.clone();
                }
            }
            None => self.head = older.clone(),
        }
        match &older {
            Some(o) => {
                if let Some(oe) = self.entries.get_mut(o) {
                    oe.newer = newer.clone();
                }
            }
            None => self.tail = newer.clone(),
        }
        if let Some(e) = self.entries.get_mut(key) {
            e.newer = None;
            e.older = None;
        }
    }

    /// Make `key` the MRU head. Assumes it is not already the head.
    fn push_front(&mut self, key: &str) {
        let old_head = self.head.clone();
        if let Some(e) = self.entries.get_mut(key) {
            e.newer = None;
            e.older = old_head.clone();
        }
        if let Some(h) = &old_head {
            if let Some(he) = self.entries.get_mut(h) {
                he.newer = Some(key.to_string());
            }
        }
        self.head = Some(key.to_string());
        if self.tail.is_none() {
            self.tail = Some(key.to_string());
        }
    }
}

#[derive(Clone)]
pub struct CoverCache {
    covers_dir: PathBuf,
    max_bytes: i64,
    client: reqwest::Client,
    /// Shared across `Clone`s (Tauri `State` + spawned tasks) so every
    /// handle sees one LRU order.
    index: Arc<Mutex<CoverIndex>>,
}

impl CoverCache {
    /// A cache over `covers_dir`.
    ///
    /// The directory is the shell's to choose — on Linux that is XDG, on
    /// Android the app's cache directory — because the core never resolves
    /// its own paths. Covers are re-fetchable, so this is a *cache* path:
    /// one the system is allowed to clear.
    pub fn new(covers_dir: PathBuf) -> Self {
        Self::build(covers_dir, DEFAULT_MAX_COVER_BYTES)
    }

    fn build(covers_dir: PathBuf, max_bytes: i64) -> Self {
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
            max_bytes,
            client,
            index: Arc::new(Mutex::new(CoverIndex::default())),
        }
    }

    fn lock_index(&self) -> AppResult<MutexGuard<'_, CoverIndex>> {
        self.index
            .lock()
            .map_err(|e| AppError::System(e.to_string()))
    }

    /// Hydrate the index from the directory once, on first use, off the
    /// async request path (`spawn_blocking`). Concurrent first callers
    /// serialise on the mutex; the `hydrated` flag makes it single-flight.
    async fn ensure_hydrated(&self) -> AppResult<()> {
        {
            let guard = self.lock_index()?;
            if guard.hydrated {
                return Ok(());
            }
        }
        let cache = self.clone();
        tokio::task::spawn_blocking(move || cache.hydrate_blocking())
            .await
            .map_err(|e| AppError::System(e.to_string()))?
    }

    fn hydrate_blocking(&self) -> AppResult<()> {
        let mut guard = self.lock_index()?;
        if !guard.hydrated {
            guard.hydrate_dir(&self.covers_dir);
            guard.hydrated = true;
        }
        Ok(())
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

    /// Index bookkeeping after a successful read: one lock, memory only.
    /// Also adopts files written outside the index (pre-hydration or
    /// external) and corrects the size if the file changed on disk.
    async fn insert_and_evict(&self, key: String, path: PathBuf, size: u64) -> AppResult<()> {
        let victims = {
            let mut guard = self.lock_index()?;
            guard.insert(&key, path, size);
            guard.evict_to_cap(self.max_bytes)
        };
        Self::remove_files(victims).await
    }

    fn index_remove(&self, key: &str) -> AppResult<()> {
        let _ = self.lock_index()?.remove(key);
        Ok(())
    }

    /// Delete evicted files off the async runtime (sync IO lives here, on
    /// the blocking pool, never on the cover handler's task).
    async fn remove_files(victims: Vec<PathBuf>) -> AppResult<()> {
        if victims.is_empty() {
            return Ok(());
        }
        tokio::task::spawn_blocking(move || {
            for victim in victims {
                let _ = std::fs::remove_file(victim);
            }
        })
        .await
        .map_err(|e| AppError::System(e.to_string()))
    }

    /// Serve a cover from the local cache. `Ok(None)` = miss, including the
    /// ENOENT self-heal (entry dropped from the index) and empty-file cases;
    /// callers then fall through to a fetch.
    async fn read_cached(&self, path: &Path) -> AppResult<Option<Vec<u8>>> {
        match tokio::fs::read(path).await {
            // Single read: it *is* the caller's payload. LRU touch happens
            // in `insert_and_evict` below — no file open for bookkeeping.
            Ok(bytes) if !bytes.is_empty() => {
                self.insert_and_evict(entry_key(path), path.to_path_buf(), bytes.len() as u64)
                    .await?;
                Ok(Some(bytes))
            }
            Ok(_) => {
                // Empty file → treat as miss (old behaviour), drop entry.
                self.index_remove(&entry_key(path))?;
                Ok(None)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Self-heal: file vanished under us; forget it, re-fetch.
                self.index_remove(&entry_key(path))?;
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Return cached cover bytes if present (and update LRU in memory), else fetch + store.
    pub async fn get_or_fetch(
        &self,
        auth: &AuthConfig,
        cover_id: &str,
        size: &str,
    ) -> AppResult<Vec<u8>> {
        self.ensure_dir()?;
        let path = safe_cover_path(&self.covers_dir, cover_id, size)?;

        self.ensure_hydrated().await?;
        if let Some(bytes) = self.read_cached(&path).await? {
            return Ok(bytes);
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
        if bytes.len() > MAX_COVER_IMAGE_BYTES {
            return Err(AppError::Network("Cover image too large".into()));
        }

        self.write_entry(&path, &bytes).await?;
        Ok(bytes.to_vec())
    }

    /// Atomic store: tmp → rename → 0600 → index insert → evict to cap.
    /// Shared by `get_or_fetch` (after a fetch) and tests.
    async fn write_entry(&self, path: &Path, bytes: &[u8]) -> AppResult<()> {
        let tmp = path.with_extension("img.tmp");
        tokio::fs::write(&tmp, bytes).await?;
        tokio::fs::rename(&tmp, path).await?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        self.insert_and_evict(entry_key(path), path.to_path_buf(), bytes.len() as u64)
            .await
    }

    /// Drop all cached covers (settings "clear cover cache").
    pub fn clear(&self) -> AppResult<()> {
        {
            let mut guard = self.lock_index()?;
            if self.covers_dir.is_dir() {
                std::fs::remove_dir_all(&self.covers_dir)
                    .map_err(|e| AppError::Storage(e.to_string()))?;
            }
            guard.reset();
            // Directory is (about to be) empty — never re-list it.
            guard.hydrated = true;
        }
        self.ensure_dir()
    }

    /// Total cached bytes from the in-memory index (O(1)); hydrates from a
    /// directory listing once if no cover request has run yet. Sync command
    /// context, so the bootstrap listing may run here directly.
    pub fn cache_size_bytes(&self) -> i64 {
        let Ok(mut guard) = self.lock_index() else {
            return 0;
        };
        if !guard.hydrated {
            guard.hydrate_dir(&self.covers_dir);
            guard.hydrated = true;
        }
        guard.total_bytes
    }
}

/// Guess MIME from magic bytes; `None` when the bytes are not a known image.
///
/// Callers that must accept arbitrary cached bytes (the cover protocol) supply
/// their own default; callers that must reject non-images treat `None` as
/// "not an image".
pub fn sniff_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else {
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::test_helpers::shared::test_auth;

    /// Fresh cache rooted at a unique temp dir (nothing written yet).
    fn test_cache(tag: &str, max_bytes: i64) -> CoverCache {
        let dir = std::env::temp_dir().join(format!(
            "resonance-cover-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        CoverCache::build(dir, max_bytes)
    }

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
        assert_eq!(
            sniff_image_mime(&[0x89, b'P', b'N', b'G', 0]),
            Some("image/png")
        );
        assert_eq!(
            sniff_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        // RIFF....WEBP
        let webp = b"RIFF\x00\x00\x00\x00WEBP".to_vec();
        assert_eq!(webp.len(), 12);
        assert_eq!(&webp[8..12], b"WEBP");
        assert_eq!(sniff_image_mime(&webp), Some("image/webp"));
        assert_eq!(sniff_image_mime(b"GIF89a...."), Some("image/gif"));
    }

    #[test]
    fn sniff_mime_rejects_unknown_bytes() {
        assert_eq!(sniff_image_mime(b"unknown"), None);
    }

    #[tokio::test]
    async fn get_or_fetch_rejects_traversal_id() {
        let cache = test_cache("traversal", 10_000);
        // Fails validation *before* any network/IO — no fetch is attempted.
        let err = cache
            .get_or_fetch(&test_auth(), "../evil", "300")
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Storage(_)), "got: {err:?}");
        let err = cache
            .get_or_fetch(&test_auth(), "al-1", "30x")
            .await
            .unwrap_err();
        assert!(matches!(err, AppError::Storage(_)), "got: {err:?}");
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[tokio::test]
    async fn hit_updates_lru_without_touching_mtime() {
        let cache = test_cache("hit-mtime", 10_000);
        let path_a = cache.covers_dir().join("a_300.img");
        let path_b = cache.covers_dir().join("b_300.img");
        cache.write_entry(&path_a, &[1u8; 100]).await.unwrap();
        cache.write_entry(&path_b, &[2u8; 100]).await.unwrap();

        // Backdate A's mtime so any mtime write would be visible.
        let f = std::fs::File::options().write(true).open(&path_a).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(3600))
            .unwrap();
        drop(f);
        let mtime_before = std::fs::metadata(&path_a).unwrap().modified().unwrap();

        let bytes = cache.get_or_fetch(&test_auth(), "a", "300").await.unwrap();
        assert_eq!(bytes, vec![1u8; 100]);

        let mtime_after = std::fs::metadata(&path_a).unwrap().modified().unwrap();
        assert_eq!(
            mtime_before, mtime_after,
            "hit must not open the file for LRU bookkeeping"
        );
        // A was touched → it is now the MRU head, not the eviction victim.
        {
            let guard = cache.lock_index().unwrap();
            assert_eq!(guard.head.as_deref(), Some("a_300.img"));
            assert_eq!(guard.tail.as_deref(), Some("b_300.img"));
        }
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[tokio::test]
    async fn evicts_lru_tail_from_index_and_ignores_unindexed_files() {
        // Cap fits exactly two 100-byte entries.
        let cache = test_cache("evict", 200);
        let p1 = cache.covers_dir().join("one_300.img");
        let p2 = cache.covers_dir().join("two_300.img");
        let p3 = cache.covers_dir().join("three_300.img");
        cache.write_entry(&p1, &[1u8; 100]).await.unwrap();
        cache.write_entry(&p2, &[2u8; 100]).await.unwrap();

        // File the index knows nothing about (written outside the cache).
        let unindexed = cache.covers_dir().join("foreign.img");
        std::fs::write(&unindexed, vec![9u8; 100]).unwrap();

        // Insert a third entry → over cap → LRU tail (`one`) evicted.
        cache.write_entry(&p3, &[3u8; 100]).await.unwrap();

        assert!(!p1.exists(), "LRU tail must be evicted");
        assert!(p2.exists(), "recent entry must survive");
        assert!(p3.exists(), "newest entry must survive");
        assert!(
            unindexed.exists(),
            "eviction is index-only — no directory scan, unindexed files untouched"
        );

        let guard = cache.lock_index().unwrap();
        assert!(!guard.entries.contains_key("one_300.img"));
        assert_eq!(guard.total_bytes, 200, "cap respected in memory too");
        drop(guard);
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[tokio::test]
    async fn size_cap_respected_across_inserts() {
        let cache = test_cache("cap", 250);
        for i in 0..5 {
            let path = cache.covers_dir().join(format!("c{i}_300.img"));
            cache.write_entry(&path, &[i as u8; 100]).await.unwrap();
            let size = cache.cache_size_bytes();
            assert!(size <= 250, "size {size} over cap after insert {i}");
        }
        assert_eq!(cache.cache_size_bytes(), 200, "two entries fit the cap");
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn write_entry_sets_0600_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let cache = test_cache("perms", 10_000);
        let path = cache.covers_dir().join("perm_300.img");
        cache.write_entry(&path, &[7u8; 64]).await.unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "cover files must be 0600");
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[tokio::test]
    async fn read_missing_file_self_heals_index() {
        let cache = test_cache("selfheal", 10_000);
        let path = cache.covers_dir().join("gone_300.img");
        cache.write_entry(&path, &[5u8; 32]).await.unwrap();
        assert!(cache
            .lock_index()
            .unwrap()
            .entries
            .contains_key("gone_300.img"));

        // File vanishes behind the cache's back.
        std::fs::remove_file(&path).unwrap();
        let served = cache.read_cached(&path).await.unwrap();
        assert!(served.is_none(), "ENOENT must be reported as a miss");
        assert!(
            !cache
                .lock_index()
                .unwrap()
                .entries
                .contains_key("gone_300.img"),
            "stale index entry must be dropped (self-heal)"
        );
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[tokio::test]
    async fn empty_cached_file_treated_as_miss() {
        let cache = test_cache("empty", 10_000);
        let path = cache.covers_dir().join("zero_300.img");
        std::fs::write(&path, b"").unwrap();
        cache.ensure_hydrated().await.unwrap();
        assert!(cache
            .lock_index()
            .unwrap()
            .entries
            .contains_key("zero_300.img"));
        let served = cache.read_cached(&path).await.unwrap();
        assert!(served.is_none());
        assert!(!cache
            .lock_index()
            .unwrap()
            .entries
            .contains_key("zero_300.img"));
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[tokio::test]
    async fn hydrates_index_from_populated_dir_on_first_use() {
        // Cap 300: the 150 bytes of pre-existing files fit, the 200-byte
        // insert below forces exactly one eviction (the oldest file).
        let cache = test_cache("hydrate", 300);
        // Three pre-existing files with distinct mtimes (oldest first).
        let names = ["old_300.img", "mid_300.img", "new_300.img"];
        for (i, name) in names.iter().enumerate() {
            let path = cache.covers_dir().join(name);
            std::fs::write(&path, vec![i as u8; 50]).unwrap();
            let f = std::fs::File::options().write(true).open(&path).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(3600 - i as u64 * 60))
                .unwrap();
        }

        // First size read hydrates from a single directory listing.
        assert_eq!(cache.cache_size_bytes(), 150);
        {
            let guard = cache.lock_index().unwrap();
            assert!(guard.hydrated);
            assert_eq!(guard.entries.len(), 3);
            // mtime order: oldest at the LRU tail, newest at the head.
            assert_eq!(guard.tail.as_deref(), Some("old_300.img"));
            assert_eq!(guard.head.as_deref(), Some("new_300.img"));
        }

        // Hydration preserved LRU order: the *oldest* file is evicted first.
        let big = cache.covers_dir().join("big_300.img");
        cache.write_entry(&big, &[9u8; 200]).await.unwrap();
        assert!(!cache.covers_dir().join("old_300.img").exists());
        assert!(cache.covers_dir().join("new_300.img").exists());
        assert!(big.exists());
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    #[tokio::test]
    async fn clear_resets_index_and_size() {
        let cache = test_cache("clear", 10_000);
        let path = cache.covers_dir().join("c_300.img");
        cache.write_entry(&path, &[1u8; 100]).await.unwrap();
        assert_eq!(cache.cache_size_bytes(), 100);

        cache.clear().unwrap();
        assert_eq!(cache.cache_size_bytes(), 0);
        assert!(cache.covers_dir().is_dir(), "dir recreated for reuse");
        assert!(cache.lock_index().unwrap().hydrated);
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }

    /// Concurrent hits/stores from several tasks must keep the shared index
    /// consistent (the `Clone` handles share one `Arc<Mutex<…>>`).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_access_keeps_index_consistent() {
        let cache = test_cache("concurrent", 1_000);
        for i in 0..6 {
            let path = cache.covers_dir().join(format!("k{i}_300.img"));
            cache.write_entry(&path, &[i as u8; 100]).await.unwrap();
        }

        let mut handles = Vec::new();
        for task in 0..24 {
            let cache = cache.clone();
            handles.push(tokio::spawn(async move {
                let id = format!("k{}", task % 6);
                cache.get_or_fetch(&test_auth(), &id, "300").await
            }));
        }
        for handle in handles {
            let bytes = handle.await.unwrap().unwrap();
            assert_eq!(bytes.len(), 100);
        }

        let guard = cache.lock_index().unwrap();
        let sum: i64 = guard.entries.values().map(|e| e.size as i64).sum();
        assert_eq!(
            guard.total_bytes, sum,
            "index totals must match its entries"
        );
        assert!(guard.total_bytes <= 1_000, "cap holds under concurrency");
        drop(guard);
        std::fs::remove_dir_all(cache.covers_dir()).ok();
    }
}
