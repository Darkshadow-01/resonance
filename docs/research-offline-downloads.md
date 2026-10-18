# Offline Audio Downloads in Resonance — Research & Design

**Date:** 2026-09-06  
**Status:** Draft  
**Context:** Resonance is a Tauri v2 desktop Subsonic/Navidrome client that syncs library metadata into local SQLite and streams audio on demand. This document evaluates approaches for offline audio file downloads.

---

## Table of Contents

1. [Subsonic API Download Endpoint](#1-subsonic-api-download-endpoint)
2. [Approach A: Rust-Side Download Manager](#2-approach-a-rust-side-download-manager)
3. [Approach B: Tauri Command + Frontend Orchestration](#3-approach-b-tauri-command--frontend-orchestration)
4. [Approach C: Tauri Plugin Approach](#4-approach-c-tauri-plugin-approach)
5. [Storage Considerations](#5-storage-considerations)
6. [SQLite Schema for Offline State](#6-sqlite-schema-for-offline-state)
7. [Comparative Analysis](#7-comparative-analysis)
8. [Recommendation](#8-recommendation)

---

## 1. Subsonic API Download Endpoint

**Primary Source:** [Subsonic API Spec](https://subsonic.org/pages/api.jsp), [OpenSubsonic API](https://opensubsonic.netlify.app/docs/endpoints/download)

### Endpoint Specification

```
GET /rest/download?id=<trackId>&u=<user>&t=<token>&s=<salt>&v=1.16.1&c=resonance&f=json
```

| Parameter | Required | Description                                              |
| --------- | -------- | -------------------------------------------------------- |
| `id`      | Yes      | Track ID obtained from `getMusicDirectory` or `getAlbum` |
| `u`       | Yes*     | Username                                                 |
| `t`       | Yes*     | Authentication token: `md5(password + salt)`             |
| `s`       | Yes*     | Random salt string (≥6 chars)                            |
| `v`       | Yes      | Protocol version — use `1.16.1`                          |
| `c`       | Yes      | Client identifier — `resonance`                          |
| `f`       | No       | Response format — `json` preferred                       |

*Either `p` (cleartext password) or both `t` and `s` must be provided. Token auth is recommended since API 1.13.0.

### Key Behaviors

- **Returns binary audio data** on success (not JSON). The `f=json` parameter applies only to error responses.
- **No transcoding** — returns the original media file, unlike `stream` which may transcode.
- **Content-Type** is the audio MIME type (e.g., `audio/flac`, `audio/mpeg`).
- **Content-Length** header is present for deterministic progress tracking.
- **Navidrome extensions** include optional `maxBitRate`, `format`, and `timeOffset` parameters.

### Authentication in Resonance

Resonance already implements token-based auth in `subsonic_client.rs`:

```rust
// src-tauri/src/subsonic_client.rs
pub fn build_url(auth: &AuthConfig, endpoint: &str) -> String {
    format!(
        "{}{}?u={}&t={}&s={}&v=1.16.1&c=resonance&f=json",
        base, path, auth.username, auth.token, auth.salt
    )
}
```

The `AuthConfig` struct holds `server_url`, `username`, `token`, and `salt`. This same mechanism applies to the download endpoint — no additional auth work needed.

---

## 2. Approach A: Rust-Side Download Manager

A standalone Rust module that handles HTTP downloads, file I/O, and state tracking independently of the Tauri IPC boundary.

### Architecture

```
┌─────────────────────────────────────────────────────┐
│  Frontend (TypeScript)                              │
│  - Triggers download via invoke("download_track")   │
│  - Listens to progress events                       │
│  - Reads download state from DB via queries         │
└──────────────────────┬──────────────────────────────┘
                       │ Tauri IPC
┌──────────────────────▼──────────────────────────────┐
│  Rust Backend                                       │
│  ┌──────────────────────────────────────────────┐   │
│  │  download_manager.rs                         │   │
│  │  - DownloadManager struct (Arc<Mutex<...>>)  │   │
│  │  - tokio::spawn background tasks             │   │
│  │  - tokio::sync::Semaphore for concurrency    │   │
│  │  - Progress via tauri::Emitter               │   │
│  └──────────────────────────────────────────────┘   │
│  ┌──────────────────────────────────────────────┐   │
│  │  subsonic_client.rs (existing)               │   │
│  │  - build_download_url() — same auth pattern  │   │
│  └──────────────────────────────────────────────┘   │
│  ┌──────────────────────────────────────────────┐   │
│  │  db.rs / queries.rs (existing)               │   │
│  │  - download_states table                     │   │
│  └──────────────────────────────────────────────┘   │
└─────────────────────────────────────────────────────┘
```

### Core Implementation Pattern

```rust
use std::sync::Arc;
use tokio::sync::{Mutex, Semaphore};
use reqwest::Client;
use futures_util::StreamExt;

pub struct DownloadManager {
    client: Client,
    semaphore: Arc<Semaphore>,           // limits concurrent downloads
    active: Arc<Mutex<HashMap<String, DownloadTask>>>,
    app_handle: tauri::AppHandle,
}

struct DownloadTask {
    track_id: String,
    status: DownloadStatus,
    bytes_downloaded: u64,
    total_bytes: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed(String),
}

impl DownloadManager {
    pub fn new(app_handle: tauri::AppHandle, max_concurrent: usize) -> Self {
        Self {
            client: Client::new(),
            semaphore: Arc::new(Semaphore::new(max_concurrent)),
            active: Arc::new(Mutex::new(HashMap::new())),
            app_handle,
        }
    }

    pub async fn download_track(
        &self,
        auth: &AuthConfig,
        track_id: String,
        dest_path: PathBuf,
    ) -> Result<(), AppError> {
        // Acquire semaphore permit (blocks if at capacity)
        let permit = self.semaphore.clone().acquire_owned().await
            .map_err(|e| AppError::System(e.to_string()))?;

        // Build authenticated download URL
        let url = format!("{}&id={}", build_url(auth, "download"), &track_id);

        // Execute download with streaming
        let response = self.client.get(&url).send().await?;
        let total_size = response.content_length().unwrap_or(0);

        // Write to temp file first, rename on completion (atomicity)
        let tmp_path = dest_path.with_extension("download");
        let mut file = tokio::fs::File::create(&tmp_path).await?;
        let mut stream = response.bytes_stream();
        let mut downloaded: u64 = 0;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            tokio::io::copy(&mut chunk.as_ref(), &mut file).await?;
            downloaded += chunk.len() as u64;

            // Emit progress event to frontend
            self.app_handle.emit("download-progress", DownloadProgress {
                track_id: track_id.clone(),
                bytes_downloaded: downloaded,
                total_bytes: total_size,
            })?;
        }

        // Atomic rename: temp -> final
        tokio::fs::rename(&tmp_path, &dest_path).await?;

        // Update database
        self.update_db_status(&track_id, DownloadStatus::Completed, &dest_path).await?;

        drop(permit); // Release semaphore
        Ok(())
    }
}
```

### Pros

| Advantage               | Detail                                                                              |
| ----------------------- | ----------------------------------------------------------------------------------- |
| **Full control**        | Custom retry logic, pause/resume via HTTP Range headers, bandwidth throttling       |
| **Decoupled**           | Download manager has no dependency on Tauri runtime except for event emission       |
| **Testable**            | Core download logic can be tested with mock HTTP servers, no DOM/IPC mocking needed |
| **Atomic writes**       | Temp file + rename pattern prevents corrupt files on crash                          |
| **Concurrency control** | `tokio::sync::Semaphore` provides bounded parallelism                               |
| **Auth reuse**          | Same `build_url()` function already in `subsonic_client.rs`                         |

### Cons

| Disadvantage           | Detail                                                                           |
| ---------------------- | -------------------------------------------------------------------------------- |
| **More code**          | Must implement queue management, retry, pause/resume, progress tracking manually |
| **State coordination** | Must keep in-memory state and SQLite in sync                                     |
| **Crash recovery**     | Must detect orphaned `.download` temp files on startup                           |

### Relevant Crates

- `reqwest` (already in Cargo.toml) — HTTP client with streaming support
- `tokio` (dev-dependency, would move to runtime dependency) — async runtime
- `futures-util` — `StreamExt` for byte stream processing
- No additional crates needed

---

## 3. Approach B: Tauri Command + Frontend Orchestration

The frontend drives the download lifecycle through Tauri commands, with Rust handling HTTP and file I/O.

### Architecture

```
┌─────────────────────────────────────────────────────┐
│  Frontend (TypeScript)                              │
│  - Calls invoke("download_track", { trackId })     │
│  - Manages download queue in Zustand store         │
│  - Polls invoke("get_download_progress") or        │
│    listens to "download-progress" events           │
│  - Calls invoke("cancel_download", { trackId })    │
│  - Calls invoke("pause_download", { trackId })     │
└──────────────────────┬──────────────────────────────┘
                       │ Tauri IPC (one command per action)
┌──────────────────────▼──────────────────────────────┐
│  Rust Backend                                       │
│  - download_track(): spawns tokio task, returns ID │
│  - cancel_download(): signals CancellationToken    │
│  - get_download_status(): returns current state    │
│  - No queue management — frontend owns the queue   │
└─────────────────────────────────────────────────────┘
```

### Command Signatures

```rust
#[tauri::command]
async fn download_track(
    app: tauri::AppHandle,
    state: tauri::State<'_, DownloadState>,
    track_id: String,
) -> Result<String, AppError> {
    // Returns a download_id for tracking
    let download_id = uuid::Uuid::new_v4().to_string();
    let auth = state.get_auth()?;
    let dest = state.get_dest_path(&track_id)?;

    tokio::spawn(async move {
        // ... download logic ...
    });

    Ok(download_id)
}

#[tauri::command]
async fn cancel_download(
    state: tauri::State<'_, DownloadState>,
    download_id: String,
) -> Result<(), AppError> {
    // Signal cancellation via CancellationToken
    state.cancel(&download_id)
}

#[tauri::command]
async fn get_download_status(
    state: tauri::State<'_, DownloadState>,
) -> Result<Vec<DownloadStatusInfo>, AppError> {
    state.get_all_statuses()
}
```

### Frontend Pattern

```typescript
// Trigger download
const downloadId = await invoke<string>('download_track', { trackId: track.id });

// Listen to progress
listen<DownloadProgress>('download-progress', (event) => {
  if (event.payload.trackId === track.id) {
    updateProgress(event.payload);
  }
});

// Cancel
await invoke('cancel_download', { downloadId });
```

### Pros

| Advantage                | Detail                                                               |
| ------------------------ | -------------------------------------------------------------------- |
| **Simple Rust side**     | Each command is a small async function                               |
| **Frontend flexibility** | UI can batch downloads, reorder queue, show rich progress            |
| **Already familiar**     | Resonance already uses Tauri commands for sync, queries, star/unstar |
| **Event-based progress** | `app.emit()` broadcasts to frontend without polling                  |

### Cons

| Disadvantage            | Detail                                                                  |
| ----------------------- | ----------------------------------------------------------------------- |
| **IPC overhead**        | Each state check crosses the IPC boundary (JSON serialization)          |
| **Frontend complexity** | Queue management, retry logic, and state persistence live in TypeScript |
| **Crash fragility**     | If frontend crashes, orphaned Rust tasks continue but cannot be managed |
| **Mixed ownership**     | Download state split between frontend store and backend DB              |

---

## 4. Approach C: Tauri Plugin Approach

### tauri-plugin-upload

**Primary Source:** [Tauri Plugin Upload Docs](https://v2.tauri.app/plugin/upload/)

The official `tauri-plugin-upload` plugin provides both `upload()` and `download()` functions:

```typescript
import { download } from '@tauri-apps/plugin-upload';

await download(
  'https://server.example.com/rest/download?id=123&u=...',
  '/path/to/save/track.flac',
  (progress) => console.log(`Downloaded ${progress.progress} of ${progress.total}`),
  headers, // optional Map<string, string>
);
```

#### Limitations for Resonance

| Limitation                  | Impact                                                                                                     |
| --------------------------- | ---------------------------------------------------------------------------------------------------------- |
| **No queue management**     | Each `download()` call is fire-and-forget; no built-in concurrency control                                 |
| **No pause/resume**         | Cannot pause an in-progress download or resume with HTTP Range headers                                     |
| **No persistent state**     | Plugin does not track download history or state in any database                                            |
| **Auth header passing**     | Must construct full authenticated URL or pass auth as headers (Subsonic expects query params, not headers) |
| **No background execution** | Downloads are tied to the frontend invocation context                                                      |
| **Limited error handling**  | Basic error propagation, no retry logic                                                                    |

**Verdict:** `tauri-plugin-upload` is designed for simple "upload a file" or "download a file" scenarios. It lacks the queue management, persistence, and resilience features needed for a music app's offline download system. It could serve as a lightweight starting point but would need to be wrapped extensively.

### tauri-plugin-http

**Primary Source:** [Tauri Plugin HTTP Docs](https://github.com/tauri-apps/tauri-plugin-http)

Provides `fetch()` from JavaScript backed by a Rust HTTP client. Could be used to make the download request from the frontend, then write the response to disk using the `fs` plugin. However, this approach:

- Requires the frontend to handle chunked writes to disk
- Still lacks queue/concurrency management
- Introduces plugin dependency for what is essentially `reqwest` with extra indirection

**Verdict:** Not recommended for this use case.

### Custom Tauri Plugin

Building a custom `tauri-plugin-offline-downloads` plugin is possible but disproportionate for a single-app feature. Plugin architecture is designed for reusable components across the Tauri ecosystem.

**Verdict:** Over-engineered for a feature specific to Resonance.

---

## 5. Storage Considerations

### 5.1 File Location (Linux XDG)

**Primary Source:** [XDG Base Directory Specification](https://specifications.freedesktop.org/basedir/latest), [Tauri Path API](https://v2.tauri.app/reference/javascript/api/namespacepath/)

Tauri v2 provides cross-platform path resolution:

| Tauri Path Function    | Linux Resolution                                          | macOS Resolution                            | Windows Resolution                 |
| ---------------------- | --------------------------------------------------------- | ------------------------------------------- | ---------------------------------- |
| `app_data_dir()`       | `$XDG_DATA_HOME/<bundle_id>` → `~/.local/share/resonance` | `~/Library/Application Support/<bundle_id>` | `%APPDATA%/<bundle_id>`            |
| `app_cache_dir()`      | `$XDG_CACHE_HOME/<bundle_id>` → `~/.cache/resonance`      | `~/Library/Caches/<bundle_id>`              | `%LOCALAPPDATA%/<bundle_id>/cache` |
| `app_local_data_dir()` | `$XDG_DATA_HOME/<bundle_id>` → `~/.local/share/resonance` | `~/Library/Application Support/<bundle_id>` | `%LOCALAPPDATA%/<bundle_id>`       |

**Recommendation:** Use `app_cache_dir()` for downloaded audio files.

> **Reviewed 2026-10-18 — the recommendation stands as the _default_, and is now
> overridable.** The review's finding is not that the rationale above is wrong, but that
> it was never surfaced: "cache directories are expected to be disposable per XDG spec"
> means an _offline_ download — the whole point of the feature — can be purged by the
> system or a cleaner with no warning and no backup. Settings → Storage therefore shows
> the folder in use, states that consequence for the default, and lets the user point
> downloads at a directory they keep. The default is unchanged (still a cache path);
> what changed is that the trade-off is the user's to make rather than implicit, and an
> override is a recorded absolute path per download, so switching folders moves nothing
> and orphan nothing.

Rationale:

- Downloads are **re-fetchable** — if the user deletes them, they can be re-downloaded from the server
- Cache directories are expected to be disposable per XDG spec
- System disk cleanup tools (BleachBit, etc.) target cache dirs, which is appropriate for user-managed downloads
- Keeps user's `~/.local/share` clean for truly persistent data (SQLite DB, app state)

**Rust implementation:**

```rust
use tauri::Manager;

fn get_downloads_dir(app_handle: &tauri::AppHandle) -> PathBuf {
    app_handle.path().app_cache_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("downloads")
}

// Result: ~/.cache/resonance/downloads/ on Linux
```

**Subdirectory structure:**

```
~/.cache/resonance/downloads/
├── {track_id}.flac          # One file per track, named by Subsonic ID
├── {track_id}.mp3
├── {track_id}.download      # Temp file during download (atomic write)
└── ...
```

Using Subsonic track IDs as filenames avoids filename collisions and sanitization issues. The file extension can be determined from the Content-Type header or track metadata.

### 5.2 Cache Size Management

**Strategy: User-configurable limit with LRU eviction.**

```rust
pub struct CacheConfig {
    pub max_size_bytes: u64,         // e.g., 5 GB default
    pub warning_threshold: f64,      // e.g., 0.9 (90% full)
}

impl CacheConfig {
    pub fn default() -> Self {
        Self {
            max_size_bytes: 5 * 1024 * 1024 * 1024, // 5 GB
            warning_threshold: 0.9,
        }
    }
}

pub fn calculate_cache_size(downloads_dir: &Path) -> u64 {
    WalkDir::new(downloads_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
        .sum()
}

pub fn evict_oldest(downloads_dir: &Path, target_bytes: u64) -> Result<u64, AppError> {
    // Sort files by access time (atime), delete oldest until under target
    // ...
}
```

**Eviction approaches (choose one):**

| Approach                                    | Pros                           | Cons                                                |
| ------------------------------------------- | ------------------------------ | --------------------------------------------------- |
| **LRU by atime**                            | Simple, respects "last played" | Requires filesystem atime support (may be disabled) |
| **LRU by DB timestamp**                     | Reliable across filesystems    | Needs `last_played_at` column in tracks table       |
| **Manual only**                             | User has full control          | Poor UX for large libraries                         |
| **Hybrid: warn at 90%, auto-evict at 100%** | Balanced                       | More complex                                        |

**Recommendation:** LRU by DB timestamp with a configurable max size. Store `downloaded_at` in the `track_downloads` table (see Section 6). When cache exceeds the limit, delete the oldest downloaded tracks until under the threshold.

### 5.3 Concurrent Download Management

**Pattern: Bounded parallelism with `tokio::sync::Semaphore`**

```rust
// Allow 3 concurrent downloads by default
const DEFAULT_MAX_CONCURRENT: usize = 3;

pub struct DownloadManager {
    semaphore: Arc<Semaphore>,
    // ...
}

impl DownloadManager {
    pub fn new(max_concurrent: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max_concurrent)),
            // ...
        }
    }
}
```

**Considerations:**

- **Server-side:** Subsonic/Navidrome servers typically don't limit concurrent downloads per client, but hammering with too many parallel requests may trigger rate limiting or strain the server.
- **Network:** Too many concurrent downloads reduce per-stream throughput. 3-4 is a reasonable default.
- **Disk I/O:** Concurrent writes to the same filesystem are handled by the OS, but SSDs handle this better than HDDs. Not a concern for modern systems.
- **User preference:** Make concurrent limit configurable in settings (1-8 range).

---

## 6. SQLite Schema for Offline State

### 6.1 New Table: `track_downloads`

```sql
CREATE TABLE IF NOT EXISTS track_downloads (
    track_id TEXT PRIMARY KEY,
    file_path TEXT NOT NULL,
    file_size INTEGER NOT NULL DEFAULT 0,
    downloaded_at TEXT NOT NULL,              -- ISO 8601 timestamp
    last_played_at TEXT,                      -- ISO 8601 timestamp, for LRU eviction
    status TEXT NOT NULL DEFAULT 'completed', -- 'downloading' | 'completed' | 'failed'
    server_id TEXT,                           -- Subsonic server ID (for multi-server support)
    FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_track_downloads_status ON track_downloads(status);
CREATE INDEX IF NOT EXISTS idx_track_downloads_last_played ON track_downloads(last_played_at);
```

### 6.2 New Table: `download_queue` (optional, for persistence across restarts)

```sql
CREATE TABLE IF NOT EXISTS download_queue (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id TEXT NOT NULL,
    priority INTEGER NOT NULL DEFAULT 0,     -- Higher = more urgent
    requested_at TEXT NOT NULL,              -- When user queued the download
    status TEXT NOT NULL DEFAULT 'queued',   -- 'queued' | 'downloading' | 'completed' | 'failed' | 'cancelled'
    error_message TEXT,                      -- Last error if failed
    retry_count INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY(track_id) REFERENCES tracks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_download_queue_status ON download_queue(status);
CREATE INDEX IF NOT EXISTS idx_download_queue_priority ON download_queue(priority DESC);
```

### 6.3 Schema Design Rationale

| Column           | Purpose                                                                               |
| ---------------- | ------------------------------------------------------------------------------------- |
| `track_id` (PK)  | One download record per track. Subsonic IDs are globally unique.                      |
| `file_path`      | Absolute path to the downloaded file. Enables direct file access without recomputing. |
| `file_size`      | Disk space tracking for cache management. Avoids `fs::metadata` calls.                |
| `downloaded_at`  | Audit trail. Could be used for "recently downloaded" views.                           |
| `last_played_at` | LRU eviction signal. Updated when offline playback occurs.                            |
| `status`         | Distinguishes completed downloads from in-progress or failed ones.                    |
| `server_id`      | Future-proofing for multi-server support.                                             |

### 6.4 Queries

```sql
-- Check if a track is downloaded
SELECT * FROM track_downloads WHERE track_id = ?;

-- Get all downloaded tracks
SELECT t.*, td.file_path, td.downloaded_at
FROM tracks t
JOIN track_downloads td ON t.id = td.track_id
WHERE td.status = 'completed'
ORDER BY td.downloaded_at DESC;

-- Calculate total cache size
SELECT SUM(file_size) as total_bytes FROM track_downloads WHERE status = 'completed';

-- Get LRU tracks for eviction (oldest played first)
SELECT track_id, file_path, file_size, last_played_at
FROM track_downloads
WHERE status = 'completed'
ORDER BY last_played_at ASC NULLS FIRST
LIMIT ?;

-- Get queued downloads
SELECT dq.*, t.title, t.artist
FROM download_queue dq
JOIN tracks t ON dq.track_id = t.id
WHERE dq.status = 'queued'
ORDER BY dq.priority DESC, dq.requested_at ASC;
```

---

## 7. Comparative Analysis

| Criterion                 | A: Rust Download Manager       | B: Tauri Command + Frontend      | C: Tauri Plugin               |
| ------------------------- | ------------------------------ | -------------------------------- | ----------------------------- |
| **Implementation effort** | Medium-High                    | Medium                           | Low (but limited)             |
| **Testability**           | Excellent (Rust unit tests)    | Good (needs Tauri runtime)       | Low (plugin internals opaque) |
| **Crash resilience**      | High (Rust process persists)   | Medium (frontend crash orphaned) | Low (tied to JS context)      |
| **Pause/Resume**          | Native (Range headers)         | Possible but complex             | Not supported                 |
| **Queue management**      | Built-in (Rust data structure) | Frontend Zustand store           | Not supported                 |
| **Concurrency control**   | Semaphore (precise)            | Manual                           | None                          |
| **Progress reporting**    | `app.emit()` events            | `app.emit()` events              | Callback in JS                |
| **Auth handling**         | Reuses `build_url()`           | Reuses `build_url()`             | Must pass full URL/headers    |
| **Disk I/O**              | Rust native (tokio::fs)        | Rust native (tokio::fs)          | Plugin internals              |
| **State persistence**     | SQLite (Rust)                  | Split (Rust DB + TS store)       | None                          |
| **Cache management**      | Rust (walk dir, eviction)      | Rust + frontend trigger          | Not supported                 |
| **Dependencies added**    | None (uses existing reqwest)   | None                             | `tauri-plugin-upload`         |
| **Fits existing arch**    | Yes (extends subsonic_client)  | Yes (adds more commands)         | No (foreign abstraction)      |

---

## 8. Recommendation

### Primary Recommendation: Approach A (Rust-Side Download Manager)

**Rationale:**

1. **Architectural fit.** Resonance already has `SubsonicClient` as a concrete Rust module, `DbState` for database access, and `AppError` for error handling. A `DownloadManager` module extends this pattern naturally.

2. **Auth reuse.** The existing `build_url()` function in `subsonic_client.rs` handles token-based auth. The download endpoint uses the same auth scheme. No additional work needed.

3. **Crash resilience.** The Rust process persists even if the WebView crashes. Downloaded files are written atomically (temp + rename). SQLite state is updated on completion.

4. **Testability.** Per CONTEXT.md, the app values testable Rust modules. A `DownloadManager` can be tested with `mockito` or `wiremock` for HTTP mocking and in-memory SQLite for state — no Tauri runtime needed.

5. **Feature completeness.** Pause/resume, retry with backoff, concurrency limits, and cache management are all straightforward in Rust with `tokio` primitives. The plugin approach cannot support these.

6. **Performance.** No IPC overhead for progress updates (direct `app.emit()`). File I/O via `tokio::fs` is non-blocking. Semaphore-based concurrency is zero-cost when slots are available.

### Implementation Plan

**New files:**

- `src-tauri/src/download_manager.rs` — Core download logic
- `src-tauri/src/commands/download.rs` — Tauri command wrappers

**Modified files:**

- `src-tauri/src/db.rs` — Add `track_downloads` and `download_queue` tables
- `src-tauri/src/lib.rs` — Register download commands, initialize `DownloadManager`
- `src-tauri/src/queries.rs` — Add download-related queries
- `src-tauri/Cargo.toml` — Move `tokio` to runtime dependencies, add `futures-util`

**Key dependencies (all already available or standard):**

- `reqwest` (existing) — HTTP client
- `tokio` (move to runtime) — async runtime, Semaphore, CancellationToken
- `futures-util` (add) — StreamExt for byte streaming
- `rusqlite` (existing) — download state persistence

### Phased Delivery

| Phase                       | Scope                                                    | Effort   |
| --------------------------- | -------------------------------------------------------- | -------- |
| **P1: Basic download**      | `download_track` command, atomic writes, SQLite tracking | 2-3 days |
| **P2: Progress + events**   | Progress events via `app.emit()`, frontend progress UI   | 1-2 days |
| **P3: Queue + concurrency** | Semaphore-based parallelism, queue persistence in SQLite | 2-3 days |
| **P4: Pause/resume**        | HTTP Range header support, temp file persistence         | 1-2 days |
| **P5: Cache management**    | LRU eviction, size limits, settings UI                   | 1-2 days |

---

## Appendix A: Primary Sources

| Topic                          | Source          | URL                                                             |
| ------------------------------ | --------------- | --------------------------------------------------------------- |
| Subsonic API download endpoint | Subsonic.org    | https://subsonic.org/pages/api.jsp                              |
| OpenSubsonic download spec     | OpenSubsonic    | https://opensubsonic.netlify.app/docs/endpoints/download        |
| Subsonic authentication        | Subsonic.org    | https://subsonic.org/pages/api.jsp#authentication               |
| Tauri v2 commands              | Tauri Docs      | https://v2.tauri.app/develop/calling-rust                       |
| Tauri v2 path resolution       | Tauri Docs      | https://v2.tauri.app/reference/javascript/api/namespacepath/    |
| tauri-plugin-upload            | Tauri Docs      | https://v2.tauri.app/plugin/upload/                             |
| XDG Base Directory Spec        | freedesktop.org | https://specifications.freedesktop.org/basedir/latest           |
| Linux FHS directories          | ArchWiki        | https://wiki.archlinux.org/title/XDG_Base_Directory             |
| reqwest streaming downloads    | Rust Cookbook   | https://rustwiki.org/en/rust-cookbook/web/clients/download.html |
| Tauri v2 plugin ecosystem      | Tauri Releases  | https://v2.tauri.app/release/                                   |

## Appendix B: Existing Codebase References

| Module         | File                               | Relevance                                    |
| -------------- | ---------------------------------- | -------------------------------------------- |
| SubsonicClient | `src-tauri/src/subsonic_client.rs` | `build_url()` for auth, `AuthConfig` struct  |
| Database init  | `src-tauri/src/db.rs`              | Schema creation pattern, `DbState`           |
| Error types    | `src-tauri/src/error.rs`           | `AppError::Network`, `AppError::Storage`     |
| App entry      | `src-tauri/src/lib.rs`             | Plugin registration, command handler pattern |
| Cargo.toml     | `src-tauri/Cargo.toml`             | Existing deps: reqwest, rusqlite, serde      |
