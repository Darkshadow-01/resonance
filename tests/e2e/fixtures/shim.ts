import { DEMO_SERVER, library, type Library } from './library';

/**
 * Everything that runs *inside the page* to stand in for the Tauri IPC layer.
 *
 * `tauriShimMain` is serialised with `fn.toString()` and injected with
 * `page.addInitScript()` — so it must be completely self-contained: no imports,
 * no closure over module scope, all data arriving through `cfg`. (Importing
 * `@tauri-apps/api/mocks` is not an option: Playwright init scripts are
 * classic scripts, and that module is ESM.)
 *
 * The shape mirrors the real runtime, and mirrors `mocks.js` (the shipped * Tauri mock) where it can:
 *   - `__TAURI_INTERNALS__`        invoke / transformCallback / runCallback
 *   - `__TAURI_EVENT_PLUGIN_INTERNALS__`  unregisterListener
 *   - `__TAURI_OS_PLUGIN_INTERNALS__`     platform()/eol() value lookups
 *
 * Every IPC command the app can send has an explicit handler keyed in
 * `handlers` below. A command that is *not* in the map returns `[]` (the
 * safest default for list-returning callers), is recorded in
 * `window.__TAURI_SHIM__.unmatchedCommands`, and warns on the console — the
 * fixture's global `afterEach` fails any test whose page saw an unmatched
 * command, so a new Rust command can never go silently unmodelled.
 */

export interface ShimConfig {
  authenticated: boolean;
  library: Library;
  /** Initial secure-storage contents, keyed by the plugin's prefixed key. */
  storage: Record<string, string>;
  /**
   * Ticket 45 — evidence of a sync in flight. When set, `start_sync` emits
   * two `sync-progress` events and then never resolves, so the home route
   * keeps its SyncProgressBar up long enough to photograph. Off by default:
   * a hanging sync in any other test would be a slow, confusing failure.
   */
  syncNeverCompletes?: boolean;
  /**
   * Make `audio_engine_start` reject, which is how the app reaches its
   * `HtmlAudioController` fallback on desktop (the browser-player safety net).
   * The signal line then renders its longest branch:
   * `… → browser output · HTML fallback (not gapless)`.
   */
  engineUnavailable?: boolean;
}

export function tauriShimMain(cfg: ShimConfig): void {
  type Args = Record<string, unknown> | undefined;
  type Handler = (args: Args) => unknown;

  const win = window as unknown as Record<string, unknown>;
  const lib = cfg.library;

  const str = (value: unknown, fallback = ''): string =>
    typeof value === 'string' ? value : fallback;
  const num = (value: unknown, fallback = 0): number =>
    typeof value === 'number' ? value : fallback;

  // ---------------------------------------------------------------- the queue
  //
  // The rules live in Rust; this is the shell's stand-in, so it answers the
  // same commands with the same shapes.
  type QueueTrack = {
    id: string;
    title: string;
    artist: string;
    duration: number;
    cover_art: string | null;
    starred: string | null;
  };
  type QueueRepeat = 'off' | 'all' | 'one';
  const queue = {
    tracks: [] as QueueTrack[],
    original: [] as QueueTrack[],
    index: null as number | null,
    shuffle: false,
    repeat: 'off' as QueueRepeat,
  };
  function queueCurrent(): QueueTrack | null {
    if (queue.index === null) return null;
    return queue.tracks[queue.index] ?? null;
  }
  function queuePeek(): QueueTrack | null {
    if (queue.tracks.length === 0) return null;
    if (queue.repeat === 'one') return queueCurrent();
    if (queue.index !== null && queue.index < queue.tracks.length - 1) {
      return queue.tracks[queue.index + 1] ?? null;
    }
    if (queue.repeat === 'all') return queue.tracks[0] ?? null;
    return null;
  }
  function queueSnapshot() {
    return {
      queue: [...queue.tracks],
      current_index: queue.index,
      current_track: queueCurrent(),
      peek_next: queuePeek(),
      shuffle: queue.shuffle,
      repeat: queue.repeat,
    };
  }
  function queueStayed() {
    return { snapshot: queueSnapshot(), moved_to: null };
  }
  function queueAdvance(): QueueTrack | null {
    if (queue.tracks.length === 0) return null;
    if (queue.repeat === 'one') return queueCurrent();
    if (queue.index !== null && queue.index < queue.tracks.length - 1) {
      queue.index += 1;
      return queueCurrent();
    }
    if (queue.repeat === 'all') {
      queue.index = 0;
      return queueCurrent();
    }
    return null;
  }
  function queueRetreat(): QueueTrack | null {
    if (queue.tracks.length === 0) return null;
    if (queue.index !== null && queue.index > 0) queue.index -= 1;
    return queueCurrent();
  }

  // ---------------------------------------------------------------- runtime
  const callbacks = new Map<number, (data: unknown) => void>();
  /** event name -> registered callback ids (mirrors mocks.js listeners map). */
  const listeners = new Map<string, number[]>();
  let nextCallbackId = 1;
  let nextEventId = 1;

  function transformCallback(callback: (data: unknown) => void, once = false): number {
    const id = nextCallbackId++;
    callbacks.set(id, (data) => {
      if (once) callbacks.delete(id);
      callback(data);
    });
    return id;
  }

  function runCallback(id: number, data: unknown): void {
    const callback = callbacks.get(id);
    if (callback) {
      callback(data);
    } else {
      console.warn(`[tauri-shim] no callback registered for id ${id}`);
    }
  }

  function unregisterCallback(id: number): void {
    callbacks.delete(id);
  }

  function unregisterListener(_event: string, id: number): void {
    unregisterCallback(id);
  }

  const state = {
    unmatchedCommands: [] as string[],
    storage: new Map<string, string>(Object.entries(cfg.storage)),
    downloads: [...lib.downloads],
    defaultDownloadsDir: '/home/user/.cache/resonance/downloads',
    downloadsDir: '/home/user/.cache/resonance/downloads',
  };

  // -------------------------------------------------------- helper queries
  const albumById = (id: string) => lib.albums.find((a) => a.id === id) ?? null;
  const artistById = (id: string) => lib.artists.find((a) => a.id === id) ?? null;
  const tracksOfAlbum = (albumId: string) => lib.tracks.filter((t) => t.album_id === albumId);

  /**
   * AlbumPage window (mirrors src-tauri/src/queries/albums.rs): null limit
   * means "everything from offset", and `has_more` says whether any rows lie
   * past the window — the browse/genre grids read both fields.
   */
  const pageOf = (rows: typeof lib.albums, args: Args) => {
    const offset = Math.max(0, num(args?.offset, 0));
    const limit = args?.limit == null ? rows.length : Math.max(0, num(args?.limit, 0));
    const albums = rows.slice(offset, offset + limit);
    return { albums, has_more: offset + albums.length < rows.length };
  };

  /** Backend `SEARCH_PAGE_DEFAULT` — the page `search_local` serves when no
   *  limit is sent (and the size a load-more asks for). */
  const SEARCH_PAGE = 30;

  function searchResults(query: string) {
    const q = query.trim().toLowerCase();
    const hit = (haystack: string | null | undefined) =>
      !!haystack && haystack.toLowerCase().includes(q);
    // `has_more` mirrors the real limit+1 probe: exact per section, false when
    // the fixture holds no further row (the page reads it to gate Load more).
    const page = <T>(rows: T[]) => ({
      rows: rows.slice(0, SEARCH_PAGE),
      has_more: rows.length > SEARCH_PAGE,
    });
    if (!q) {
      return {
        artists: [],
        albums: [],
        tracks: [],
        has_more: { artists: false, albums: false, tracks: false },
      };
    }
    const artists = page(lib.artists.filter((a) => hit(a.name)));
    const albums = page(lib.albums.filter((a) => hit(a.name) || hit(a.artist)));
    const tracks = page(lib.tracks.filter((t) => hit(t.title) || hit(t.artist) || hit(t.album)));
    return {
      artists: artists.rows,
      albums: albums.rows,
      tracks: tracks.rows,
      has_more: {
        artists: artists.has_more,
        albums: albums.has_more,
        tracks: tracks.has_more,
      },
    };
  }

  function storageUsage() {
    return {
      cache_size_bytes: state.downloads.reduce((sum, d) => sum + d.file_size, 0),
      track_count: state.downloads.length,
    };
  }

  /**
   * Reachability rule for `ping_server`: hosts that look bogus are treated as
   * unreachable (this is what a DNS failure looks like to the Rust side), so
   * the login error path is exercised without any real network I/O. Every
   * other host answers successfully.
   */
  function isReachable(serverUrl: string): boolean {
    try {
      const host = new URL(serverUrl).hostname.toLowerCase();
      return !/(^|\.)(invalid|unreachable|nonexistent)(\.|$)/.test(host);
    } catch {
      return false;
    }
  }

  // ------------------------------------------------------------- commands
  const handlers: Record<string, Handler> = {
    // --- auth / session ---------------------------------------------------
    update_auth: () => null,
    // Rust derives md5(password + salt); the shim models the response shape
    // only ({ token, salt }) and deliberately never reads args.password.
    derive_subsonic_token: (args) => ({
      token: 'e2e0e2e0e2e0e2e0e2e0e2e0e2e0e2e0',
      salt: str(args?.salt),
    }),
    ping_server: (args) => {
      const serverUrl = str(args?.serverUrl);
      if (isReachable(serverUrl)) return null;
      throw { message: `error sending request for url (${serverUrl}/rest/ping.view)` };
    },

    // --- library reads ----------------------------------------------------
    get_all_albums: (args) => {
      const offset = args?.offset == null ? 0 : num(args.offset);
      const limit = args?.limit == null ? lib.albums.length : num(args.limit);
      return lib.albums.slice(offset, offset + limit);
    },
    get_all_artists: (args) => {
      const offset = args?.offset == null ? 0 : num(args.offset);
      const limit = args?.limit == null ? lib.artists.length : num(args.limit);
      return lib.artists.slice(offset, offset + limit);
    },
    get_album_by_id: (args) => albumById(str(args?.albumId)),
    get_album_fallback: (args) => {
      const album = albumById(str(args?.albumId));
      if (!album) throw { message: 'album not found' };
      return { album, tracks: tracksOfAlbum(album.id) };
    },
    get_tracks_by_album: (args) => tracksOfAlbum(str(args?.albumId)),
    // The standalone track route's one read (`commands/sync.rs` `get_song`, which
    // asks the server and maps the song). Unmodelled it returned `[]`, so `/track/<id>` rendered its "not found" branch and the
    // route could not be reached by any spec — the aria labels on its action row
    // were the last ones the a11y gate found.
    get_song: (args) => {
      const song = lib.tracks.find((t) => t.id === str(args?.songId));
      if (!song) throw { message: `song ${str(args?.songId)} not found` };
      return song;
    },
    get_albums_by_artist: (args) => lib.albums.filter((a) => a.artist_id === str(args?.artistId)),
    // Paged contract (AlbumPage { albums, has_more }) — mirrors
    // src-tauri/src/queries/albums.rs; the browse/genre grids read `.albums`.
    get_albums_by_genre: (args) =>
      pageOf(
        lib.albums.filter((a) => a.genre === str(args?.genre)),
        args,
      ),
    get_albums_by_year: (args) =>
      pageOf(
        lib.albums.filter((a) => a.year === num(args?.year)),
        args,
      ),
    get_artist: (args) => artistById(str(args?.artistId)),
    get_artist_info: (args) =>
      lib.artistInfo[str(args?.artistId)] ?? { bio: null, image_url: null },
    get_discover_picks: () => lib.albums.slice(0, 4),
    get_album_list_remote: (args) => {
      const size = num(args?.size, 6);
      const listType = str(args?.listType);
      if (listType === 'recent') {
        return [...lib.albums]
          .sort((a, b) => String(b.created).localeCompare(String(a.created)))
          .slice(0, size);
      }
      // 'frequent' / 'random' / 'starred' / 'newest' — deterministic sample.
      return lib.albums.slice(0, size);
    },
    get_genres: () => lib.genres,
    get_years: () => [...lib.years].sort((a, b) => b.year - a.year),
    get_starred: () => ({
      artists: lib.artists.filter((a) => a.starred),
      albums: lib.albums.filter((a) => a.starred),
      tracks: lib.tracks.filter((t) => t.starred),
    }),
    search_local: (args) => searchResults(str(args?.query)),
    search_remote: (args) => searchResults(str(args?.query)),
    get_lyrics: () => [],
    get_open_subsonic_extensions: () => lib.extensions,

    // --- playlists --------------------------------------------------------
    get_playlists: () => lib.playlists,
    get_playlist_tracks: (args) => {
      const ids = lib.playlistTracks[str(args?.playlistId)] ?? [];
      return lib.tracks.filter((t) => ids.includes(t.id));
    },
    // Mutations are acknowledged but the seeded library is read-only: the
    // fixture is rebuilt from `library.ts` for every test, so a test can never
    // inherit another test's playlist edits.
    create_playlist: () => true,
    rename_playlist: () => true,
    delete_playlist: () => true,
    add_track_to_playlist: () => true,
    remove_track_from_playlist: () => true,
    reorder_playlist: () => true,

    // --- downloads / storage ---------------------------------------------
    get_downloaded_tracks: () => state.downloads,
    get_storage_usage: () => storageUsage(),
    // Settings → Storage reads these on mount (download_manager.rs defaults:
    // 5 GiB cap / 30-day TTL). Unmatched they return [], which the page
    // coerces to a 0 GB label AND the afterEach unmatched-IPC guard fails —
    // six settings tests went red on the first run that shipped the reads.
    get_max_cache_size: () => 5 * 1024 * 1024 * 1024,
    get_download_ttl: () => 30,
    // Settings → Storage also reads/writes the downloads folder (review: the
    // default is a cache path). Unmatched they would trip the afterEach
    // unmatched-IPC guard, the same way the cap/TTL reads did.
    get_downloads_dir: () => ({
      path: state.downloadsDir,
      default_path: state.defaultDownloadsDir,
      is_default: state.downloadsDir === state.defaultDownloadsDir,
    }),
    set_downloads_dir: (args) => {
      state.downloadsDir = str(args?.path);
      return {
        path: state.downloadsDir,
        default_path: state.defaultDownloadsDir,
        is_default: false,
      };
    },
    reset_downloads_dir: () => {
      state.downloadsDir = state.defaultDownloadsDir;
      return {
        path: state.downloadsDir,
        default_path: state.defaultDownloadsDir,
        is_default: true,
      };
    },
    // single library by default → the settings picker stays hidden in e2e
    get_music_folders: () => ({ folders: [{ id: 1, name: 'Music' }], selectedId: 1 }),
    // Folder browsing. The tree is built from the same artists/albums/tracks the
    // library fixtures use — root = artists, an artist id = its albums, an album
    // id = its songs — which is how Navidrome answers getIndexes +
    // getMusicDirectory, so a test can walk a real path rather than a stub.
    get_music_directory: (args) => {
      const id = args?.id == null ? '' : str(args.id);
      const folderEntry = (fid: string, title: string) => ({
        is_dir: true,
        track: {
          id: fid,
          title,
          album: null,
          artist: null,
          track: null,
          year: null,
          genre: null,
          cover_art: null,
          size: null,
          duration: 0,
          bit_rate: null,
          path: null,
          album_id: null,
          artist_id: null,
          starred: null,
        },
      });
      if (!id) {
        return {
          id: '',
          name: 'Folders',
          entries: lib.artists
            .map((a) => folderEntry(a.id, a.name))
            .sort((x, y) => x.track.title.localeCompare(y.track.title)),
        };
      }
      const artist = lib.artists.find((a) => a.id === id);
      if (artist) {
        return {
          id,
          name: artist.name,
          entries: lib.albums
            .filter((a) => a.artist_id === artist.id)
            .map((a) => folderEntry(a.id, a.name)),
        };
      }
      const album = lib.albums.find((a) => a.id === id);
      if (album) {
        return {
          id,
          name: album.name,
          entries: tracksOfAlbum(album.id).map((t) => ({ is_dir: false, track: t })),
        };
      }
      // An unknown id is an empty folder, not a failure: the real command only
      // fails when the server does not answer.
      return { id, name: id, entries: [] };
    },
    download_track: (args) => {
      const trackId = str(args?.trackId);
      const track = lib.tracks.find((t) => t.id === trackId);
      if (track && !state.downloads.some((d) => d.track_id === trackId)) {
        state.downloads.push({
          track_id: track.id,
          title: track.title,
          artist: track.artist ?? '',
          album: track.album ?? '',
          file_path: track.path ?? `/music/${track.id}.ogg`,
          file_size: track.size ?? 0,
          downloaded_at: '2025-03-13T09:00:00Z',
        });
      }
      return null;
    },
    download_album_tracks: (args) => {
      const albumId = str(args?.albumId);
      return tracksOfAlbum(albumId)
        .map((t) => t.id)
        .filter((id) => !state.downloads.some((d) => d.track_id === id));
    },
    delete_download: (args) => {
      const trackId = str(args?.trackId);
      state.downloads = state.downloads.filter((d) => d.track_id !== trackId);
      return null;
    },
    clear_cache: () => {
      state.downloads = [];
      return null;
    },
    wipe_all_data: () => {
      state.downloads = [];
      return null;
    },

    // --- stream minting (phone layout only) --------------------------------
    // The native audio plugin can't read `stream://`, so setAudioSrc asks
    // Rust to mint a signed http URL (product: subsonic_client::
    // mint_stream_url). The fixture rewrites it onto the demo host, where
    // the network policy already stubs the stream with WAV bytes.
    mint_stream_url: (args) => {
      const id = new URL(str(args?.streamUrl)).pathname.replace(/^\//, '');
      return `http://127.0.0.1:4533/stream?id=${encodeURIComponent(id)}`;
    },
    // --- the live queue ---------------------------------------------------
    // The queue's rules live in Rust (resonance-core); the shell holds the
    // value and the webview asks it over IPC. The shim stands in for the
    // shell: it keeps a queue and answers the same commands, so the
    // webview's client is exercised end to end without a Tauri process.
    queue_state: () => queueSnapshot(),
    queue_play_track: (args) => {
      const track = args?.['track'] as QueueTrack;
      const tracks = (args?.['tracks'] as QueueTrack[]) ?? [];
      queue.tracks = [...tracks];
      queue.original = [...tracks];
      const at = queue.tracks.findIndex((t) => t.id === track?.id);
      queue.index = at === -1 ? (queue.tracks.length > 0 ? 0 : null) : at;
      return queueStayed();
    },
    queue_next: () => {
      const moved = queueAdvance();
      return { snapshot: queueSnapshot(), moved_to: moved };
    },
    queue_previous: () => {
      const moved = queueRetreat();
      return { snapshot: queueSnapshot(), moved_to: moved };
    },
    queue_toggle_shuffle: () => {
      queue.shuffle = !queue.shuffle;
      if (queue.shuffle) {
        const current = queueCurrent();
        const rest = queue.original.filter((t) => t.id !== current?.id);
        queue.tracks = current ? [current, ...rest] : rest;
        queue.index = current ? 0 : null;
      } else {
        const current = queueCurrent();
        queue.tracks = [...queue.original];
        queue.index = current ? queue.tracks.findIndex((t) => t.id === current.id) : null;
        if (queue.index === -1) queue.index = null;
      }
      return queueStayed();
    },
    queue_toggle_repeat: () => {
      queue.repeat = queue.repeat === 'off' ? 'all' : queue.repeat === 'all' ? 'one' : 'off';
      return queueStayed();
    },
    queue_remove: (args) => {
      const index = num(args?.['index'], -1);
      if (index < 0 || index >= queue.tracks.length) return queueStayed();
      const current = queue.index;
      const [removed] = queue.tracks.splice(index, 1);
      queue.original = queue.original.filter((t) => t.id !== removed?.id);
      if (current !== null) {
        if (index < current) queue.index = current - 1;
        else if (index === current && current >= queue.tracks.length) {
          queue.index = queue.tracks.length - 1;
        }
      }
      return queueStayed();
    },
    queue_add: (args) => {
      const track = args?.['track'] as QueueTrack;
      if (track) {
        queue.tracks.push(track);
        queue.original.push(track);
      }
      return queueStayed();
    },
    queue_jump_to: (args) => {
      const index = num(args?.['index'], -1);
      let moved: QueueTrack | null = null;
      if (index >= 0 && index < queue.tracks.length) {
        queue.index = index;
        moved = queue.tracks[index] ?? null;
      }
      return { snapshot: queueSnapshot(), moved_to: moved };
    },
    queue_move: (args) => {
      const from = num(args?.['from'], -1);
      const to = num(args?.['to'], -1);
      if (
        from !== to &&
        from >= 0 &&
        from < queue.tracks.length &&
        to >= 0 &&
        to < queue.tracks.length
      ) {
        const current = queue.index;
        const [track] = queue.tracks.splice(from, 1);
        if (track) queue.tracks.splice(to, 0, track);
        if (current !== null) {
          if (current === from) queue.index = to;
          else if (from < current && to >= current) queue.index = current - 1;
          else if (from > current && to <= current) queue.index = current + 1;
        }
        queue.original = [...queue.tracks];
      }
      return queueStayed();
    },
    queue_clear: () => {
      queue.tracks = [];
      queue.original = [];
      queue.index = null;
      return queueStayed();
    },
    queue_restore: (args) => {
      const tracks = (args?.['tracks'] as QueueTrack[]) ?? [];
      queue.tracks = [...tracks];
      queue.original = [...tracks];
      queue.index =
        tracks.length === 0
          ? null
          : Math.min(Math.max(num(args?.['index'], 0), 0), tracks.length - 1);
      queue.shuffle = args?.['shuffle'] === true;
      queue.repeat = str(args?.['repeat'], 'off') as QueueRepeat;
      return queueStayed();
    },
    // --- the playback failure decision ------------------------------------
    // The *rule* — which cause a failure is, and what to do about it — is the
    // core's. The shim answers with a fixed decision, because the end-to-end
    // suite is about the app's wiring, not about the classification (which
    // the core's own tests prove).
    classify_playback_failure: () => ({
      cause: 'unknown',
      action: 'skip',
      copy: 'Could not play this track',
    }),
    // --- the ReplayGain decision ------------------------------------------
    // The *rule* — which tag the mode picks — is the core's. The shim answers
    // with a fixed decision, because the end-to-end suite is about the app's
    // wiring, not about the arithmetic (which the core's own tests prove).
    replay_gain_decision: () => ({
      gain_db: 0,
      preamp_db: 0,
      peak: null,
      prevent_clip: false,
      linear_gain: 1,
    }),
    // --- queue / scrobble / sync -----------------------------------------
    // A fresh browser session starts with an empty queue — no persistence.
    load_queue_state: () => null,
    load_queue_track_json: () => null,
    save_queue_state: () => null,
    prune_stale_queue_state: (args) => str(args?.trackJson),
    // Cross-client continuity is a server feature: the browser fixture has no
    // saved server queue, and publishing one is a no-op.
    get_server_play_queue: () => null,
    save_server_play_queue: () => null,
    now_playing: () => null,
    submit_scrobble: () => null,
    flush_scrobbles: () => null,
    // Ticket 17 — local play history + reconciliation. The seeded library
    // starts with no plays; record_playback is acknowledged but the fixture
    // is rebuilt per test, so counts never leak between tests.
    get_recently_played: () => [],
    record_playback: () => true,
    apply_server_play_stats: () => 0,
    get_now_playing_remote: () => ({ source: 'server', entries: [] }),
    get_top_songs_remote: () => ({ source: 'server', tracks: [] }),
    // MPRIS: push-only playback snapshot, fired on every transition and ~1×/s
    // while playing (the desktop Position tick). Nothing to model — it only
    // has to be a known command so the fixture does not report a hole.
    report_playback_state: () => null,
    start_sync: cfg.syncNeverCompletes
      ? () => {
          // Two progress events on real timers (the listener registers during
          // app init; emitting synchronously would race it), then silence —
          // the run genuinely never finishes, which is the state under test.
          setTimeout(() => {
            emitEvent('sync-progress', { phase: 'albums', completed: 120, total: 500 });
          }, 300);
          setTimeout(() => {
            emitEvent('sync-progress', { phase: 'albums', completed: 240, total: 500 });
          }, 900);
          return new Promise<never>(() => {});
        }
      : () => null,
    refresh_starred: () => null,
    star_entity_cmd: () => null,
    enqueue_mutation: () => null,
    clear_mutations_for_server: () => null,
    flush_pending_mutations: () => ({
      flushed: 0,
      failed: 0,
      dropped: 0,
      droppedPlaylists: 0,
      skipped: 0,
      conflicts: [],
      touchedPlaylists: [],
    }),

    // --- diagnostics ------------------------------------------------------
    // The diagnostics page reads both on mount. Modelled here because leaving
    // them out failed the unmatched-IPC guard the first time the route was
    // swept (ticket 40 shipped the panel, nothing had walked it): a hole in the
    // fixture is a hole in the coverage claim.
    get_panic_count: () => 0,
    // Linux-only in the app (`/proc/self/status`); the shim answers with a
    // plausible MiB figure so the row renders a value rather than "unavailable".
    get_process_rss_mb: () => 184,

    // --- audio device / EQ ------------------------------------------------
    // The signal-path line compares the decoded source rate with the device
    // rate. 44.1 kHz is the demo output, so the 96 kHz source the load handler
    // above reports reads as resampled (`format-readout.spec.ts`).
    get_audio_output_device: () => ({
      id: 'e2e-output',
      name: 'E2E Output',
      host: 'alsa',
      isDefault: true,
      sharedMode: false,
      sampleRate: 44100,
      channels: 2,
    }),
    // No stored profile: the flat preset the store already defaults to.
    get_eq_profile: () => null,
    // One device, the same one `get_audio_output_device` reports. The settings
    // page lists it on mount; the value is only read, never applied.
    list_audio_output_devices: () => [
      {
        id: 'e2e-output',
        name: 'E2E Output',
        host: 'alsa',
        isDefault: true,
        sharedMode: false,
        sampleRate: 44100,
        channels: 2,
        minBufferFrames: null,
        maxBufferFrames: null,
      },
    ],

    // --- pinned comforts --------------------------------------------------
    // A fresh browser session has none; the home shelf renders its empty state.
    get_pinned_comforts: () => [],
  };

  // ------------------------------------------------- plugin (namespaced) commands
  function secureStorageCommand(command: string, args: Args): unknown {
    const payload = (args?.payload ?? {}) as Record<string, unknown>;
    switch (command) {
      case 'get_item': {
        const key = str(payload.prefixedKey);
        return { data: state.storage.get(key) ?? null };
      }
      case 'set_item': {
        state.storage.set(str(payload.prefixedKey), str(payload.data));
        return null;
      }
      case 'remove_item': {
        state.storage.delete(str(payload.prefixedKey));
        return null;
      }
      case 'clear': {
        state.storage.clear();
        return null;
      }
      case 'clear_item_with_prefix': {
        const prefix = str(payload.prefix);
        for (const key of [...state.storage.keys()]) {
          if (key.startsWith(prefix)) state.storage.delete(key);
        }
        return null;
      }
      case 'get_prefixed_keys': {
        const prefix = str(payload.prefix);
        return { keys: [...state.storage.keys()].filter((k) => k.startsWith(prefix)) };
      }
      default:
        return null;
    }
  }

  function eventCommand(command: string, args: Args): unknown {
    if (command === 'listen') {
      const event = str(args?.event);
      const handlerId = num(args?.handler);
      const ids = listeners.get(event) ?? [];
      ids.push(handlerId);
      listeners.set(event, ids);
      return nextEventId++;
    }
    if (command === 'unlisten') {
      const event = str(args?.event);
      const eventId = num(args?.eventId);
      listeners.set(
        event,
        (listeners.get(event) ?? []).filter((id) => id !== eventId),
      );
      return null;
    }
    if (command === 'emit') {
      emitEvent(str(args?.event), args?.payload);
      return null;
    }
    return null;
  }

  /** Test-only: fire an event at the app's registered listeners. */
  function emitEvent(event: string, payload: unknown): void {
    for (const id of listeners.get(event) ?? []) {
      runCallback(id, { event, payload });
    }
  }

  // ------------------------------------------------ native audio (phone layout)
  // Below 768px the layout swaps the <audio> element for the native-audio
  // plugin, whose state arrives over a Tauri Channel registered by
  // `plugin:native-audio|register_listener`. Acknowledging those commands
  // without ever pushing state back leaves `isPlaying` false forever — every
  // phone playback screenshot then shows a paused player (the vinyl test
  // caught exactly this). Model the loop: register → set_source → play/pause/
  // seek_to push `{index, message}` frames, which is the shape Channel's own
  // transformCallback expects (index must start at 0 and count up).
  let nativeChannelId: number | null = null;
  let nativeFrame = 0;
  /** Whether a source has been set — gates the registration flush below. */
  let nativeHasSource = false;
  /** Test-only command timeline — exposed through the `native` getter. */
  const nativeLog: string[] = [];
  const nativeState = { isPlaying: false, progress: 0, duration: 0 };

  function pushNativeState(patch: Partial<typeof nativeState>): void {
    Object.assign(nativeState, patch);
    const channelId = nativeChannelId;
    if (channelId === null) {
      nativeLog.push(`drop(no channel): ${JSON.stringify(patch)}`);
      return;
    }
    const message = { ...nativeState };
    const index = nativeFrame++;
    // Deferred: on a real device the state event lands after `play()` resolves,
    // and the controller only listens once `setSource` has settled.
    setTimeout(() => runCallback(channelId, { index, message }), 0);
  }

  function nativeAudioCommand(command: string, args: Args): unknown {
    nativeLog.push(command);
    switch (command) {
      case 'register_listener': {
        // `handler` is the Channel instance — no IPC serialisation happens in
        // the shim, so its id is the transformCallback to push frames into.
        const handler = args?.handler as { id?: number } | undefined;
        if (typeof handler?.id !== 'number') return null;
        nativeChannelId = handler.id;
        // The controller registers the listener *after* set_source — and the
        // player does not await setSrc (the interface declares it `void`), so
        // `play` can beat registration too. Flush the state the listener
        // missed instead of dropping it: frame 0 is what Channel expects from
        // a freshly registered channel.
        nativeFrame = 0;
        if (nativeHasSource) pushNativeState({});
        return null;
      }
      case 'set_source': {
        // `src` is the minted http URL (`…/stream?id=<track id>`); the track
        // supplies the duration the seek bar reports. No match → duration 0,
        // which the UI renders as the honest "unknown" state.
        let duration = 0;
        try {
          const id = new URL(str(args?.src)).searchParams.get('id') ?? '';
          duration = lib.tracks.find((t) => t.id === id)?.duration ?? 0;
        } catch {
          // Not a parseable URL (e.g. file://) — keep duration 0.
        }
        nativeHasSource = true;
        // Indexes keep climbing for the lifetime of a channel — a track change
        // must not restart the sequence (registration resets it; see above).
        pushNativeState({ isPlaying: false, progress: 0, duration });
        return null;
      }
      case 'play':
        pushNativeState({ isPlaying: true });
        return null;
      case 'pause':
        pushNativeState({ isPlaying: false });
        return null;
      case 'seek_to':
        pushNativeState({ progress: num(args?.position) });
        return null;
      default:
        // initialize / set_rate / get_state / dispose / remove_listener …
        // all ignore their return value in NativeAudioController.
        return null;
    }
  }

  // ----------------------------------------------- native engine (desktop layout)
  // At 768px and up the layout starts the Rust engine (`RustAudioController`) and
  // keeps the `<audio>` element only as the fallback for a device it cannot open.
  // Those commands are *not* plugin-scoped, and they were never modelled here: from
  // the commit that made the engine the desktop default, every desktop test failed
  // the `afterEach` unmatched-command guard while the phone half stayed green (it
  // goes through the channel model above). The gate found the hole; this closes it.
  //
  // Model the protocol the controller actually speaks — an idempotent `start`, a
  // `load`/`queue_next` that answer with the fixture track's duration, transport
  // commands that move the state and push it back as the engine's own events, and
  // the `status` poll. Events are pushed only when something *changes* (like the
  // channel model), never on a free-running timer: a ticking position would make
  // every desktop assertion a race against the clock.
  let engineGeneration = 0;
  let engineState = {
    state: 'idle',
    positionSeconds: 0,
    durationSeconds: null as number | null,
    hasNext: false,
  };
  /** Test-only command timeline — exposed through the `engine` getter. */
  const engineLog: string[] = [];

  /** The fixture track a stream URL names: `stream://localhost/<id>`, or `?id=`. */
  function engineTrackId(url: string): string | null {
    try {
      const parsed = new URL(url);
      const fromPath = decodeURIComponent(parsed.pathname.replace(/^\//, ''));
      return fromPath || parsed.searchParams.get('id');
    } catch {
      // Not a parseable URL — the engine would refuse the load; answer "unknown".
      return null;
    }
  }

  function engineDuration(url: string): number | null {
    const id = engineTrackId(url);
    if (!id) return null;
    return lib.tracks.find((t) => t.id === id)?.duration ?? null;
  }

  /**
   * Push the current state as both the progress tick and the state event.
   * Deferred to a task like the channel model: on a real engine the event lands
   * *after* the command resolves, and pushing it mid-`invoke` would mutate the
   * controller while its own bookkeeping is still open.
   */
  function pushEngineState(): void {
    const payload = { ...engineState, trackGeneration: engineGeneration, underruns: 0 };
    setTimeout(() => {
      emitEvent('audio-progress', payload);
      emitEvent('audio-state', payload);
    }, 0);
  }

  function engineCommand(command: string, args: Args): unknown {
    engineLog.push(command);
    switch (command) {
      case 'audio_engine_start':
        if (cfg.engineUnavailable) throw { message: 'no audio device' };
        return { sampleRate: 44100, channels: 2 };
      case 'audio_engine_load': {
        // A load is a new track, and the engine's generation counter is monotonic
        // (`fetch_add` on the Rust side) — that is what tells the controller a
        // different track is playing, so it is bumped here and nowhere else.
        engineGeneration += 1;
        engineState = {
          state: 'ready',
          positionSeconds: 0,
          durationSeconds: engineDuration(str(args?.url)),
          hasNext: false,
        };
        pushEngineState();
        return {
          // What the Rust payload carries: the *decoder's* view of the source.
          // 96 kHz/24-bit on a 44.1 kHz device is the resample case, and it is
          // what the signal-path readout is exercised with in
          // `format-readout.spec.ts`.
          sampleRate: 96000,
          channels: 2,
          codec: 'flac',
          bitsPerSample: 24,
          durationSeconds: engineState.durationSeconds,
          // ReplayGain is per-track and comes from the settings the caller just
          // set; 0 dB is the unmodified case the seeded library uses.
          gainDb: 0,
        };
      }
      case 'audio_engine_play':
        engineState = { ...engineState, state: 'playing' };
        pushEngineState();
        return null;
      case 'audio_engine_pause':
        engineState = { ...engineState, state: 'paused' };
        pushEngineState();
        return null;
      case 'audio_engine_seek':
        engineState = { ...engineState, positionSeconds: num(args?.seconds) };
        pushEngineState();
        return null;
      case 'audio_engine_stop':
        engineState = { state: 'idle', positionSeconds: 0, durationSeconds: null, hasNext: false };
        pushEngineState();
        return null;
      case 'audio_engine_queue_next':
        // Staged, not started: the seam is announced when it opens, not when it
        // is queued, so the generation does not move here.
        engineState = { ...engineState, hasNext: true };
        pushEngineState();
        return {
          sampleRate: 96000,
          channels: 2,
          codec: 'flac',
          bitsPerSample: 24,
          durationSeconds: engineDuration(str(args?.url)),
          gainDb: 0,
        };
      case 'audio_engine_clear_next':
        engineState = { ...engineState, hasNext: false };
        pushEngineState();
        return null;
      case 'audio_engine_status':
        // The poll answers the same shape the events carry.
        return { ...engineState, trackGeneration: engineGeneration, underruns: 0 };
      case 'audio_engine_shutdown':
        engineState = { state: 'idle', positionSeconds: 0, durationSeconds: null, hasNext: false };
        return true;
      default:
        // set_volume / set_eq_bands: applied in the engine, read by nobody.
        return null;
    }
  }

  async function invoke(cmd: string, args?: Args): Promise<unknown> {
    if (cmd.startsWith('plugin:')) {
      const [plugin, command] = cmd.slice('plugin:'.length).split('|');
      if (plugin === 'secure-storage') return secureStorageCommand(command ?? '', args);
      if (plugin === 'event') return eventCommand(command ?? '', args);
      if (plugin === 'native-audio') return nativeAudioCommand(command ?? '', args);
      // Plugins with no Rust side in a browser: acknowledged as no-ops. Only
      // the os plugin reaches this (the native audio engine has its own
      // model above); it ignores the return value.
      if (plugin === 'os') return null;
      state.unmatchedCommands.push(cmd);
      console.warn(`[tauri-shim] unmatched command: ${cmd}`, args ?? {});
      return [];
    }
    if (cmd.startsWith('audio_engine_')) return engineCommand(cmd, args);
    const handler = handlers[cmd];
    if (!handler) {
      state.unmatchedCommands.push(cmd);
      console.warn(`[tauri-shim] unmatched command: ${cmd}`, args ?? {});
      return [];
    }
    return handler(args);
  }

  // ------------------------------------------------------------- window wiring
  win.__TAURI_INTERNALS__ = {
    invoke,
    transformCallback,
    unregisterCallback,
    runCallback,
    callbacks,
    convertFileSrc: (filePath: string) => `asset://localhost/${filePath}`,
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
  };
  win.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener };
  win.__TAURI_OS_PLUGIN_INTERNALS__ = {
    platform: 'linux',
    family: 'unix',
    arch: 'x86_64',
    version: '6.0.0',
    eol: '\n',
  };
  win.__TAURI_SHIM__ = {
    unmatchedCommands: state.unmatchedCommands,
    // Test-only introspection: whether the phone layout's playback engine is
    // wired up (channel registered, command timeline, last pushed state).
    get native() {
      return {
        channelId: nativeChannelId,
        frame: nativeFrame,
        state: { ...nativeState },
        log: [...nativeLog],
      };
    },
    // Test-only introspection: the desktop engine's command timeline and the
    // state it last reported (what the Rust side would hold).
    get engine() {
      return { state: { ...engineState }, generation: engineGeneration, log: [...engineLog] };
    },
  };
}

/** The demo credentials the secure-storage shim is seeded with (or `null`). */
export function seededStorage(authenticated: boolean): Record<string, string> {
  if (!authenticated) return {};
  return {
    'tauri-storage_servers': JSON.stringify([DEMO_SERVER]),
    'tauri-storage_active_server_id': DEMO_SERVER.id,
  };
}

/**
 * Serialise the shim into a classic-script init string.
 * The `new Function` round-trip fails fast on anything esbuild could have
 * emitted that is not valid as a standalone expression (e.g. a `const`
 * import leaking into the body) — before it ever reaches a browser.
 */
export function buildShimInitScript(options: {
  authenticated: boolean;
  syncNeverCompletes?: boolean;
  engineUnavailable?: boolean;
}): string {
  const cfg: ShimConfig = {
    authenticated: options.authenticated,
    library,
    storage: seededStorage(options.authenticated),
    ...(options.syncNeverCompletes ? { syncNeverCompletes: true } : {}),
    ...(options.engineUnavailable ? { engineUnavailable: true } : {}),
  };
  const src = `(${tauriShimMain.toString()})(${JSON.stringify(cfg)});`;
  new Function(src);
  return src;
}
