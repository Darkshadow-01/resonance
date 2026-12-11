<script lang="ts">
  import { onMount } from 'svelte';
  import { runSync } from '$lib/services/sync';
  import { getPlaylists } from '$lib/services/queries';
  import * as queries from '$lib/services/queries';
  import { createPlaylist } from '$lib/services/playlists';
  import * as playlistSvc from '$lib/services/playlists';
  import type { PlaylistRow, TrackRow } from '$lib/services/types';
  import { formatDuration } from '$lib/utils/format';
  import {
    ListMusic,
    RefreshCw,
    Plus,
    SlidersHorizontal,
    Play,
    Trash2,
    BookmarkPlus,
  } from '@lucide/svelte';
  import EmptyState from '$lib/components/Common/EmptyState.svelte';
  import Artwork from '$lib/components/Common/Artwork.svelte';
  import Skeleton from '$lib/components/Common/Skeleton.svelte';
  import Heading from '$lib/components/Common/Heading.svelte';
  import SmartBadge from '$lib/components/Common/SmartBadge.svelte';
  import { toast } from '$lib/stores/toast.svelte';
  import { auth } from '$lib/stores/auth.svelte';
  import { player } from '$lib/stores/player.svelte';
  import { downloads } from '$lib/stores/downloads.svelte';
  import { getCoverArtUrl } from '$lib/services/coverart';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import CommandPalette from '$lib/components/CommandPalette/CommandPalette.svelte';
  import SortControl from '$lib/components/Controls/SortControl.svelte';
  import { PLAYLIST_SORT_OPTIONS, PLAYLIST_SORT_DEFAULT } from '$lib/services/sort';
  import type { SortChoice, SortDirection } from '$lib/services/sort';
  import { getSortChoice, setSortChoice } from '$lib/services/sortPrefs';
  import {
    loadSmartFilters,
    saveSmartFilter,
    deleteSmartFilter,
    describeSmartFilter,
    toSmartFilterQuery,
    type SmartFilterRule,
  } from '$lib/services/smartFilters';

  let playlists: PlaylistRow[] = $state([]);
  let isLoading = $state(true);
  let isSyncing = $state(false);
  let showCreate = $state(false);
  let newName = $state('');
  let isCreating = $state(false);

  // Saved Smart Filters (evaluated against 100% of synced tracks via SQLite)
  let smartFilters = $state<SmartFilterRule[]>(loadSmartFilters());
  let showSmartBuilder = $state(false);
  let filterName = $state('');
  let filterGenre = $state('');
  let filterMinYear = $state('');
  let filterMaxYear = $state('');
  let filterFavoritesOnly = $state(false);
  let filterDownloadedOnly = $state(false);
  let filterLosslessOnly = $state(false);
  let availableGenres = $state<string[]>([]);
  let genresLoaded = $state(false);
  let draftMatchCount = $state<number | null>(null);
  let savedFilterCounts = $state<Record<string, number>>({});
  let materializingId = $state<string | null>(null);
  let draftEvalGen = 0;

  const draftRule = $derived<SmartFilterRule>({
    id: 'draft',
    name: filterName.trim() || 'Draft filter',
    genre: filterGenre.trim(),
    minYear: filterMinYear.trim() ? Number(filterMinYear) || null : null,
    maxYear: filterMaxYear.trim() ? Number(filterMaxYear) || null : null,
    favoritesOnly: filterFavoritesOnly,
    downloadedOnly: filterDownloadedOnly,
    losslessOnly: filterLosslessOnly,
    limit: 50,
  });

  // --- Sort (ticket 31): SQL-backed via get_playlists sort args, persisted
  // per surface; a change re-fetches instead of re-sorting loaded rows.
  let playlistSort = $state<SortChoice>(
    getSortChoice(
      'playlists',
      PLAYLIST_SORT_DEFAULT,
      PLAYLIST_SORT_OPTIONS.map((o) => o.value),
    ),
  );

  function onPlaylistSort(key: string, dir: SortDirection) {
    playlistSort = { key, dir };
    setSortChoice('playlists', playlistSort);
    void loadPlaylists();
  }

  async function ensureGenresLoaded() {
    if (genresLoaded) return;
    try {
      const candidate = (queries as Record<string, unknown>).getGenres;
      const genres =
        typeof candidate === 'function'
          ? await (candidate as typeof queries.getGenres)().catch(() => [])
          : [];
      if (Array.isArray(genres)) {
        availableGenres = genres.map((g) => g.genre).filter(Boolean);
      }
    } catch {
      // Optional in isolated test mocks
    } finally {
      genresLoaded = true;
    }
  }

  async function evaluateRuleInSql(rule: SmartFilterRule): Promise<TrackRow[]> {
    try {
      const candidate = (queries as Record<string, unknown>).querySmartFilterTracks;
      if (typeof candidate !== 'function') return [];
      return await (candidate as typeof queries.querySmartFilterTracks)(toSmartFilterQuery(rule));
    } catch {
      return [];
    }
  }

  async function refreshSavedFilterCounts() {
    if (smartFilters.length === 0) {
      savedFilterCounts = {};
      return;
    }
    const entries = await Promise.all(
      smartFilters.map(async (rule) => {
        try {
          const rows = await evaluateRuleInSql(rule);
          return [rule.id, rows.length] as const;
        } catch {
          return [rule.id, 0] as const;
        }
      }),
    );
    savedFilterCounts = Object.fromEntries(entries);
  }

  $effect(() => {
    if (!showSmartBuilder) return;
    const rule = draftRule;
    const dlCount = downloads.downloadedTracks.length;
    void dlCount;
    const gen = ++draftEvalGen;
    draftMatchCount = null;
    void evaluateRuleInSql(rule)
      .then((rows) => {
        if (gen !== draftEvalGen) return;
        draftMatchCount = rows.length;
      })
      .catch(() => {
        if (gen !== draftEvalGen) return;
        draftMatchCount = 0;
      });
  });

  $effect(() => {
    void downloads.downloadedTracks.length;
    if (smartFilters.length > 0) {
      void refreshSavedFilterCounts();
    }
  });

  async function loadPlaylists() {
    try {
      playlists = await getPlaylists(playlistSort);
    } catch (e: unknown) {
      console.error('Failed to load playlists:', sanitizeErrorMessage(e));
    } finally {
      isLoading = false;
    }
  }

  async function sync() {
    isSyncing = true;
    try {
      await runSync({
        onSuccess: async () => {
          await loadPlaylists();
          await refreshSavedFilterCounts();
        },
      });
    } finally {
      isSyncing = false;
    }
  }

  async function submitCreate() {
    const name = newName.trim();
    if (!name || isCreating) return;
    isCreating = true;
    try {
      const applied = await createPlaylist(name);
      newName = '';
      showCreate = false;
      if (applied) {
        await loadPlaylists();
        toast.showToast({ type: 'success', title: 'Playlist created', message: name });
      }
      // Queued create: it appears after the next refresh.
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Create failed',
        message: sanitizeErrorMessage(e, 'Could not create playlist'),
      });
    } finally {
      isCreating = false;
    }
  }

  async function toggleSmartBuilder() {
    showSmartBuilder = !showSmartBuilder;
    if (showSmartBuilder) {
      await ensureGenresLoaded();
    }
  }

  function submitSmartFilter() {
    const name = filterName.trim();
    if (!name) return;
    smartFilters = saveSmartFilter({
      name,
      genre: filterGenre,
      minYear: filterMinYear.trim() ? Number(filterMinYear) || null : null,
      maxYear: filterMaxYear.trim() ? Number(filterMaxYear) || null : null,
      favoritesOnly: filterFavoritesOnly,
      downloadedOnly: filterDownloadedOnly,
      losslessOnly: filterLosslessOnly,
      limit: 50,
    });
    filterName = '';
    filterGenre = '';
    filterMinYear = '';
    filterMaxYear = '';
    filterFavoritesOnly = false;
    filterDownloadedOnly = false;
    filterLosslessOnly = false;
    showSmartBuilder = false;
    toast.showToast({ type: 'success', title: 'Smart filter saved', message: name });
  }

  function removeSmartFilter(id: string) {
    smartFilters = deleteSmartFilter(id);
  }

  async function playSmartFilter(rule: SmartFilterRule) {
    const matched = await evaluateRuleInSql(rule);
    if (matched.length === 0) {
      toast.showToast({
        type: 'info',
        title: 'No matching tracks',
        message: `${rule.name} matched 0 synced tracks`,
      });
      return;
    }
    await player.playTrack(matched[0]!, matched);
  }

  async function materializeSmartFilter(rule: SmartFilterRule) {
    if (materializingId) return;
    materializingId = rule.id;
    try {
      const matched = await evaluateRuleInSql(rule);
      if (matched.length === 0) {
        toast.showToast({
          type: 'info',
          title: 'Nothing to save',
          message: 'No synced tracks matched this filter.',
        });
        return;
      }
      const prevIds = new Set(playlists.map((p) => p.id));
      const applied = await createPlaylist(rule.name);
      if (!applied) {
        toast.showToast({
          type: 'info',
          title: 'Playlist queued',
          message: `${rule.name} will sync when back online`,
        });
        return;
      }
      const refreshed = await getPlaylists(playlistSort);
      playlists = refreshed;
      const created =
        refreshed.find((p) => !prevIds.has(p.id) && p.name === rule.name) ??
        refreshed.find((p) => p.name === rule.name);
      if (created && playlistSvc.addTrackToPlaylist) {
        for (const tr of matched) {
          await playlistSvc.addTrackToPlaylist(created.id, tr.id);
        }
        playlists = await getPlaylists(playlistSort);
      }
      toast.showToast({
        type: 'success',
        title: 'Saved as playlist',
        message: `${rule.name} (${matched.length} ${matched.length === 1 ? 'track' : 'tracks'})`,
      });
    } catch (e: unknown) {
      toast.showToast({
        type: 'error',
        title: 'Save failed',
        message: sanitizeErrorMessage(e, 'Could not create playlist from filter'),
      });
    } finally {
      materializingId = null;
    }
  }

  onMount(() => {
    void loadPlaylists();
    if (smartFilters.length > 0) {
      void ensureGenresLoaded();
      void refreshSavedFilterCounts();
    }
  });
</script>

<div class="p-6 max-w-5xl mx-auto">
  <div class="flex flex-col sm:flex-row sm:items-start sm:justify-between gap-4 mb-8">
    <div>
      <!-- Doc library header: mono eyebrow over the serif heading, with a
           real count line beneath -->
      <p class="eyebrow mb-2" style="color: var(--text-muted);">Playlists</p>
      <Heading level={1}>Playlists</Heading>
      {#if !isLoading}
        <p class="meta mt-2" style="color: var(--text-tertiary);">
          {playlists.length}
          {playlists.length === 1 ? 'playlist' : 'playlists'}
        </p>
      {/if}
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <button onclick={() => void toggleSmartBuilder()} class="btn btn-secondary btn-sm">
        <SlidersHorizontal size={14} />
        Smart Filter
      </button>
      <button onclick={() => (showCreate = !showCreate)} class="btn btn-primary btn-sm">
        <Plus size={14} />
        New
      </button>
      <button onclick={sync} disabled={isSyncing} class="btn btn-secondary btn-sm">
        <RefreshCw size={14} class={isSyncing ? 'animate-spin' : ''} />
        {isSyncing ? 'Syncing...' : 'Sync'}
      </button>
    </div>
  </div>

  {#if showCreate}
    <form
      class="flex gap-2 mb-6 max-w-lg"
      onsubmit={(e) => {
        e.preventDefault();
        void submitCreate();
      }}
    >
      <input
        type="text"
        bind:value={newName}
        placeholder="Playlist name"
        class="flex-1 rounded-lg px-3 py-3 text-sm"
        style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
        aria-label="New playlist name"
        disabled={isCreating}
      />
      <button type="submit" class="btn btn-primary btn-sm" disabled={isCreating || !newName.trim()}>
        {isCreating ? 'Creating…' : 'Create'}
      </button>
    </form>
  {/if}

  {#if showSmartBuilder}
    <form
      class="rounded-xl p-4 mb-6"
      style="background: var(--bg-elevated); border: var(--border-w) solid var(--border);"
      onsubmit={(e) => {
        e.preventDefault();
        submitSmartFilter();
      }}
    >
      <div class="flex items-center justify-between gap-2 mb-3">
        <div>
          <p class="text-sm font-medium text-[var(--text-primary)]">New Smart Filter</p>
          <p class="meta text-[var(--text-tertiary)]">
            Evaluates across all synced tracks in your library; play anytime or save as a playlist.
          </p>
        </div>
        <span class="meta text-[var(--accent)] tabular-nums">
          {draftMatchCount !== null
            ? `${draftMatchCount} ${draftMatchCount === 1 ? 'match' : 'matches'}`
            : 'Scanning…'}
        </span>
      </div>

      <div class="grid grid-cols-1 md:grid-cols-4 gap-3 mb-3">
        <input
          type="text"
          bind:value={filterName}
          placeholder="Filter name (e.g. 2020s Ambient)"
          aria-label="Smart filter name"
          class="rounded-lg px-3 py-2 text-sm md:col-span-2"
          style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
        />
        <select
          bind:value={filterGenre}
          aria-label="Smart filter genre"
          class="rounded-lg px-3 py-2 text-sm"
          style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
        >
          <option value="">Any genre</option>
          {#each availableGenres as g (g)}
            <option value={g}>{g}</option>
          {/each}
        </select>
        <div class="flex items-center gap-2">
          <input
            type="number"
            bind:value={filterMinYear}
            placeholder="From year"
            aria-label="Minimum year"
            min="1900"
            max="2100"
            class="w-1/2 rounded-lg px-2.5 py-2 text-sm"
            style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
          />
          <input
            type="number"
            bind:value={filterMaxYear}
            placeholder="To year"
            aria-label="Maximum year"
            min="1900"
            max="2100"
            class="w-1/2 rounded-lg px-2.5 py-2 text-sm"
            style="background: var(--color-surface-2); border: var(--border-w) solid var(--border); color: var(--input-text);"
          />
        </div>
      </div>

      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="flex flex-wrap items-center gap-4">
          <label
            class="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer"
          >
            <input
              type="checkbox"
              bind:checked={filterFavoritesOnly}
              class="accent-[var(--accent)]"
            />
            <span>Favorites only</span>
          </label>
          <label
            class="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer"
          >
            <input
              type="checkbox"
              bind:checked={filterDownloadedOnly}
              class="accent-[var(--accent)]"
            />
            <span>Downloaded only</span>
          </label>
          <label
            class="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer"
          >
            <input
              type="checkbox"
              bind:checked={filterLosslessOnly}
              class="accent-[var(--accent)]"
            />
            <span>Lossless only</span>
          </label>
        </div>
        <div class="flex items-center gap-2">
          <button
            type="button"
            onclick={() => (showSmartBuilder = false)}
            class="btn btn-secondary btn-sm"
          >
            Cancel
          </button>
          <button type="submit" class="btn btn-primary btn-sm" disabled={!filterName.trim()}>
            Save filter
          </button>
        </div>
      </div>
    </form>
  {/if}

  {#if isLoading}
    <div class="flex flex-col gap-3" role="status" aria-busy="true" aria-label="Loading playlists">
      {#each Array.from({ length: 8 }) as _, i (i)}
        <div class="flex items-center gap-4 p-4 rounded-xl">
          <Skeleton width="3.5rem" height="3.5rem" radius="var(--radius-lg)" />
          <div class="flex flex-col gap-2 flex-1">
            <Skeleton width="40%" height="0.9rem" />
            <Skeleton width="25%" height="0.7rem" />
          </div>
        </div>
      {/each}
      <span class="sr-only">Loading playlists...</span>
    </div>
  {:else if playlists.length === 0}
    <EmptyState
      icon={ListMusic}
      title="No playlists found"
      description="Create a playlist or sync your library."
      action={{ label: 'Create playlist', onclick: () => (showCreate = true) }}
      secondaryAction={{ label: 'Sync', onclick: sync }}
    />
  {:else}
    <div class="mb-4 flex flex-wrap items-center justify-end gap-3">
      <SortControl
        options={PLAYLIST_SORT_OPTIONS}
        value={playlistSort.key}
        direction={playlistSort.dir}
        label="Sort playlists"
        defaultValue={PLAYLIST_SORT_DEFAULT.key}
        defaultDirection={PLAYLIST_SORT_DEFAULT.dir}
        disabled={isSyncing}
        onchange={onPlaylistSort}
      />
    </div>
    <!-- Doc playlist cards (Library frame, "Playlists" section): the sleeve is
         the card — serif title over the top-left, mono meta over the
         bottom-left, caption repeated below. -->
    <div class="grid grid-cols-2 md:grid-cols-3 desktop:grid-cols-5 gap-6">
      {#each playlists as playlist (playlist.id)}
        {@const accents = ['var(--color-teal-400)', 'var(--accent)', 'var(--color-coral-400)']}
        {@const accent =
          accents[[...playlist.id].reduce((h, c) => h + c.charCodeAt(0), 0) % accents.length]}
        <a
          href="/playlist/{playlist.id}"
          class="group relative flex flex-col min-w-0 rounded-xl border border-[var(--album-card-border)] hover:border-[var(--album-card-border-hover)] transition-colors duration-base no-underline"
        >
          <div class="relative mb-2.5 overflow-hidden rounded-t-xl aspect-square">
            <div aria-hidden="true" class="w-full h-full">
              {#if playlist.cover_art}
                {@const coverUrl = getCoverArtUrl(auth, playlist.cover_art, '300')}
                <Artwork
                  src={coverUrl}
                  alt=""
                  fallbackIcon={ListMusic}
                  className="w-full h-full aspect-square"
                  showGradient
                />
              {:else}
                <div class="w-full h-full flex items-center justify-center bg-[var(--bg-elevated)]">
                  <ListMusic size={28} class="text-[var(--text-tertiary)]" />
                </div>
              {/if}
            </div>
            <!-- Legibility scrims for the overlaid title / meta -->
            <div
              aria-hidden="true"
              class="absolute inset-x-0 top-0 h-16 pointer-events-none bg-gradient-to-b from-[rgba(13,11,9,0.55)] to-transparent"
            ></div>
            <div
              aria-hidden="true"
              class="absolute inset-x-0 bottom-0 h-14 pointer-events-none bg-gradient-to-t from-[rgba(13,11,9,0.65)] to-transparent"
            ></div>
            <div
              aria-hidden="true"
              class="absolute inset-x-0 top-0 h-0.5 pointer-events-none"
              style:background={accent}
            ></div>
            <p
              class="absolute top-2.5 left-3 right-3 truncate text-lg leading-tight text-[var(--text-primary)]"
              title={playlist.name}
              style:font-family="var(--font-display)"
            >
              {playlist.name}
            </p>
            <p
              class="absolute bottom-2.5 left-3 right-3 truncate text-xs font-mono tracking-wider uppercase text-[var(--text-secondary)]"
            >
              {#if playlist.song_count}{`${playlist.song_count} ${playlist.song_count === 1 ? 'track' : 'tracks'}`}{/if}{#if playlist.duration}
                · {formatDuration(playlist.duration, 'long')}{/if}
            </p>
          </div>
          <div class="min-w-0 px-0.5 pb-1">
            <div class="flex items-center gap-2 min-w-0">
              <p
                class="text-sm font-medium truncate leading-snug text-[var(--album-card-text)]"
                title={playlist.name}
              >
                {playlist.name}
              </p>
              {#if playlist.smart}
                <SmartBadge />
              {/if}
            </div>
            <div class="meta flex items-center gap-1.5 min-w-0 mt-0.5 text-[var(--text-tertiary)]">
              {#if playlist.song_count}
                <span class="shrink-0 whitespace-nowrap">
                  {`${playlist.song_count} ${playlist.song_count === 1 ? 'track' : 'tracks'}`}
                </span>
              {/if}
              {#if playlist.comment}
                {#if playlist.song_count}
                  <span class="shrink-0" aria-hidden="true">·</span>
                {/if}
                <span class="min-w-0 truncate">{playlist.comment}</span>
              {/if}
              {#if playlist.duration}
                {#if playlist.song_count || playlist.comment}
                  <span class="shrink-0" aria-hidden="true">·</span>
                {/if}
                <span class="shrink-0 whitespace-nowrap">
                  {formatDuration(playlist.duration, 'long')}
                </span>
              {/if}
            </div>
          </div>
        </a>
      {/each}
    </div>
  {/if}

  {#if smartFilters.length > 0}
    <section class="mt-10 pt-6" style="border-top: var(--border-w) solid var(--border);">
      <div class="flex items-center justify-between mb-4">
        <div>
          <p class="eyebrow mb-1" style="color: var(--text-muted);">Local Rules</p>
          <Heading level={2}>Saved Smart Filters</Heading>
        </div>
      </div>
      <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
        {#each smartFilters as rule (rule.id)}
          {@const count = savedFilterCounts[rule.id] ?? null}
          <div
            class="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3 p-3.5 rounded-xl"
            style="background: var(--bg-elevated); border: var(--border-w) solid var(--border);"
          >
            <div class="min-w-0">
              <p class="text-sm font-medium truncate text-[var(--text-primary)]">{rule.name}</p>
              <p class="meta text-[var(--text-tertiary)]">
                {describeSmartFilter(rule)}{count !== null
                  ? ` · ${count} ${count === 1 ? 'track' : 'tracks'}`
                  : ''}
              </p>
            </div>
            <div class="flex flex-wrap items-center gap-1.5 shrink-0">
              <button
                type="button"
                onclick={() => void playSmartFilter(rule)}
                class="btn btn-primary btn-sm"
                title="Play smart filter"
              >
                <Play size={12} />
                Play
              </button>
              <button
                type="button"
                onclick={() => void materializeSmartFilter(rule)}
                disabled={materializingId === rule.id}
                class="btn btn-secondary btn-sm"
                title="Save matched tracks as a Navidrome playlist"
              >
                <BookmarkPlus size={12} />
                {materializingId === rule.id ? 'Saving…' : 'Save as playlist'}
              </button>
              <button
                type="button"
                onclick={() => removeSmartFilter(rule.id)}
                class="btn btn-secondary btn-sm"
                aria-label="Delete smart filter {rule.name}"
                title="Delete smart filter"
              >
                <Trash2 size={12} />
              </button>
            </div>
          </div>
        {/each}
      </div>
    </section>
  {/if}
</div>

<CommandPalette />
