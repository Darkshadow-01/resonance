/**
 * PROTOTYPE ONLY — throwaway state for /prototype/onboarding.
 * In-memory mock data, no persistence, no network, no Tauri invoke.
 * Everything resets on reload. Delete this folder once the design is chosen.
 */
import { classifyHost, hostnameOf, httpLoginPolicy } from '$lib/utils/hostClass';

export type OnboardingStep = 'welcome' | 'connect' | 'sync' | 'tour';
export type PathChoice = 'demo' | 'server' | null;
export type ConnectionStatus = 'idle' | 'testing' | 'success' | 'failed' | 'blocked';
export type HttpGate = 'none' | 'confirm-private' | 'typed-public';
export type Quality = 'original' | '320' | '192' | '128';
export type SyncStatus = 'idle' | 'running' | 'complete';
export type TourStatus = 'idle' | 'active' | 'paused' | 'skipped' | 'completed';

export const STEP_ORDER: OnboardingStep[] = ['welcome', 'connect', 'sync', 'tour'];

export const STEP_META: Record<OnboardingStep, { n: string; label: string; kicker: string }> = {
  welcome: { n: '01', label: 'Welcome', kicker: 'Start here' },
  connect: { n: '02', label: 'Connect', kicker: 'Your library' },
  sync: { n: '03', label: 'Sync & defaults', kicker: 'Tune it' },
  tour: { n: '04', label: 'Tour', kicker: 'Show around' },
};

export interface SavedServer {
  id: string;
  name: string;
  url: string;
  username: string;
  detail: string;
}

export const SAVED_SERVERS: SavedServer[] = [
  {
    id: 'home',
    name: 'Home Navidrome',
    url: 'https://music.home.arpa',
    username: 'alex',
    detail: 'HTTPS · Last used 2 days ago · 2,431 albums',
  },
  {
    id: 'studio',
    name: 'Studio NAS',
    url: 'http://192.168.1.42:4533',
    username: 'alex',
    detail: 'Private LAN · HTTP · 48,102 tracks',
  },
  {
    id: 'cabin',
    name: 'Cabin Pi',
    url: 'https://fail.cabin.local',
    username: 'alex',
    detail: 'HTTPS · offline (mock failure host)',
  },
];

export interface QualityOption {
  value: Quality;
  label: string;
  detail: string;
}

export const QUALITY_OPTIONS: QualityOption[] = [
  { value: 'original', label: 'Original', detail: 'No transcode — exact stored file' },
  { value: '320', label: '320 kbps', detail: 'Transcode on the fly' },
  { value: '192', label: '192 kbps', detail: 'Smaller stream, data saver' },
  { value: '128', label: '128 kbps', detail: 'Lowest bandwidth' },
];

export interface TourStep {
  id: string;
  title: string;
  body: string;
  hint: string;
}

export const TOUR_STEPS: TourStep[] = [
  {
    id: 'library',
    title: 'Your library, indexed locally',
    body: 'Albums, artists, folders and playlists live in the local database, so browsing and search stay instant — even before the network answers.',
    hint: 'Sidebar → Library',
  },
  {
    id: 'dock',
    title: 'The now-playing dock',
    body: 'Queue, scrub and switch output without leaving the page. Pin it to the bottom or top from Settings → Playback.',
    hint: 'Bottom dock',
  },
  {
    id: 'shelf',
    title: 'Flip through your shelf',
    body: 'The CD shelf deck turns your collection into something tactile. Arrow keys flip cases; Esc returns to the grid.',
    hint: 'Home → Shelf deck',
  },
  {
    id: 'palette',
    title: 'Jump anywhere with :',
    body: 'Press : to open the command palette. Search tracks, albums, artists, or run any action in two keystrokes.',
    hint: 'Press : anywhere',
  },
];

export const SYNC_STATS = [
  { label: 'Albums', total: 1284 },
  { label: 'Tracks', total: 14902 },
  { label: 'Playlists', total: 312 },
];

export class OnboardingPrototypeState {
  step: OnboardingStep = $state('welcome');
  pathChoice: PathChoice = $state(null);

  // Connect step
  serverUrl = $state('');
  username = $state('');
  password = $state('');
  selectedServerId: string | null = $state(null);
  connectionStatus: ConnectionStatus = $state('idle');
  connectionMessage = $state('');
  connectedLabel = $state('');
  httpGate: HttpGate = $state('none');
  typedConfirm = $state('');
  confirmError = $state('');
  allowInsecureOnce = $state(false);

  // Shared preferences (defaults)
  requireHttps = $state(true);
  quality: Quality = $state('original');
  wifiOnly = $state(true);
  cacheCapGb = $state(10);
  scrobbleOptIn = $state(false);

  // Mock sync
  syncStatus: SyncStatus = $state('idle');
  syncProgress = $state(0);

  // Mock tour
  tourStatus: TourStatus = $state('idle');
  tourIndex = $state(0);

  private testTimer: ReturnType<typeof setTimeout> | null = null;
  private syncTimer: ReturnType<typeof setInterval> | null = null;

  get stepIndex(): number {
    return STEP_ORDER.indexOf(this.step);
  }

  get tourStep(): TourStep {
    return TOUR_STEPS[this.tourIndex] ?? TOUR_STEPS[0]!;
  }

  get syncStageLabel(): string {
    if (this.syncStatus === 'complete') return 'Sync complete — library is ready';
    if (this.syncStatus === 'running') {
      if (this.syncProgress < 25) return 'Reading manifests from server…';
      if (this.syncProgress < 55) return 'Indexing albums and artists…';
      if (this.syncProgress < 90) return 'Caching artwork and playlists…';
      return 'Finishing up…';
    }
    return 'Sync not started';
  }

  get canContinueConnect(): boolean {
    return this.connectionStatus === 'success';
  }

  get tourEntryLabel(): string {
    if (this.tourStatus === 'paused' || this.tourStatus === 'skipped') {
      return `Resume tour · step ${this.tourIndex + 1} of ${TOUR_STEPS.length}`;
    }
    if (this.tourStatus === 'completed') return 'Replay tour';
    return 'Start the tour';
  }

  // ——— Navigation ———
  go(step: OnboardingStep) {
    if (step === 'sync' && this.syncStatus === 'idle') this.startSync();
    if (step === 'tour' && this.tourStatus === 'idle') this.startTour();
    this.step = step;
  }

  next() {
    const i = STEP_ORDER.indexOf(this.step);
    const nextStep = STEP_ORDER[Math.min(STEP_ORDER.length - 1, i + 1)];
    if (nextStep) this.go(nextStep);
  }

  back() {
    const i = STEP_ORDER.indexOf(this.step);
    const prevStep = STEP_ORDER[Math.max(0, i - 1)];
    if (prevStep) this.go(prevStep);
  }

  chooseDemo() {
    this.pathChoice = 'demo';
    this.resetConnection();
    this.connectionStatus = 'success';
    this.connectedLabel = 'Demo Library';
    this.connectionMessage = 'Demo library selected — local mock data, no server needed.';
    this.go('sync');
  }

  chooseServer() {
    this.pathChoice = 'server';
    this.go('connect');
  }

  // ——— Connect ———
  pickSaved(server: SavedServer) {
    this.pathChoice = 'server';
    this.selectedServerId = server.id;
    this.serverUrl = server.url;
    this.username = server.username;
    this.password = '';
    this.resetConnection();
  }

  resetConnection() {
    this.clearTestTimer();
    this.connectionStatus = 'idle';
    this.connectionMessage = '';
    this.connectedLabel = '';
    this.httpGate = 'none';
    this.typedConfirm = '';
    this.confirmError = '';
    this.allowInsecureOnce = false;
  }

  setRequireHttps(value: boolean) {
    this.requireHttps = value;
    if (this.httpGate !== 'none') this.cancelGate();
    if (this.connectionStatus === 'blocked' || this.connectionStatus === 'failed') {
      this.connectionStatus = 'idle';
      this.connectionMessage = '';
    }
  }

  testConnection() {
    if (this.connectionStatus === 'testing') return;
    this.clearTestTimer();
    const url = this.serverUrl.trim();
    this.connectionStatus = 'idle';
    this.connectionMessage = '';
    this.connectedLabel = '';
    this.httpGate = 'none';
    this.typedConfirm = '';
    this.confirmError = '';
    this.allowInsecureOnce = false;

    try {
      const parsed = new URL(url);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
        this.connectionStatus = 'failed';
        this.connectionMessage = 'Server URL must start with https:// or http://.';
        return;
      }
    } catch {
      this.connectionStatus = 'failed';
      this.connectionMessage = 'Enter a valid URL, e.g. https://music.yourdomain.com';
      return;
    }

    const policy = httpLoginPolicy(url, this.requireHttps);
    if (policy === 'block') {
      this.connectionStatus = 'blocked';
      this.connectionMessage = `Require HTTPS blocked this: ${hostnameOf(url)} is a public host over plain HTTP. Use https://, or turn Require HTTPS off.`;
      return;
    }
    if (policy === 'acknowledge') {
      this.httpGate = classifyHost(url) === 'public' ? 'typed-public' : 'confirm-private';
      return;
    }
    this.runTest(false);
  }

  confirmPrivateHttp() {
    this.httpGate = 'none';
    this.runTest(true);
  }

  confirmPublicHttp() {
    const expected = hostnameOf(this.serverUrl).toLowerCase();
    if (this.typedConfirm.trim().toLowerCase() !== expected) {
      this.confirmError = `Type “${expected}” exactly to continue over HTTP.`;
      return;
    }
    this.confirmError = '';
    this.httpGate = 'none';
    this.runTest(true);
  }

  cancelGate() {
    this.httpGate = 'none';
    this.typedConfirm = '';
    this.confirmError = '';
    this.allowInsecureOnce = false;
  }

  private runTest(allowInsecure: boolean) {
    this.allowInsecureOnce = allowInsecure;
    const host = hostnameOf(this.serverUrl);
    this.connectionStatus = 'testing';
    this.connectionMessage = allowInsecure
      ? `Connecting over unencrypted HTTP to ${host} (mock)…`
      : `Touching ${host} over HTTPS (mock)…`;
    this.clearTestTimer();
    this.testTimer = setTimeout(() => {
      this.testTimer = null;
      if (/fail|offline|broken/i.test(host)) {
        this.connectionStatus = 'failed';
        this.connectedLabel = '';
        this.connectionMessage = `Could not reach ${host}. Check the address, or try the demo library.`;
        return;
      }
      const cls = classifyHost(this.serverUrl);
      const isHttp = this.serverUrl.trim().toLowerCase().startsWith('http://');
      const linkKind = cls === 'loopback' ? 'loopback' : cls === 'private' ? 'private LAN' : 'public host';
      this.connectionStatus = 'success';
      this.connectedLabel = host;
      this.connectionMessage = isHttp
        ? `Connected over HTTP to ${host} (${linkKind}, unencrypted). Mock server: Navidrome 0.54.`
        : `Connected to ${host}. Mock server: Navidrome 0.54 · OpenSubsonic 1.16.1.`;
    }, 950);
  }

  // ——— Sync ———
  startSync(force = false) {
    if (!force && (this.syncStatus === 'running' || this.syncStatus === 'complete')) return;
    this.clearSyncTimer();
    this.syncStatus = 'running';
    this.syncProgress = 0;
    this.syncTimer = setInterval(() => {
      this.syncProgress = Math.min(100, this.syncProgress + 4);
      if (this.syncProgress >= 100) {
        this.syncStatus = 'complete';
        this.clearSyncTimer();
      }
    }, 110);
  }

  replaySync() {
    this.clearSyncTimer();
    this.syncStatus = 'idle';
    this.syncProgress = 0;
    this.startSync(true);
  }

  setCacheCap(value: number) {
    if (!Number.isFinite(value)) return;
    this.cacheCapGb = Math.min(100, Math.max(1, Math.round(value)));
  }

  // ——— Tour ———
  startTour() {
    this.tourIndex = 0;
    this.tourStatus = 'active';
  }

  resumeTour() {
    if (this.tourStatus === 'paused' || this.tourStatus === 'skipped') {
      this.tourStatus = 'active';
      return;
    }
    this.startTour();
  }

  replayTour() {
    this.tourIndex = 0;
    this.tourStatus = 'active';
  }

  pauseTour() {
    if (this.tourStatus === 'active') this.tourStatus = 'paused';
  }

  skipTour() {
    this.tourStatus = 'skipped';
  }

  tourNext() {
    if (this.tourIndex >= TOUR_STEPS.length - 1) {
      this.tourStatus = 'completed';
      return;
    }
    this.tourIndex += 1;
  }

  tourPrev() {
    if (this.tourIndex > 0) this.tourIndex -= 1;
  }

  // ——— Lifecycle ———
  reset() {
    this.clearTestTimer();
    this.clearSyncTimer();
    this.step = 'welcome';
    this.pathChoice = null;
    this.serverUrl = '';
    this.username = '';
    this.password = '';
    this.selectedServerId = null;
    this.connectionStatus = 'idle';
    this.connectionMessage = '';
    this.connectedLabel = '';
    this.httpGate = 'none';
    this.typedConfirm = '';
    this.confirmError = '';
    this.allowInsecureOnce = false;
    this.requireHttps = true;
    this.quality = 'original';
    this.wifiOnly = true;
    this.cacheCapGb = 10;
    this.scrobbleOptIn = false;
    this.syncStatus = 'idle';
    this.syncProgress = 0;
    this.tourStatus = 'idle';
    this.tourIndex = 0;
  }

  destroy() {
    this.clearTestTimer();
    this.clearSyncTimer();
  }

  private clearTestTimer() {
    if (this.testTimer !== null) {
      clearTimeout(this.testTimer);
      this.testTimer = null;
    }
  }

  private clearSyncTimer() {
    if (this.syncTimer !== null) {
      clearInterval(this.syncTimer);
      this.syncTimer = null;
    }
  }
}
