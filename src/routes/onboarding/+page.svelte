<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { goto } from '$app/navigation';
  import { auth } from '$lib/stores/auth.svelte';
  import { connectivity } from '$lib/stores/connectivity.svelte';
  import { syncProgress } from '$lib/stores/sync-progress.svelte';
  import {
    generateSalt,
    saveCredentials,
    updateAuth,
    hasInsecureAck,
    isHttpUrl,
    type TokenDerivation,
  } from '$lib/services/auth';
  import { pingServer, redactSubsonicUrl } from '$lib/services/subsonic';
  import { runFullSync } from '$lib/services/sync';
  import { getMaxCacheSize, setMaxCacheSize } from '$lib/services/download';
  import {
    getRequireHttps,
    setRequireHttps,
    getWifiOnlyDownloads,
    setWifiOnlyDownloads,
    getScrobbleEnabled,
    setScrobbleEnabled,
    getWifiMaxBitRate,
    setMaxBitRate,
    type MaxBitRate,
  } from '$lib/services/prefs';
  import {
    getOnboardingState,
    saveOnboardingState,
    skipOnboarding,
    completeOnboarding,
    type OnboardingStep,
    type OnboardingPath,
  } from '$lib/services/onboarding';
  import { classifyHost, hostnameOf, httpLoginPolicy } from '$lib/utils/hostClass';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { toast } from '$lib/stores/toast.svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';
  import { Button, Card, Input } from '$lib/components/ui';
  import {
    ArrowLeft,
    ArrowRight,
    Check,
    HardDrive,
    Lock,
    Play,
    RefreshCw,
    Server,
    ShieldAlert,
    Sparkles,
    Wifi,
  } from '@lucide/svelte';

  const BYTES_PER_GB = 1024 * 1024 * 1024;
  const isWebPreview = typeof window !== 'undefined' && '__RESONANCE_WEB_SHIM__' in window;

  const STEPS: readonly { id: OnboardingStep; n: string; label: string }[] = [
    { id: 'welcome', n: '01', label: 'Welcome' },
    { id: 'connect', n: '02', label: 'Connect' },
    { id: 'sync', n: '03', label: 'Sync & defaults' },
  ];

  const QUALITY_OPTIONS: readonly { value: MaxBitRate; label: string; detail: string }[] = [
    { value: 0, label: 'Original', detail: 'No transcode — exact stored file' },
    { value: 320, label: '320 kbps', detail: 'Transcode on the fly' },
    { value: 192, label: '192 kbps', detail: 'Smaller stream, data saver' },
    { value: 128, label: '128 kbps', detail: 'Lowest bandwidth' },
  ];

  const valueProps = [
    {
      icon: HardDrive,
      title: 'Original files',
      body: 'No transcode by default — the exact FLAC/ALAC your server stores.',
    },
    {
      icon: Sparkles,
      title: 'Local-first',
      body: 'Albums, tracks and artwork cached locally for instant browsing.',
    },
    {
      icon: Lock,
      title: 'Zero telemetry',
      body: 'No analytics, no pings. Scrobbling stays off unless you opt in.',
    },
  ];

  const saved = getOnboardingState();
  let step = $state<OnboardingStep>(saved.status === 'pending' ? saved.step : 'welcome');
  let pathChoice = $state<OnboardingPath>(saved.status === 'pending' ? saved.path : null);
  let storageWarning = $state('');
  let errorMessage = $state('');

  // Welcome / demo
  let isDemoLoading = $state(false);

  // Connect
  let serverUrl = $state(saved.serverUrl);
  let username = $state(saved.username);
  let password = $state('');
  let selectedServerId = $state<string | null>(null);
  let connectionStatus = $state<'idle' | 'testing' | 'success' | 'failed' | 'blocked'>('idle');
  let connectionMessage = $state('');
  let connectionLabel = $state('');
  let httpGate = $state<'none' | 'confirm-private' | 'typed-public'>('none');
  let httpConfirmText = $state('');
  let httpConfirmError = $state('');
  let isTesting = $derived(connectionStatus === 'testing');
  let canContinueConnect = $derived(connectionStatus === 'success');

  // Shared defaults
  let requireHttps = $state(getRequireHttps());
  let wifiOnly = $state(getWifiOnlyDownloads());
  let scrobbleEnabled = $state(getScrobbleEnabled());
  let quality = $state<MaxBitRate>(getWifiMaxBitRate());
  let cacheCapInput = $state('10');
  let cacheCapDirty = $state(false);
  let cacheCapStatus = $state('');
  let cacheCapError = $state('');

  // Sync
  let syncState = $state<'idle' | 'running' | 'success' | 'error'>('idle');
  let syncError = $state('');
  let syncPhase = $derived(syncProgress.phase);
  let syncPhaseLabel = $derived(phaseLabel(syncPhase));
  let syncCount = $derived(
    `${syncProgress.processed} / ${syncProgress.total > 0 ? syncProgress.total : '—'}`,
  );
  let syncPercent = $derived(syncProgress.total > 0 ? syncProgress.percent : 0);

  function phaseLabel(phase: typeof syncPhase): string {
    switch (phase) {
      case 'artists':
        return 'Indexing artists';
      case 'albums':
        return 'Indexing albums';
      case 'tracks':
        return 'Indexing tracks';
      case 'finalizing':
        return 'Finalizing library';
      case 'complete':
        return 'Sync complete';
      case 'error':
        return 'Sync failed';
      default:
        return 'Preparing library sync';
    }
  }

  function persistStep(next: OnboardingStep) {
    step = next;
    saveOnboardingState({ step: next, path: pathChoice });
  }

  function goWelcome() {
    persistStep('welcome');
  }

  function chooseServer() {
    pathChoice = 'server';
    errorMessage = '';
    persistStep('connect');
  }

  async function chooseDemo() {
    errorMessage = '';
    storageWarning = '';
    if (!isWebPreview) {
      toast.showToast({
        type: 'info',
        title: 'Demo library',
        message: 'Demo mode is available in the web preview. Connect your server to continue.',
      });
      await goto('/login');
      return;
    }
    isDemoLoading = true;
    try {
      const demoUrl = 'https://demo.resonance.local';
      const demoUser = 'demo';
      const demoPassword = 'demo';
      const salt = generateSalt();
      const { token } = await invoke<TokenDerivation>('derive_subsonic_token', {
        password: demoPassword,
        salt,
      });
      await pingServer(demoUrl, demoUser, token, salt);
      try {
        await saveCredentials(demoUrl, demoUser, token, salt, false);
      } catch (e) {
        storageWarning = sanitizeErrorMessage(
          e,
          'Secure keychain unavailable — credentials are only kept in memory and will be lost when you quit.',
        );
      }
      auth.serverUrl = demoUrl;
      auth.username = demoUser;
      auth.token = token;
      auth.salt = salt;
      auth.allowInsecure = false;
      await updateAuth(demoUrl, demoUser, token, salt);
      await auth.refreshServers();
      pathChoice = 'demo';
      serverUrl = demoUrl;
      username = demoUser;
      saveOnboardingState({ path: 'demo', serverUrl: demoUrl, username: demoUser });
      persistStep('sync');
      void startSync();
    } catch (e) {
      errorMessage = sanitizeErrorMessage(e, 'Could not open the demo library.');
    } finally {
      isDemoLoading = false;
    }
  }

  function validateUrl(url: string): string | null {
    if (!url) return 'Server URL is required.';
    try {
      const parsed = new URL(url);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
        return 'Server URL must start with https:// or http://';
      }
      if (!parsed.hostname) return 'Server URL must have a valid hostname.';
    } catch {
      return 'Invalid URL format. Example: https://music.yourdomain.com';
    }
    return null;
  }

  function resetConnection() {
    connectionStatus = 'idle';
    connectionMessage = '';
    connectionLabel = '';
    httpGate = 'none';
    httpConfirmText = '';
    httpConfirmError = '';
  }

  function onFieldsChange() {
    selectedServerId = null;
    resetConnection();
    errorMessage = '';
  }

  function pickSavedServer(server: { id: string; serverUrl: string; username: string }) {
    selectedServerId = server.id;
    serverUrl = server.serverUrl;
    username = server.username;
    password = '';
    errorMessage = '';
    resetConnection();
    pathChoice = 'server';
    saveOnboardingState({ path: 'server', serverUrl, username });
  }

  function toggleRequireHttps(value: boolean) {
    requireHttps = value;
    setRequireHttps(value);
    if (httpGate !== 'none') cancelGate();
    if (connectionStatus !== 'idle' && connectionStatus !== 'testing') resetConnection();
  }

  function cancelGate() {
    httpGate = 'none';
    httpConfirmText = '';
    httpConfirmError = '';
  }

  async function testConnection() {
    if (connectionStatus === 'testing') return;
    errorMessage = '';
    httpGate = 'none';
    httpConfirmText = '';
    httpConfirmError = '';
    connectionMessage = '';
    connectionLabel = '';

    serverUrl = serverUrl.trim();
    username = username.trim();

    if (!serverUrl || !username) {
      connectionStatus = 'failed';
      connectionMessage = 'Enter the server URL and username.';
      return;
    }
    if (!selectedServerId && !password) {
      connectionStatus = 'failed';
      connectionMessage = 'Enter your password.';
      return;
    }
    const urlError = validateUrl(serverUrl);
    if (urlError) {
      connectionStatus = 'failed';
      connectionMessage = urlError;
      return;
    }

    const policy = httpLoginPolicy(serverUrl, requireHttps);
    if (policy === 'block') {
      connectionStatus = 'blocked';
      connectionMessage =
        'HTTPS is required: this is a public host reached over plain HTTP, so your credentials would travel unencrypted. Use https://, or turn off “Require HTTPS”.';
      return;
    }
    if (policy === 'allow') {
      await runTest(false);
      return;
    }

    if (classifyHost(serverUrl) === 'public') {
      connectionStatus = 'idle';
      connectionMessage = '';
      httpGate = 'typed-public';
      return;
    }
    if (await hasInsecureAck(serverUrl, username)) {
      await runTest(true);
      return;
    }
    connectionStatus = 'idle';
    connectionMessage = '';
    httpGate = 'confirm-private';
  }

  async function confirmPrivateHttp() {
    httpGate = 'none';
    await runTest(true);
  }

  async function confirmPublicHttp() {
    const expected = hostnameOf(serverUrl);
    if (httpConfirmText.trim().toLowerCase() !== expected.toLowerCase()) {
      httpConfirmError = `Type “${expected}” exactly to continue over HTTP.`;
      return;
    }
    httpConfirmError = '';
    httpConfirmText = '';
    httpGate = 'none';
    await runTest(true);
  }

  async function runTest(allowInsecure: boolean) {
    connectionStatus = 'testing';
    const host = hostnameOf(serverUrl);
    connectionMessage = allowInsecure
      ? `Connecting over unencrypted HTTP to ${host}…`
      : `Testing connection to ${host}…`;

    try {
      let token = '';
      let salt = '';
      if (selectedServerId && !password) {
        const switched = await auth.switchTo(selectedServerId);
        if (!switched || !auth.token || !auth.salt) {
          throw new Error('Saved server credentials are unavailable. Unlock your keychain and try again.');
        }
        token = auth.token;
        salt = auth.salt;
      } else {
        salt = generateSalt();
        const derived = await invoke<TokenDerivation>('derive_subsonic_token', {
          password,
          salt,
        });
        token = derived.token;
      }

      await pingServer(serverUrl, username, token, salt);

      try {
        await saveCredentials(serverUrl, username, token, salt, allowInsecure);
      } catch (e) {
        storageWarning = sanitizeErrorMessage(
          e,
          'Secure keychain unavailable — credentials are only kept in memory and will be lost when you quit.',
        );
      }

      auth.serverUrl = serverUrl;
      auth.username = username;
      auth.token = token;
      auth.salt = salt;
      auth.allowInsecure = allowInsecure;
      await updateAuth(serverUrl, username, token, salt);
      await auth.refreshServers();

      password = '';
      connectionLabel = host;
      connectionStatus = 'success';
      connectionMessage = allowInsecure
        ? `Connected to ${host} over HTTP (unencrypted).`
        : `Connected to ${host}.`;
      pathChoice = 'server';
      saveOnboardingState({ path: 'server', serverUrl, username, step: 'connect' });
    } catch (e) {
      connectionStatus = 'failed';
      connectionMessage = sanitizeErrorMessage(e, 'Could not connect to the server.');
      httpGate = 'none';
      httpConfirmText = '';
      httpConfirmError = '';
    }
  }

  function continueToSync() {
    if (!canContinueConnect) return;
    pathChoice = 'server';
    persistStep('sync');
    void startSync();
  }

  function backToConnect() {
    pathChoice = 'server';
    persistStep('connect');
  }

  async function startSync() {
    if (syncState === 'running') return;
    if (!auth.isAuthenticated) {
      syncState = 'error';
      syncError = 'Connect a server before syncing.';
      return;
    }
    syncState = 'running';
    syncError = '';
    if (!connectivity.online) {
      syncState = 'error';
      syncError = 'You are offline. Reconnect and retry the sync.';
      return;
    }
    await runFullSync({
      onSuccess: () => {
        syncState = 'success';
      },
      onError: (msg) => {
        syncState = 'error';
        syncError = sanitizeErrorMessage(msg, 'Sync failed.');
      },
    });
    if (syncState === 'running') {
      syncState = 'error';
      syncError = 'Sync could not start. Check the connection and try again.';
    }
  }

  function retrySync() {
    if (syncState === 'running') return;
    void startSync();
  }

  function chooseQuality(value: MaxBitRate) {
    quality = value;
    setMaxBitRate(value);
  }

  function toggleWifiOnly(value: boolean) {
    wifiOnly = value;
    setWifiOnlyDownloads(value);
  }

  function toggleScrobble(value: boolean) {
    scrobbleEnabled = value;
    setScrobbleEnabled(value);
  }

  async function saveCacheCap(): Promise<boolean> {
    cacheCapStatus = '';
    cacheCapError = '';
    const gb = Number(cacheCapInput);
    if (!Number.isFinite(gb) || gb < 1 || gb > 100) {
      cacheCapError = 'Enter a cache cap between 1 and 100 GB.';
      return false;
    }
    const rounded = Math.round(gb);
    try {
      await setMaxCacheSize(rounded * BYTES_PER_GB);
      cacheCapInput = String(rounded);
      cacheCapDirty = false;
      cacheCapStatus = `Cache cap set to ${rounded} GB.`;
      return true;
    } catch (e) {
      cacheCapError = sanitizeErrorMessage(e, 'Could not update the cache cap.');
      return false;
    }
  }

  async function finishSetup() {
    if (syncState !== 'success') return;
    if (cacheCapDirty && !(await saveCacheCap())) return;
    completeOnboarding();
    await goto(auth.isAuthenticated ? '/' : '/login');
  }

  async function skipSetup() {
    skipOnboarding();
    await goto(auth.isAuthenticated ? '/' : '/login');
  }

  onMount(() => {
    void (async () => {
      if (!auth.isInitialized) await auth.init();
      await auth.refreshServers();

      try {
        const bytes = await getMaxCacheSize();
        const gb = bytes / BYTES_PER_GB;
        cacheCapInput = String(Number.isInteger(gb) ? gb : Math.round(gb * 100) / 100);
      } catch (e) {
        cacheCapError = sanitizeErrorMessage(e, 'Could not load the cache cap.');
      }

      if (step === 'sync') {
        if (pathChoice === 'demo' || pathChoice === 'server') {
          if (auth.isAuthenticated) {
            void startSync();
          } else {
            pathChoice = 'server';
            persistStep('connect');
          }
        } else {
          persistStep('welcome');
        }
      } else if (step === 'connect' && pathChoice !== 'server') {
        pathChoice = 'server';
        saveOnboardingState({ path: 'server' });
      }
    })();
  });
</script>

<div class="relative min-h-full overflow-hidden" style="background: var(--bg); color: var(--text-primary);">
  <div aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden">
    <div
      class="lg-ambient-orb-a absolute -top-40 left-[8%] h-[38rem] w-[38rem] rounded-full opacity-25 blur-[120px]"
      style="background: radial-gradient(circle, rgba(232,164,58,0.75) 0%, transparent 70%);"
    ></div>
    <div
      class="lg-ambient-orb-b absolute -right-24 bottom-[-10rem] h-[40rem] w-[40rem] rounded-full opacity-20 blur-[120px]"
      style="background: radial-gradient(circle, rgba(91,154,139,0.75) 0%, transparent 70%);"
    ></div>
  </div>

  <div class="relative z-10 mx-auto flex min-h-screen w-full max-w-[860px] flex-col px-6 pt-7 pb-28">
    <header class="flex flex-wrap items-center justify-between gap-4">
      <div class="flex items-center gap-2.5">
        <BrandMark size={24} />
        <span class="heading heading-serif text-xl">Resonance</span>
        <span
          class="rounded-full px-2 py-0.5 font-mono text-[10px] uppercase tracking-[0.12em]"
          style="background: var(--accent-muted); color: var(--accent);"
        >
          Premium
        </span>
      </div>
      <button
        type="button"
        class="cursor-pointer text-xs text-[var(--text-secondary)] underline-offset-4 hover:text-[var(--text-primary)] hover:underline"
        onclick={skipSetup}
      >
        Skip for now
      </button>
    </header>

    <ol class="mt-7 flex items-center gap-1.5 sm:gap-2" aria-label="Onboarding progress">
      {#each STEPS as s, i (s.id)}
        {@const current = step === s.id}
        {@const done = STEPS.findIndex((x) => x.id === step) > i}
        <li class="flex min-w-0 flex-1 items-center gap-1.5 sm:gap-2">
          <div
            class="flex min-w-0 items-center gap-2 rounded-full py-1 pr-2 text-xs"
            aria-current={current ? 'step' : undefined}
          >
            <span
              class="flex h-6 w-6 shrink-0 items-center justify-center rounded-full font-mono text-[11px] transition-colors"
              style={current
                ? 'background: var(--accent); color: var(--color-surface-0);'
                : done
                  ? 'background: var(--accent-muted); color: var(--accent);'
                  : 'background: var(--color-surface-3); color: var(--text-tertiary);'}
            >
              {#if done}
                <Check size={13} strokeWidth={2.5} />
              {:else}
                {i + 1}
              {/if}
            </span>
            <span
              class="hidden truncate sm:inline"
              style={current ? 'color: var(--text-primary);' : 'color: var(--text-secondary);'}
            >
              {s.label}
            </span>
          </div>
          {#if i < STEPS.length - 1}
            <span
              class="h-px flex-1"
              style={done ? 'background: var(--accent-tint-border);' : 'background: var(--border);'}
            ></span>
          {/if}
        </li>
      {/each}
    </ol>

    <div class="flex flex-1 flex-col justify-center py-8">
      {#if errorMessage}
        <div
          role="alert"
          class="mb-5 rounded-xl border p-3 text-xs leading-relaxed"
          style="background: var(--error-muted); border-color: var(--error); color: var(--error-light);"
        >
          {errorMessage}
        </div>
      {/if}
      {#if storageWarning}
        <div
          role="alert"
          class="mb-5 rounded-xl border p-3 text-xs leading-relaxed"
          style="background: var(--warning-muted); border-color: var(--warning); color: var(--warning-light);"
        >
          {storageWarning}
        </div>
      {/if}

      {#if step === 'welcome'}
        <div class="animate-fade-in">
          <p class="eyebrow mb-3" style="color: var(--accent);">Welcome to Resonance Premium</p>
          <h1
            class="heading heading-serif text-[2.75rem] leading-[1.05] tracking-tight sm:text-[3.25rem]"
            style="text-wrap: balance;"
          >
            Your music, settled in before the first track.
          </h1>
          <p class="mt-4 max-w-[56ch] text-base leading-relaxed text-[var(--text-secondary)]">
            Connect a Navidrome, Gonic or Subsonic server — or take the built-in demo library for a
            spin first. A few quiet defaults, then your music is ready.
          </p>

          <div class="mt-8 grid gap-4 sm:grid-cols-3">
            {#each valueProps as item (item.title)}
              <div class="border-t pt-3" style="border-color: var(--border);">
                <div class="mb-1.5 flex items-center gap-2" style="color: var(--accent);">
                  <item.icon size={16} />
                  <span class="text-sm font-medium text-[var(--text-primary)]">{item.title}</span>
                </div>
                <p class="text-xs leading-relaxed text-[var(--text-secondary)]">{item.body}</p>
              </div>
            {/each}
          </div>

          <div class="mt-9 grid gap-4 sm:grid-cols-2">
            <Card class="flex flex-col p-6">
              <div
                class="mb-3 flex h-9 w-9 items-center justify-center rounded-full"
                style="background: rgba(255,255,255,0.06); color: var(--text-secondary);"
              >
                <Play size={16} />
              </div>
              <h2 class="heading heading-serif text-2xl">Try the demo library</h2>
              <p class="mt-1.5 mb-5 text-sm leading-relaxed text-[var(--text-secondary)]">
                Poke around immediately with sample albums, playlists and a mock sync. No server or
                account needed.
              </p>
              <Button
                variant="secondary"
                class="mt-auto w-full"
                disabled={isDemoLoading}
                onclick={chooseDemo}
              >
                {#if isDemoLoading}
                  <span class="spinner h-4 w-4" aria-hidden="true"></span>
                  Opening demo…
                {:else}
                  Open demo library
                  <ArrowRight size={15} />
                {/if}
              </Button>
            </Card>

            <Card class="flex flex-col border-[var(--accent-tint-border)] p-6">
              <div
                class="mb-3 flex h-9 w-9 items-center justify-center rounded-full"
                style="background: var(--accent-muted); color: var(--accent);"
              >
                <Server size={16} />
              </div>
              <h2 class="heading heading-serif text-2xl">Connect your server</h2>
              <p class="mt-1.5 mb-5 text-sm leading-relaxed text-[var(--text-secondary)]">
                Point Resonance at your own music. HTTPS required by default; saved servers are
                right there when you come back.
              </p>
              <Button class="mt-auto w-full" onclick={chooseServer}>
                Connect server
                <ArrowRight size={15} />
              </Button>
            </Card>
          </div>
        </div>
      {:else if step === 'connect'}
        <div class="animate-fade-in">
          <p class="eyebrow mb-2" style="color: var(--accent);">Step 02 · Connect</p>
          <h1 class="heading heading-serif text-4xl sm:text-5xl">Where does your music live?</h1>
          <p class="mt-2 mb-6 max-w-[58ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            Pick a saved server or type a new address. We test the connection before moving on.
          </p>

          <Card class="p-5 sm:p-6">
            <div class="grid gap-6 md:grid-cols-[0.92fr_1.08fr]">
              <div>
                <p class="eyebrow mb-2">Saved servers</p>
                {#if auth.servers.length === 0}
                  <p class="text-sm leading-relaxed text-[var(--text-tertiary)]">
                    No saved servers yet. Enter a server address to get started.
                  </p>
                {:else}
                  <div class="space-y-2">
                    {#each auth.servers as server (server.id)}
                      {@const selected = selectedServerId === server.id}
                      <button
                        type="button"
                        class="w-full cursor-pointer rounded-xl border p-3 text-left transition-colors"
                        style={selected
                          ? 'background: var(--accent-tint); border-color: var(--accent-tint-border);'
                          : 'background: rgba(255,255,255,0.025); border-color: var(--border);'}
                        aria-pressed={selected}
                        aria-label={`Saved server ${server.username} at ${redactSubsonicUrl(server.serverUrl)}`}
                        onclick={() => pickSavedServer(server)}
                      >
                        <div class="flex items-center justify-between gap-2">
                          <span class="truncate text-sm font-medium">{server.username}</span>
                          {#if isHttpUrl(server.serverUrl)}
                            <span
                              class="rounded px-1.5 py-0.5 font-mono text-[10px]"
                              style="background: var(--warning-muted); color: var(--warning-light);"
                            >
                              HTTP
                            </span>
                          {:else}
                            <span
                              class="rounded px-1.5 py-0.5 font-mono text-[10px]"
                              style="background: var(--success-muted); color: var(--success-light);"
                            >
                              HTTPS
                            </span>
                          {/if}
                        </div>
                        <div class="mt-0.5 truncate font-mono text-[11px] text-[var(--text-secondary)]">
                          {redactSubsonicUrl(server.serverUrl)}
                        </div>
                      </button>
                    {/each}
                  </div>
                {/if}
                {#if isWebPreview}
                  <button
                    type="button"
                    class="mt-3 cursor-pointer text-xs text-[var(--text-secondary)] underline-offset-4 hover:underline"
                    onclick={chooseDemo}
                  >
                    Skip and try the demo library instead
                  </button>
                {/if}
              </div>

              <form
                class="space-y-3"
                onsubmit={(e) => {
                  e.preventDefault();
                  void testConnection();
                }}
              >
                <div>
                  <label for="onboarding-url" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                    Server URL
                  </label>
                  <Input
                    id="onboarding-url"
                    type="url"
                    placeholder="https://music.yourdomain.com"
                    bind:value={serverUrl}
                    oninput={onFieldsChange}
                  />
                </div>
                <div class="grid grid-cols-2 gap-3">
                  <div>
                    <label for="onboarding-user" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                      Username
                    </label>
                    <Input
                      id="onboarding-user"
                      type="text"
                      placeholder="you"
                      bind:value={username}
                      oninput={onFieldsChange}
                    />
                  </div>
                  <div>
                    <label for="onboarding-pass" class="mb-1 block text-xs font-medium text-[var(--text-secondary)]">
                      Password
                    </label>
                    <Input
                      id="onboarding-pass"
                      type="password"
                      placeholder="••••••••"
                      bind:value={password}
                      oninput={onFieldsChange}
                    />
                  </div>
                </div>

                <label
                  class="flex cursor-pointer items-start justify-between gap-3 rounded-xl border p-3"
                  style="border-color: var(--border); background: rgba(255,255,255,0.025);"
                >
                  <span>
                    <span class="flex items-center gap-1.5 text-sm font-medium">
                      <Lock size={14} style="color: var(--accent);" />
                      Require HTTPS
                    </span>
                    <span class="mt-1 block text-[11px] leading-relaxed text-[var(--text-tertiary)]">
                      Public HTTP is blocked. Private LAN HTTP asks for one confirmation; with this
                      off, public hosts require typing the hostname.
                    </span>
                  </span>
                  <input
                    type="checkbox"
                    class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--accent)]"
                    aria-label="Require HTTPS"
                    checked={requireHttps}
                    onchange={(e) => toggleRequireHttps(e.currentTarget.checked)}
                  />
                </label>

                {#if httpGate === 'confirm-private'}
                  <div
                    class="rounded-xl border p-4 text-sm"
                    style="background: var(--warning-muted); border-color: var(--warning); color: var(--warning-light);"
                    role="alertdialog"
                    aria-labelledby="onboarding-http-warning-title"
                    aria-describedby="onboarding-http-warning-desc"
                  >
                    <p id="onboarding-http-warning-title" class="mb-2 font-medium">
                      Insecure Connection Warning
                    </p>
                    <p id="onboarding-http-warning-desc" class="mb-3">
                      You are about to connect over unencrypted HTTP to a local/private host. Your
                      password never leaves this device unhashed, but the sign-in key sent in its
                      place travels in plain text on this network.
                    </p>
                    <div class="flex gap-2">
                      <button
                        type="button"
                        onclick={confirmPrivateHttp}
                        disabled={isTesting}
                        class="btn btn-warning flex-1 rounded-lg"
                      >
                        Connect anyway
                      </button>
                      <button
                        type="button"
                        onclick={cancelGate}
                        class="btn btn-secondary flex-1 rounded-lg py-2 text-sm font-medium transition-colors touch-44"
                      >
                        Go back
                      </button>
                    </div>
                  </div>
                {/if}

                {#if httpGate === 'typed-public'}
                  <div
                    class="rounded-xl border p-4 text-sm"
                    style="background: var(--error-muted); border-color: var(--error); color: var(--error-light);"
                    role="alertdialog"
                    aria-labelledby="onboarding-http-public-title"
                    aria-describedby="onboarding-http-public-desc"
                  >
                    <p id="onboarding-http-public-title" class="mb-2 font-medium">
                      Public HTTP Server
                    </p>
                    <p id="onboarding-http-public-desc" class="mb-3">
                      This host is not private. Connecting over HTTP sends a sign-in key derived
                      from your password in plain text over the public internet. Type the hostname
                      below to confirm you understand the risk.
                    </p>
                    <label
                      for="onboarding-http-confirm"
                      class="eyebrow mb-1 block"
                      style="color: var(--text-secondary);"
                    >
                      Hostname
                    </label>
                    <input
                      id="onboarding-http-confirm"
                      type="text"
                      bind:value={httpConfirmText}
                      placeholder={hostnameOf(serverUrl)}
                      class="mb-3 w-full rounded-lg px-3 py-3"
                      style="background: var(--input-bg); border: var(--border-w) solid var(--input-border); color: var(--input-text);"
                      autocomplete="off"
                      spellcheck="false"
                    />
                    {#if httpConfirmError}
                      <p role="alert" class="mb-2 text-xs">{httpConfirmError}</p>
                    {/if}
                    <div class="flex gap-2">
                      <button
                        type="button"
                        onclick={confirmPublicHttp}
                        disabled={isTesting}
                        class="btn btn-danger flex-1 rounded-lg"
                      >
                        Connect Over HTTP
                      </button>
                      <button
                        type="button"
                        onclick={cancelGate}
                        class="btn btn-secondary flex-1 rounded-lg py-2 text-sm font-medium transition-colors touch-44"
                      >
                        Go back
                      </button>
                    </div>
                  </div>
                {/if}

                {#if connectionStatus === 'testing'}
                  <div
                    role="status"
                    class="flex items-center gap-2 rounded-xl border p-3 text-xs"
                    style="border-color: var(--border); color: var(--text-secondary);"
                  >
                    <span class="spinner h-4 w-4" aria-hidden="true"></span>
                    {connectionMessage}
                  </div>
                {:else if connectionStatus === 'success'}
                  <div
                    role="status"
                    class="flex items-start gap-2 rounded-xl border p-3 text-xs leading-relaxed"
                    style="background: var(--success-muted); border-color: var(--success); color: var(--success-light);"
                  >
                    <Check size={15} class="mt-0.5 shrink-0" />
                    <span>{connectionMessage}</span>
                  </div>
                {:else if connectionStatus === 'failed' || connectionStatus === 'blocked'}
                  <div
                    role="alert"
                    class="rounded-xl border p-3 text-xs leading-relaxed"
                    style="background: var(--error-muted); border-color: var(--error); color: var(--error-light);"
                  >
                    {connectionMessage}
                  </div>
                {/if}

                <div class="flex flex-wrap gap-2">
                  <Button
                    type="submit"
                    variant="secondary"
                    class="flex-1"
                    disabled={isTesting || !serverUrl.trim()}
                  >
                    {#if isTesting}
                      <span class="spinner h-4 w-4" aria-hidden="true"></span>
                      Testing…
                    {:else}
                      Test connection
                    {/if}
                  </Button>
                  <Button class="flex-1" disabled={!canContinueConnect} onclick={continueToSync}>
                    Continue
                    <ArrowRight size={15} />
                  </Button>
                </div>
              </form>
            </div>
          </Card>

          <div class="mt-5 flex items-center justify-between">
            <Button variant="ghost" onclick={goWelcome}>
              <ArrowLeft size={15} />
              Back
            </Button>
          </div>
        </div>
      {:else}
        <div class="animate-fade-in">
          <p class="eyebrow mb-2" style="color: var(--accent);">Step 03 · Sync &amp; defaults</p>
          <h1 class="heading heading-serif text-4xl sm:text-5xl">Bringing your library in.</h1>
          <p class="mt-2 mb-6 max-w-[58ch] text-sm leading-relaxed text-[var(--text-secondary)]">
            {#if pathChoice === 'demo'}
              Indexing the demo library while you tune the defaults below.
            {:else}
              Indexing from {connectionLabel || hostnameOf(auth.serverUrl ?? serverUrl) || 'your server'}
              while you tune the defaults below.
            {/if}
          </p>

          <Card class="p-5 sm:p-6">
            <div
              class="rounded-xl border p-4"
              style="border-color: var(--border); background: rgba(0,0,0,0.18);"
            >
              <div class="mb-2 flex items-baseline justify-between gap-3">
                <div class="text-sm font-medium" role="status" aria-live="polite">
                  {#if syncState === 'success'}
                    Sync complete — library is ready
                  {:else if syncState === 'error'}
                    Sync paused
                  {:else}
                    {syncPhaseLabel}
                  {/if}
                </div>
                <div class="font-mono text-lg" style="color: var(--accent);">
                  {syncState === 'success' ? 100 : syncPercent}%
                </div>
              </div>
              <div
                class="h-2 w-full overflow-hidden rounded-full"
                style="background: rgba(255,255,255,0.08);"
                role="progressbar"
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow={syncState === 'success' ? 100 : syncPercent}
                aria-label="Library sync progress"
              >
                <div
                  class="h-full rounded-full transition-[width] duration-150"
                  style="width: {syncState === 'success' ? 100 : syncPercent}%; background: var(--accent);"
                ></div>
              </div>
              <div class="mt-3 flex items-center justify-between gap-3 text-xs">
                <span class="text-[var(--text-tertiary)]">Items indexed</span>
                <span class="font-mono" data-testid="sync-count">{syncCount}</span>
              </div>

              {#if syncState === 'error'}
                <div
                  role="alert"
                  class="mt-4 rounded-xl border p-3 text-xs leading-relaxed"
                  style="background: var(--error-muted); border-color: var(--error); color: var(--error-light);"
                >
                  <p class="mb-2">Sync failed: {syncError}</p>
                  <button
                    type="button"
                    class="btn btn-secondary inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs"
                    onclick={retrySync}
                  >
                    <RefreshCw size={13} aria-hidden="true" />
                    Retry sync
                  </button>
                </div>
              {/if}
            </div>

            <h2 class="mt-6 mb-3 text-sm font-semibold">Defaults for this device</h2>

            <div class="space-y-4">
              <div class="border-t pt-4" style="border-color: var(--border);">
                <div class="mb-2 flex items-center justify-between gap-2">
                  <div>
                    <div class="text-sm font-medium">Streaming quality</div>
                    <div class="text-[11px] text-[var(--text-tertiary)]">
                      {QUALITY_OPTIONS.find((o) => o.value === quality)?.detail ??
                        'No transcode — exact stored file'}
                    </div>
                  </div>
                  <span class="font-mono text-xs" style="color: var(--accent);">
                    {quality === 0 ? 'ORIGINAL' : `${quality} kbps`}
                  </span>
                </div>
                <div class="grid grid-cols-2 gap-2 sm:grid-cols-4">
                  {#each QUALITY_OPTIONS as option (option.value)}
                    {@const active = quality === option.value}
                    <button
                      type="button"
                      class="cursor-pointer rounded-full border px-3 py-1.5 text-xs transition-colors"
                      style={active
                        ? 'background: var(--accent-tint); border-color: var(--accent-tint-border); color: var(--accent);'
                        : 'border-color: var(--border); color: var(--text-secondary);'}
                      aria-pressed={active}
                      onclick={() => chooseQuality(option.value)}
                    >
                      {option.label}
                    </button>
                  {/each}
                </div>
              </div>

              <label
                class="flex cursor-pointer items-start justify-between gap-4 border-t pt-4"
                style="border-color: var(--border);"
              >
                <span>
                  <span class="flex items-center gap-1.5 text-sm font-medium">
                    <Wifi size={14} style="color: var(--accent);" />
                    Wi-Fi-only downloads
                  </span>
                  <span class="mt-0.5 block text-[11px] text-[var(--text-tertiary)]">
                    Keep offline downloads off cellular data. Recommended.
                  </span>
                </span>
                <input
                  type="checkbox"
                  class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--accent)]"
                  aria-label="Wi-Fi-only downloads"
                  checked={wifiOnly}
                  onchange={(e) => toggleWifiOnly(e.currentTarget.checked)}
                />
              </label>

              <div class="border-t pt-4" style="border-color: var(--border);">
                <div class="mb-2 flex items-center justify-between gap-4">
                  <div>
                    <label for="onboarding-cache-cap" class="text-sm font-medium">
                      Offline cache cap
                    </label>
                    <p class="mt-0.5 text-[11px] text-[var(--text-tertiary)]">
                      Oldest downloads are evicted past this limit.
                    </p>
                  </div>
                  <div class="flex items-center gap-1.5">
                    <input
                      id="onboarding-cache-cap"
                      type="number"
                      min="1"
                      max="100"
                      step="1"
                      inputmode="numeric"
                      value={cacheCapInput}
                      oninput={(e) => {
                        cacheCapInput = e.currentTarget.value;
                        cacheCapDirty = true;
                      }}
                      onchange={() => void saveCacheCap()}
                      class="w-20 rounded-lg px-2 py-1.5 text-right font-mono text-sm"
                      style="background: var(--input-bg); border: var(--border-w) solid var(--input-border); color: var(--input-text);"
                      aria-label="Cache cap (GB)"
                    />
                    <span class="font-mono text-sm" style="color: var(--accent);">GB</span>
                  </div>
                </div>
                {#if cacheCapStatus}
                  <p class="text-xs" role="status" style="color: var(--text-secondary);">
                    {cacheCapStatus}
                  </p>
                {/if}
                {#if cacheCapError}
                  <p class="text-xs" role="alert" style="color: var(--error-light);">
                    {cacheCapError}
                  </p>
                {/if}
              </div>

              <label
                class="flex cursor-pointer items-start justify-between gap-4 border-t pt-4"
                style="border-color: var(--border);"
              >
                <span>
                  <span class="flex items-center gap-1.5 text-sm font-medium">
                    <Lock size={14} style="color: var(--accent);" />
                    Require HTTPS
                  </span>
                  <span class="mt-0.5 block text-[11px] text-[var(--text-tertiary)]">
                    Same security preference as the connect step.
                  </span>
                </span>
                <input
                  type="checkbox"
                  class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--accent)]"
                  aria-label="Require HTTPS"
                  checked={requireHttps}
                  onchange={(e) => toggleRequireHttps(e.currentTarget.checked)}
                />
              </label>

              <div class="border-t pt-4" style="border-color: var(--border);">
                <label class="flex cursor-pointer items-start justify-between gap-4">
                  <span>
                    <span class="text-sm font-medium">Scrobbling</span>
                    <span class="mt-0.5 block text-[11px] leading-relaxed text-[var(--text-tertiary)]">
                      Off by default. Turning this on is an explicit opt-in to submitting plays to
                      your server's Last.fm / ListenBrainz scrobbler.
                    </span>
                  </span>
                  <input
                    type="checkbox"
                    class="mt-0.5 h-4 w-4 shrink-0 accent-[var(--accent)]"
                    aria-label="Scrobbling"
                    checked={scrobbleEnabled}
                    onchange={(e) => toggleScrobble(e.currentTarget.checked)}
                  />
                </label>
                {#if scrobbleEnabled}
                  <p
                    role="status"
                    class="mt-2 rounded-lg border px-3 py-2 text-[11px]"
                    style="background: var(--warning-muted); border-color: var(--warning); color: var(--warning-light);"
                  >
                    <ShieldAlert size={12} class="mr-1 inline" aria-hidden="true" />
                    Opted in — plays will be scrobbled once you finish setup.
                  </p>
                {/if}
              </div>
            </div>

            <div class="mt-6 flex items-center justify-between gap-3">
              <Button
                variant="ghost"
                disabled={syncState === 'running'}
                onclick={backToConnect}
              >
                <ArrowLeft size={15} />
                Back
              </Button>
              <div class="flex items-center gap-2">
                {#if syncState === 'running'}
                  <span class="text-[11px] text-[var(--text-tertiary)]">Syncing library…</span>
                {:else if syncState !== 'success'}
                  <span class="text-[11px] text-[var(--text-tertiary)]">
                    Finish once the library is ready.
                  </span>
                {/if}
                <Button disabled={syncState !== 'success'} onclick={finishSetup}>
                  Finish setup
                  <ArrowRight size={15} />
                </Button>
              </div>
            </div>
          </Card>
        </div>
      {/if}
    </div>
  </div>
</div>
