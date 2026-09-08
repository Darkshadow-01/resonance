# Phase 3: Offline Downloads + Delta Sync

**Date:** 2026-09-06
**Status:** Planning
**Predecessor:** Phase 2 (Complete)

---

## Goal

Complete the local-first promise with offline audio file downloads and delta sync. Users can download tracks/albums/playlists for offline listening, and the app efficiently syncs only changed metadata.

---

## Functional Requirements

### Offline Downloads

| ID     | Requirement                                                 | Priority |
| ------ | ----------------------------------------------------------- | -------- |
| FR-001 | Download individual tracks via Subsonic `download` endpoint | P0       |
| FR-002 | Download entire albums (all tracks)                         | P0       |
| FR-003 | Download entire playlists (all tracks)                      | P0       |
| FR-004 | Show download progress per track (bytes downloaded / total) | P0       |
| FR-005 | Cancel in-progress downloads                                | P0       |
| FR-006 | Play downloaded tracks offline (local file path)            | P0       |
| FR-007 | "Downloaded" indicator on tracks/albums/playlists           | P0       |
| FR-008 | "Show Downloaded Only" filter in library views              | P1       |
| FR-009 | Download queue with concurrency limit (default: 3)          | P1       |
| FR-010 | Retry failed downloads (manual + auto with backoff)         | P1       |
| FR-011 | Pause/resume downloads via HTTP Range headers               | P2       |
| FR-012 | Cache size limit with LRU eviction                          | P1       |
| FR-013 | "Clear Cache" button in Settings                            | P1       |
| FR-014 | Storage usage display in Settings                           | P1       |

### Delta Sync

| ID     | Requirement                                          | Priority |
| ------ | ---------------------------------------------------- | -------- |
| FR-015 | Check `getScanStatus` for library changes            | P0       |
| FR-016 | Fetch changed artists/albums/tracks via `getIndexes` | P0       |
| FR-017 | Update local SQLite with changed records             | P0       |
| FR-018 | Delta sync on app launch (background)                | P0       |
| FR-019 | Manual "Re-sync" triggers full sync (existing)       | P0       |

---

## Non-Functional Requirements

| ID      | Requirement             | Target                                       |
| ------- | ----------------------- | -------------------------------------------- |
| NFR-001 | Download throughput     | > 10 MB/s on local network                   |
| NFR-002 | Concurrent downloads    | 3 default, configurable 1-8                  |
| NFR-003 | Atomic file writes      | Temp file + rename pattern                   |
| NFR-004 | Crash recovery          | Detect orphaned `.download` files on startup |
| NFR-005 | Offline playback        | Seamless switch from stream to local file    |
| NFR-006 | Cache limit enforcement | Warn at 90%, auto-evict at 100%              |
| NFR-007 | Delta sync speed        | < 5s for typical library changes             |
| NFR-008 | Database consistency    | Foreign keys, WAL mode, cascade deletes      |

---

## Data Model

### New Table: `track_downloads`

```sql
CREATE TABLE IF NOT EXISTS track_downloads (
    track_id TEXT PRIMARY KEY,
    file_path TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    downloaded_at TEXT NOT NULL,
    last_played_at TEXT,
    status TEXT NOT NULL DEFAULT 'completed',
    FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_track_downloads_status ON track_downloads(status);
CREATE INDEX IF NOT EXISTS idx_track_downloads_last_played ON track_downloads(last_played_at);
```

### New Table: `download_queue`

```sql
CREATE TABLE IF NOT EXISTS download_queue (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 0,
    requested_at TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued',
    error_message TEXT,
    retry_count INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_download_queue_status ON download_queue(status);
CREATE INDEX IF NOT EXISTS idx_download_queue_priority ON download_queue(priority DESC);
```

---

## API Contract

### Subsonic Endpoint

```
GET /rest/download?id=<trackId>&u=<user>&t=<token>&s=<salt>&v=1.16.1&c=resonance
```

- Returns binary audio data (not JSON)
- Content-Length header present for progress tracking
- No transcoding — original file

### New Tauri IPC Commands

| Command                 | Args                  | Returns                      | Description                     |
| ----------------------- | --------------------- | ---------------------------- | ------------------------------- |
| `download_track`        | `track_id: String`    | `String` (download_id)       | Start downloading a track       |
| `download_album`        | `album_id: String`    | `Vec<String>` (download_ids) | Download all tracks in album    |
| `download_playlist`     | `playlist_id: String` | `Vec<String>` (download_ids) | Download all tracks in playlist |
| `cancel_download`       | `download_id: String` | `()`                         | Cancel an in-progress download  |
| `get_download_status`   | none                  | `Vec<DownloadStatusInfo>`    | Get all active/queued downloads |
| `is_track_downloaded`   | `track_id: String`    | `bool`                       | Check if track is downloaded    |
| `get_downloaded_tracks` | none                  | `Vec<DownloadedTrackInfo>`   | List all downloaded tracks      |
| `delete_download`       | `track_id: String`    | `()`                         | Remove downloaded file          |
| `get_cache_size`        | none                  | `u64`                        | Total bytes of downloaded files |
| `clear_cache`           | none                  | `()`                         | Delete all downloaded files     |
| `get_storage_usage`     | none                  | `StorageUsage`               | Cache size + limits             |
| `run_delta_sync`        | none                  | `DeltaSyncResult`            | Check for and apply changes     |

### New IPC Types

```rust
#[derive(Serialize)]
pub struct DownloadStatusInfo {
    pub download_id: String,
    pub track_id: String,
    pub track_title: String,
    pub artist: String,
    pub status: String, // "queued" | "downloading" | "completed" | "failed" | "cancelled"
    pub bytes_downloaded: u64,
    pub total_bytes: u64,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct DownloadedTrackInfo {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub file_path: String,
    pub file_size: u64,
    pub downloaded_at: String,
}

#[derive(Serialize)]
pub struct StorageUsage {
    pub cache_size_bytes: u64,
    pub track_count: u32,
    pub max_size_bytes: u64,
    pub usage_percent: f64,
}

#[derive(Serialize)]
pub struct DeltaSyncResult {
    pub artists_added: u32,
    pub artists_updated: u32,
    pub albums_added: u32,
    pub albums_updated: u32,
    pub tracks_added: u32,
    pub tracks_updated: u32,
    pub playlists_updated: u32,
}
```

---

## Architecture

### New Files

| File                                 | Purpose                                                    |
| ------------------------------------ | ---------------------------------------------------------- |
| `src-tauri/src/download_manager.rs`  | Core download logic: HTTP, file I/O, concurrency, progress |
| `src-tauri/src/commands/download.rs` | Tauri command wrappers                                     |
| `src/lib/services/download.ts`       | Frontend IPC wrappers                                      |
| `src/lib/stores/downloads.svelte.ts` | Download state store (active downloads, progress)          |
| `src/routes/downloads/+page.svelte`  | Downloads page (active + completed)                        |

### Modified Files

| File                                          | Change                                                 |
| --------------------------------------------- | ------------------------------------------------------ |
| `src-tauri/src/db.rs`                         | Add `track_downloads` and `download_queue` tables      |
| `src-tauri/src/lib.rs`                        | Register download commands, initialize DownloadManager |
| `src-tauri/src/queries.rs`                    | Add download-related queries                           |
| `src-tauri/Cargo.toml`                        | Add `futures-util` dependency                          |
| `src/routes/album/[id]/+page.svelte`          | Add download button                                    |
| `src/routes/artist/[id]/+page.svelte`         | Add download button per album                          |
| `src/routes/playlists/+page.svelte`           | Add download button per playlist                       |
| `src/routes/playlist/[id]/+page.svelte`       | Add download button                                    |
| `src/routes/settings/+page.svelte`            | Add storage usage + clear cache                        |
| `src/lib/components/Library/TrackRow.svelte`  | Add downloaded indicator                               |
| `src/lib/components/Library/AlbumCard.svelte` | Add downloaded indicator                               |
| `src/lib/stores/player.svelte.ts`             | Play from local file if downloaded                     |
| `src/lib/services/subsonic.ts`                | Add `buildDownloadUrl()`                               |
| `src-tauri/src/subsonic_client.rs`            | Add `build_download_url()`                             |

### Data Flow

```
User clicks Download
  → Frontend: invoke("download_track", { trackId })
  → Rust: DownloadManager queues task
  → Rust: Acquire semaphore permit (max 3 concurrent)
  → Rust: Build authenticated download URL
  → Rust: HTTP GET with streaming response
  → Rust: Write to temp file (.download extension)
  → Rust: Emit "download-progress" events to frontend
  → Rust: Atomic rename temp → final
  → Rust: Insert into track_downloads table
  → Rust: Remove from download_queue
  → Frontend: Update downloads store
  → Frontend: Show "downloaded" indicator

Playback (offline):
  → Player checks is_track_downloaded(trackId)
  → If yes: play from local file path
  → If no: stream from server (existing)
```

---

## UI Principles

- Download icon: cloud-download from Lucide
- Progress: circular progress indicator on track/album card
- Downloaded indicator: filled cloud-check icon
- Downloads page: list of active downloads with progress bars, completed downloads below
- Empty state: "No downloads yet" with browse button
- Settings: storage bar showing usage (e.g., "2.3 GB of 5 GB used")

---

## Gaps (vs Research Doc)

| Gap                                                | Notes                                               |
| -------------------------------------------------- | --------------------------------------------------- |
| Research doc recommends `futures-util`             | Not in Cargo.toml yet — add it                      |
| Research doc mentions `uuid` crate                 | Not needed — use track_id as download identifier    |
| Research doc mentions `server_id` column           | Skip for now (single-server) — add in Phase 5       |
| Research doc mentions `download_queue` persistence | Implement, but queue also lives in memory for speed |

---

## Explicit Deferred Work

1. **Multi-server support** — Phase 5
2. **Background download on mobile** — Phase 2 (Tauri mobile)
3. **Download quality selection** — Future enhancement
4. **Download scheduling** — Future enhancement
5. **Bandwidth throttling** — Future enhancement

---

## Implementation Notes

### Atomic File Writes

```rust
// Write to temp file first
let tmp_path = dest_path.with_extension("download");
let mut file = tokio::fs::File::create(&tmp_path).await?;
// ... write bytes ...
// Atomic rename on completion
tokio::fs::rename(&tmp_path, &dest_path).await?;
```

### Crash Recovery

On app startup, scan downloads directory for `.download` files and delete them (orphaned temp files).

### LRU Eviction

```sql
-- Get oldest played tracks for eviction
SELECT track_id, file_path, file_size
FROM track_downloads
WHERE status = 'completed'
ORDER BY last_played_at ASC NULLS FIRST
LIMIT ?;
```

### Offline Playback

When player receives a track to play:

1. Check `track_downloads` table for the track
2. If found and file exists: play from local path
3. If not: stream from server (existing behavior)

### Delta Sync

```rust
// On app launch
let scan_status = client.get_scan_status()?;
if scan_status.dirty {
    let indexes = client.get_indexes(last_modified)?;
    // Update artists, albums, tracks based on changes
    sync_engine.apply_delta(indexes)?;
}
```
