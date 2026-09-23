# Resonance — Domain Context

Resonance is a desktop/Android Subsonic/Navidrome client. It syncs library metadata from a remote Subsonic server into a local SQLite database, and plays audio streams from the server.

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
A user-curated ordered list of Tracks, stored on the Subsonic server. Distinct from Queue — Playlists are persistent, Queues are ephemeral.
_Avoid_: List, collection

**Queue**:
The runtime ordered list of Tracks prepared for playback. Owned by the player. A snapshot (tracks, index, shuffle, repeat) persists to local SQLite so the Queue can restore on next launch; never synced to the server. Distinct from Playlist.
_Avoid_: Playlist (use Queue for playback, Playlist for persisted lists)

**Library**:
The user's full collection of Artists, Albums, and Tracks as stored in local SQLite. The source of truth for all metadata queries.
_Avoid_: Database, catalog

**Sync**:
The process of fetching library metadata from the Subsonic server into local SQLite. Fetches Artists, Albums, Tracks (per album), and Playlists. Does not download audio — streams are fetched on demand.
_Avoid_: Refresh, update, pull

**Star / Unstar**:
Marking or unmarking an entity (Track, Album, Artist) as a favorite. Persists to both the Subsonic server and local SQLite.
_Avoid_: Favorite, like, save

**Stream URL**:
An authenticated Subsonic URL that serves the raw audio for a Track. Built from server credentials. Short-lived — regenerated from auth state each time playback starts.
_Avoid_: Audio URL, playback URL

**Cover art**:
Artwork associated with an Album or Track. Fetched from the Subsonic server via a constructed URL. Centralized in one helper function.
_Avoid_: Image, artwork, thumbnail

**Subsonic server**:
The remote music server (typically Navidrome) exposing the Subsonic API. The source of audio streams and the authority for playlists and starred items.
_Avoid_: Server, backend, Navidrome (use Subsonic server since the protocol is Subsonic-compatible)

## Architecture

**SubsonicClient**:
A concrete Rust module that wraps the Subsonic HTTP API. Builds authenticated URLs, defines deserialization structs for API responses, and executes requests. Implements `SyncApiClient` and `StarApiClient` traits — adapters for sync and star operations respectively.
_Avoid_: SubsonicService, ApiClient

**SyncEngine**:
A Rust module that orchestrates library sync. Takes a database trait (testable with in-memory SQLite) and a progress callback. Public entry point is `sync_all()` with four private helpers. Does not depend on Tauri.
_Avoid_: SyncService, SyncWorker

**QueueManager**:
A TypeScript class managing the ephemeral playback queue. Owns queue state, shuffle/repeat mode, and navigation logic (next/prev). Pure state machine — no audio, no auth, no URL construction. Testable without DOM or IPC mocking.
_Avoid_: PlayerQueue, PlaybackManager

**QueuedTrack**:
A minimal track representation for the queue: `id`, `url`, `title`, `artist`, `duration`, `cover_art`, `starred`. PlayerStore maps `TrackRow` → `QueuedTrack` before handing off to QueueManager. QueueManager never sees the full `TrackRow`.
_Avoid_: QueueItem, PlaybackTrack

**AudioEngine**:
Desktop playback backend. A Rust struct wrapping `rodio::Player`, managed as Tauri state. Handles decode + output for local files and streams.
_Avoid_: AudioPlayer, PlaybackEngine (and do not use for Android — that is NativeAudio)

**NativeAudio**:
Android playback backend. Provided by the native-audio plugin (ExoPlayer + MediaSessionService). Owns background playback, media notification, and lock-screen controls on Android. Desktop uses AudioEngine instead.
_Avoid_: AudioEngine (desktop-only), MediaPlayer

**PlaybackRouter**:
A TypeScript module that resolves playback sources (local file vs remote stream) and builds authenticated Subsonic stream URLs. Accepts `AuthLike` and `DownloadsLike` dependencies via constructor (dependency injection). Maps `TrackRow` → `QueuedTrack`. Does not import singletons directly — testable via injected seams.
_Avoid_: StreamResolver, UrlBuilder
