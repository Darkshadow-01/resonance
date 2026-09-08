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

17 commands registered:

1. `start_sync` — Trigger library sync
2. `star_entity_cmd` — Star/unstar entity
3. `get_all_artists` — List artists
4. `get_artist` — Single artist
5. `get_all_albums` — List albums
6. `get_albums_by_artist` — Albums for artist
7. `get_tracks_by_album` — Tracks for album
8. `get_starred` — Starred items
9. `get_playlists` — List playlists
10. `get_playlist_tracks` — Playlist tracks
11. `search_local` — FTS5 search
12. `audio_play` — Play audio
13. `audio_pause` — Pause
14. `audio_resume` — Resume
15. `audio_stop` — Stop
16. `audio_seek` — Seek
17. `audio_set_volume` — Set volume
18. `audio_get_position` — Get position
