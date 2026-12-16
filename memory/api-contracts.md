# API Contracts

## Subsonic API Endpoints Used

### Auth

- **ping** — Verify connectivity and credentials
  - Request: `GET /rest/ping?u=&t=&s=&v=1.16.1&c=resonance&f=json`
  - Response: `{"subsonic-response": {"status": "ok|failed", ...}}`

### Library

- **getArtists** — Fetch all artists (indexed by letter)
  - Response: `{"artists": {"index": [{"artist": [...]}]}}`

- **getAlbumList2** — Paginated album list (type=newest)
  - Params: `&type=newest&size=500&offset=N`
  - Response: `{"albumList2": {"album": [...]}}`

- **getAlbum** — Album detail with songs
  - Params: `&id=ALBUM_ID`
  - Response: `{"album": {"song": [...]}}`

### Playlists

- **getPlaylists** — List all playlists
  - Response: `{"playlists": {"playlist": [...]}}`

- **getPlaylist** — Playlist tracks
  - Params: `&id=PLAYLIST_ID`
  - Response: `{"playlist": {"entry": [...]}}`

### Star/Unstar

- **star** — Mark entity as favorite
  - Params: `&id=ENTITY_ID`
  - Response: `{"subsonic-response": {"status": "ok"}}`

- **unstar** — Remove favorite
  - Params: `&id=ENTITY_ID`
  - Response: `{"subsonic-response": {"status": "ok"}}`

### Streaming

- **stream** — Audio stream URL
  - Params: `&id=TRACK_ID`
  - Returns: Raw audio bytes

### Cover Art

- **getCoverArt** — Album/artist artwork
  - Params: `&id=COVER_ID&size=N`
  - Returns: Image bytes

## Auth Model

All requests include:

- `u` — username
- `t` — MD5(password + salt) token
- `s` — random salt
- `v` — API version (1.16.1)
- `c` — client name ("resonance")
- `f` — format ("json")

## Tauri IPC Commands

27 commands registered:

1. `start_sync` — Trigger full library sync
2. `run_delta_sync` — Trigger incremental sync (returns DeltaSyncResult)
3. `update_auth` — Store auth credentials in memory
4. `star_entity_cmd` — Star/unstar entity
5. `get_all_artists` — List artists
6. `get_artist` — Single artist
7. `get_all_albums` — List albums
8. `get_albums_by_artist` — Albums for artist
9. `get_tracks_by_album` — Tracks for album
10. `get_starred` — Starred items
11. `get_playlists` — List playlists
12. `get_playlist_tracks` — Playlist tracks
13. `search_local` — FTS5 search
14. `download_track` — Download track for offline
15. `cancel_download` — Cancel active download
16. `get_download_status` — Check download status
17. `is_track_downloaded` — Check if track is cached
18. `get_downloaded_tracks` — List cached tracks
19. `delete_download` — Remove cached track
20. `get_cache_size` — Total cache size in bytes
21. `clear_cache` — Remove all cached tracks
22. `get_storage_usage` — Cache size + track count
23. `get_lru_tracks` — Least recently used tracks
24. `evict_cache` — Remove oldest tracks until under limit
25. `set_max_cache_size` — Configure cache limit
26. `get_max_cache_size` — Read cache limit
27. `download_album_tracks` — Download all tracks in album
