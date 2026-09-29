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
  };

  // -------------------------------------------------------- helper queries
  const albumById = (id: string) => lib.albums.find((a) => a.id === id) ?? null;
  const artistById = (id: string) => lib.artists.find((a) => a.id === id) ?? null;
  const tracksOfAlbum = (albumId: string) => lib.tracks.filter((t) => t.album_id === albumId);

  function searchResults(query: string) {
    const q = query.trim().toLowerCase();
    const hit = (haystack: string | null | undefined) =>
      !!haystack && haystack.toLowerCase().includes(q);
    if (!q) return { artists: [], albums: [], tracks: [] };
    return {
      artists: lib.artists.filter((a) => hit(a.name)),
      albums: lib.albums.filter((a) => hit(a.name) || hit(a.artist)),
      tracks: lib.tracks.filter((t) => hit(t.title) || hit(t.artist) || hit(t.album)),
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
    get_albums_by_artist: (args) => lib.albums.filter((a) => a.artist_id === str(args?.artistId)),
    get_albums_by_genre: (args) => lib.albums.filter((a) => a.genre === str(args?.genre)),
    get_albums_by_year: (args) => lib.albums.filter((a) => a.year === num(args?.year)),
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

    // --- queue / scrobble / sync -----------------------------------------
    // A fresh browser session starts with an empty queue — no persistence.
    load_queue_state: () => null,
    load_queue_track_json: () => null,
    save_queue_state: () => null,
    prune_stale_queue_state: (args) => str(args?.trackJson),
    now_playing: () => null,
    submit_scrobble: () => null,
    flush_scrobbles: () => null,
    start_sync: () => null,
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

  async function invoke(cmd: string, args?: Args): Promise<unknown> {
    if (cmd.startsWith('plugin:')) {
      const [plugin, command] = cmd.slice('plugin:'.length).split('|');
      if (plugin === 'secure-storage') return secureStorageCommand(command ?? '', args);
      if (plugin === 'event') return eventCommand(command ?? '', args);
      // Plugins with no Rust side in a browser: acknowledged as no-ops. Only
      // the native audio engine (selected by the phone-width layout) and the
      // os plugin reach these; both ignore the return value.
      if (plugin === 'native-audio' || plugin === 'os') return null;
      state.unmatchedCommands.push(cmd);
      console.warn(`[tauri-shim] unmatched command: ${cmd}`, args ?? {});
      return [];
    }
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
export function buildShimInitScript(options: { authenticated: boolean }): string {
  const cfg: ShimConfig = {
    authenticated: options.authenticated,
    library,
    storage: seededStorage(options.authenticated),
  };
  const src = `(${tauriShimMain.toString()})(${JSON.stringify(cfg)});`;
  new Function(src);
  return src;
}
