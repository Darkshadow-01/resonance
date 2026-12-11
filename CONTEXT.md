# Resonance — Domain Context

Resonance is a desktop Subsonic/Navidrome client. It syncs library metadata from a remote Subsonic server into a local SQLite database, and plays audio streams from the server.

## Language

**Track**:
A single audio file in the library. Has a title, artist, album, duration, and a Subsonic ID. The smallest playable unit.
_Avoid_: Song, item, entry

**Album**:
A collection of Tracks by one Artist, ordered by track number. Identified by its Subsonic ID.
_Avoid_: Record, release

**Artist**:
A creator of Albums. Identified by its Subsonic ID.
_Avoid_: Band, musician

**Playlist**:
A user-curated ordered list of Tracks, stored on the Subsonic server. Distinct from Queue — Playlists are persistent, Queues are stored locally (SQLite) only and never on the server.
_Avoid_: List, collection

**Server snapshot**:
The ordered Track ids a Playlist had the last time the **server** reported it (sync, smart refresh, or a confirmed mutation), persisted in `playlist_snapshots`. This is the conflict baseline a queued mutation carries. It is never derived from `playlist_tracks`, which the optimistic local change mutates at enqueue.
_Avoid_: Local snapshot, cached order (those read as the local cache)

**Queue**:
The ordered list of Tracks prepared for playback. The rules (playing order, cursor, shuffle, repeat) are a value in `resonance-core` (`core/src/queue.rs`); a shell holds the instance and the webview renders its snapshot. Persisted locally to the SQLite `queue_state` table (debounced, per server) so it survives an app restart; never sent to the Subsonic server.
_Avoid_: Playlist (use Queue for playback, Playlist for persisted lists)

**Library**:
The user's full collection of Artists, Albums, and Tracks as stored in local SQLite. The source of truth for all metadata queries.
_Avoid_: Database, catalog

**Sync**:
The process of fetching library metadata from the Subsonic server into local SQLite. Fetches Artists, Albums, Tracks (per album), and Playlists. Does not download audio — streams are fetched on demand.
_Avoid_: Refresh, update, pull

**Star / Unstar**:
Marking or unmarking an entity (Track, Album, Artist) as a favorite. Persists to both the Subsonic server and local SQLite (offline mutations queue in the outbox). `star`/`starred` is the protocol/domain vocabulary; the **user-facing label is "favorites"** (heart button, Favorites shelf/section) — that shipped copy is not a vocabulary violation.
_Avoid_: Like, save (as verbs for this action)

**Stream URL**:
The webview-facing URL is the credential-free `stream://localhost/<id>` form — Rust resolves it at play time against saved credentials and serves the raw audio through the custom protocol. Short-lived: regenerated from auth state each time playback starts; `u`/`t`/`s` never appear in a media URL, the DOM, or the persisted queue — the salt/token pair itself lives in JS memory only for the session and in the OS keychain at rest (the native mobile player alone asks Rust to mint a direct signed URL via `mint_stream_url`).
_Avoid_: Audio URL, playback URL

**Cover art**:
Artwork associated with an Album or Track. Fetched from the Subsonic server via a constructed URL. Centralized in one helper function.
_Avoid_: Image, artwork, thumbnail

**Subsonic server**:
The remote music server (typically Navidrome) exposing the Subsonic API. The source of audio streams and the authority for playlists and starred items.
_Avoid_: Server, backend, Navidrome (use Subsonic server since the protocol is Subsonic-compatible)

## Architecture

**SubsonicClient**:
A concrete Rust module that wraps the Subsonic HTTP API. Builds authenticated URLs, defines deserialization structs for API responses, and executes requests. Capability methods are exposed through narrow client traits (`SyncApiClient`, `StarApiClient`, `RatingApiClient`, `ScrobbleApiClient`, …) so command handlers can be tested against fakes.
_Avoid_: SubsonicService, ApiClient

**SyncEngine**:
A Rust module that orchestrates library sync. Takes a database trait (testable with in-memory SQLite) and a progress callback. Public entry point is `sync_all()` with four private helpers. Does not depend on Tauri.
_Avoid_: SyncService, SyncWorker

**QueueClient**:
The webview's adapter over the shell's queue snapshot (`src/lib/stores/queue_client.ts`). It asks the shell for every operation and keeps the returned snapshot for rendering; it holds no rules. Its `QueueApi` is the seam tests replace.
Restoring a queue is a core decision: the client passes the local and server states to `queue_adopt` and renders the result.
_Avoid_: QueueManager (removed), PlayerQueue

**QueuedTrack**:
A minimal track representation for the queue: `id`, `url` (a credential-free `stream://` URL), `title`, `artist`, `duration`, `cover_art`, `starred`, plus optional ReplayGain fields (`track_gain`/`album_gain`/`track_peak`). PlayerStore maps `TrackRow` → `QueuedTrack` before handing off to QueueClient, which never sees the full `TrackRow`.
_Avoid_: QueueItem, PlaybackTrack

**AudioController**:
A TypeScript interface (`src/lib/stores/audio_controller.ts`) with three implementations. `RustAudioController` is the desktop default: it drives the Rust engine (`src-tauri/src/audio/`) over Tauri IPC — symphonia decodes, cpal outputs, and the engine owns gapless seams, crossfade, EQ, and ReplayGain. `HtmlAudioController` wraps the webview's `<audio>` element and is used only when the engine cannot open an output device (it is also what browser-only tests use). `NativeAudioController` wraps the native-audio plugin on mobile. PlayerStore calls `play`, `pause`, `seek`, `set_volume`, … on whichever controller is bound; only the Rust and native paths cross the Tauri boundary, while the HTML path plays the credential-free `stream://` URL.
_Avoid_: AudioEngine (removed — it was a `rodio` wrapper that no longer exists; the current engine lives under `src-tauri/src/audio/` and is surfaced as `RustAudioController`), PlaybackEngine
