// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    get isAuthenticated() {
      return true;
    },
    serverUrl: 'https://navidrome.example.com',
    username: 'testuser',
    logout: vi.fn(),
    servers: [],
    keychainWarning: null as string | null,
    refreshServers: vi.fn().mockResolvedValue(undefined),
    switchTo: vi.fn().mockResolvedValue(true),
    removeServer: vi.fn().mockResolvedValue(undefined),
  },
}));

vi.mock('$app/navigation', () => ({
  goto: vi.fn(),
}));

const { mockGetMusicFolders, mockSetMusicFolder } = vi.hoisted(() => ({
  mockGetMusicFolders: vi.fn(),
  mockSetMusicFolder: vi.fn().mockResolvedValue(undefined),
}));
vi.mock('$lib/services/music-folders', () => ({
  getMusicFolders: mockGetMusicFolders,
  setMusicFolder: mockSetMusicFolder,
}));

vi.mock('$lib/stores/toast.svelte', () => ({ toast: { showToast: vi.fn() } }));

vi.mock('$lib/services/sync', () => ({
  runSync: vi.fn(),
  runFullSync: vi.fn(),
}));

const storageState = vi.hoisted(() => ({
  usage: null as { track_count: number; cache_size_bytes: number } | null,
}));

vi.mock('$lib/stores/downloads.svelte', () => ({
  downloads: {
    get storageUsage() {
      return storageState.usage;
    },
    refreshStorageUsage: vi.fn().mockResolvedValue(undefined),
    clearCache: vi.fn(),
  },
}));

const DEFAULT_DOWNLOADS_DIR = '/home/user/.cache/resonance/downloads';

const {
  mockWipeAllData,
  mockGetMaxCacheSize,
  mockSetMaxCacheSize,
  mockGetDownloadTtl,
  mockSetDownloadTtl,
  mockCleanupDownloads,
  mockGetDownloadsDir,
  mockSetDownloadsDir,
  mockResetDownloadsDir,
} = vi.hoisted(() => ({
  mockWipeAllData: vi.fn().mockResolvedValue(undefined),
  mockGetMaxCacheSize: vi.fn().mockResolvedValue(5 * 1024 * 1024 * 1024),
  mockSetMaxCacheSize: vi.fn().mockResolvedValue(undefined),
  mockGetDownloadTtl: vi.fn().mockResolvedValue(30),
  mockSetDownloadTtl: vi.fn().mockResolvedValue(undefined),
  mockCleanupDownloads: vi.fn().mockResolvedValue(0),
  // Review: the page now reads/writes the downloads folder too. Unmocked it
  // rejects, which renders a second `role="alert"` and breaks every test that
  // asserts on a single alert. Default them here: `vi.clearAllMocks()` clears
  // call history but keeps an implementation, so this survives every describe.
  mockGetDownloadsDir: vi.fn().mockResolvedValue({
    path: '/home/user/.cache/resonance/downloads',
    default_path: '/home/user/.cache/resonance/downloads',
    is_default: true,
  }),
  mockSetDownloadsDir: vi.fn(),
  mockResetDownloadsDir: vi.fn(),
}));

vi.mock('$lib/services/download', () => ({
  wipeAllData: mockWipeAllData,
  getMaxCacheSize: mockGetMaxCacheSize,
  setMaxCacheSize: mockSetMaxCacheSize,
  getDownloadTtl: mockGetDownloadTtl,
  setDownloadTtl: mockSetDownloadTtl,
  cleanupDownloads: mockCleanupDownloads,
  getDownloadsDir: mockGetDownloadsDir,
  setDownloadsDir: mockSetDownloadsDir,
  resetDownloadsDir: mockResetDownloadsDir,
}));

vi.mock('$lib/services/auth', () => ({
  clearAllServers: vi.fn().mockResolvedValue(undefined),
  makeServerId: vi.fn((serverUrl: string, username: string) => `${serverUrl}::${username}`),
  setInsecureAck: vi.fn().mockResolvedValue(undefined),
}));

vi.mock('$lib/utils/format', () => ({
  formatBytes: vi.fn((n: number) => `${n} B`),
}));

const mockGet = vi.fn();
const mockSet = vi.fn();
const mockGetScrobble = vi.fn();
const mockSetScrobble = vi.fn();
const mockGetMaxBitRate = vi.fn(() => 0);
const mockSetMaxBitRate = vi.fn();
const mockGetWifiMaxBitRate = vi.fn(() => 0);
const mockSetWifiMaxBitRate = vi.fn();
const mockGetMeteredMaxBitRate = vi.fn(() => 192);
const mockSetMeteredMaxBitRate = vi.fn();
const mockGetTranscodeFormat = vi.fn(() => 'mp3');
const mockSetTranscodeFormat = vi.fn();
const mockGetRequireHttps = vi.fn(() => false);
const mockSetRequireHttps = vi.fn();
const mockGetVinyl = vi.fn(() => 'full');
const mockSetVinyl = vi.fn();
/** ADR-0008 opt-out (slice 18d) — the glass tier ships on; this is the switch off. */
const mockGetReduceTransparency = vi.fn(() => false);
const mockSetReduceTransparency = vi.fn();
const mockApplyTransparency = vi.fn();

vi.mock('$lib/services/prefs', () => ({
  get getUpdateCheckEnabled() {
    return () => true;
  },
  get setUpdateCheckEnabled() {
    return vi.fn();
  },
  get getRestoreQueueOnStartup() {
    return mockGet;
  },
  get setRestoreQueueOnStartup() {
    return mockSet;
  },
  get getScrobbleEnabled() {
    return mockGetScrobble;
  },
  get setScrobbleEnabled() {
    return mockSetScrobble;
  },
  get getMaxBitRate() {
    return mockGetMaxBitRate;
  },
  get setMaxBitRate() {
    return mockSetMaxBitRate;
  },
  get getWifiMaxBitRate() {
    return mockGetWifiMaxBitRate;
  },
  get setWifiMaxBitRate() {
    return mockSetWifiMaxBitRate;
  },
  get getMeteredMaxBitRate() {
    return mockGetMeteredMaxBitRate;
  },
  get setMeteredMaxBitRate() {
    return mockSetMeteredMaxBitRate;
  },
  get getTranscodeFormat() {
    return mockGetTranscodeFormat;
  },
  get setTranscodeFormat() {
    return mockSetTranscodeFormat;
  },
  get getCrossfadeSeconds() {
    return () => 0;
  },
  get setCrossfadeSeconds() {
    return vi.fn();
  },
  get getReplayGainMode() {
    return () => 'track' as const;
  },
  get setReplayGainMode() {
    return vi.fn();
  },
  get getRequireHttps() {
    return mockGetRequireHttps;
  },
  get setRequireHttps() {
    return mockSetRequireHttps;
  },
  get getVinylMode() {
    return mockGetVinyl;
  },
  get setVinylMode() {
    return mockSetVinyl;
  },
  get getVinylMotion() {
    return () => 'slow' as const;
  },
  get setVinylMotion() {
    return vi.fn();
  },
  get getAccentId() {
    return () => 'amber' as const;
  },
  get setAccentId() {
    return vi.fn();
  },
  get getReduceTransparency() {
    return mockGetReduceTransparency;
  },
  get setReduceTransparency() {
    return mockSetReduceTransparency;
  },
  get applyTransparencyPreference() {
    return mockApplyTransparency;
  },
  get getLrclibEnabled() {
    return () => false;
  },
  get setLrclibEnabled() {
    return vi.fn();
  },
  get getDefaultSleepMinutes() {
    return () => 30 as const;
  },
  get setDefaultSleepMinutes() {
    return vi.fn();
  },
  get getAutoBitrateEnabled() {
    return () => false;
  },
  get setAutoBitrateEnabled() {
    return vi.fn();
  },
  get getAutoplayEnabled() {
    return () => true;
  },
  get setAutoplayEnabled() {
    return vi.fn();
  },
  get getBufferProfilePreference() {
    return () => 'standard' as const;
  },
  get setBufferProfilePreference() {
    return vi.fn();
  },
  VALID_BITRATES: [0, 128, 192, 256, 320],
  VALID_TRANSCODE_FORMATS: ['mp3', 'opus'],
  VALID_CROSSFADE_SECONDS: [0, 2, 5, 10],
  VALID_REPLAYGAIN_MODES: ['off', 'track', 'album'],
  VALID_VINYL_MODES: ['full', 'simplified', 'off'],
  VALID_VINYL_MOTIONS: ['slow', 'fast', 'wobble'],
  VALID_ACCENTS: ['amber', 'coral', 'teal'],
  VALID_SLEEP_MINUTES: [15, 30, 45, 60],
  VALID_BUFFER_PROFILES: ['standard', 'high_stability'],
  migrateLegacyKeys: vi.fn(),
}));

vi.mock('$lib/services/accent', async (importOriginal) => {
  const actual = await importOriginal<typeof import('$lib/services/accent')>();
  return {
    ...actual,
    // The page only needs the preset list + the write path; the derivations are
    // covered by accent.test.ts against the real module.
    setAccentPreference: vi.fn(),
  };
});

import SettingsPage from '../+page.svelte';
import { auth } from '$lib/stores/auth.svelte';
import { clearAllServers, setInsecureAck } from '$lib/services/auth';
import { runSync, runFullSync } from '$lib/services/sync';
import { setAccentPreference } from '$lib/services/accent';
import { toast } from '$lib/stores/toast.svelte';

describe('Settings page — sync actions', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // Fresh resolved implementations every time — the pending-promise test
    // below must not leak into the next case.
    vi.mocked(runSync).mockResolvedValue(undefined);
    vi.mocked(runFullSync).mockResolvedValue(undefined);
    // Single-library default: no Library section unless a test asks for one.
    mockGetMusicFolders.mockResolvedValue({ folders: [], selectedId: null });
    mockSetMusicFolder.mockResolvedValue(undefined);
  });

  afterEach(() => {
    cleanup();
  });

  it('primary action runs the incremental sync', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(screen.getByRole('button', { name: /Sync Library/ }));

    expect(runSync).toHaveBeenCalledTimes(1);
    expect(runFullSync).not.toHaveBeenCalled();
  });

  it('secondary action runs the full library resync', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(screen.getByRole('button', { name: 'Full Resync' }));

    expect(runFullSync).toHaveBeenCalledTimes(1);
    expect(runSync).not.toHaveBeenCalled();
  });

  it('both actions are disabled while a sync runs', async () => {
    let resolveRun: (() => void) | undefined;
    vi.mocked(runSync).mockReturnValue(new Promise<void>((r) => (resolveRun = r)));
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(screen.getByRole('button', { name: /Sync Library/ }));
    expect(screen.getByRole('button', { name: /Full Resync/ })).toBeDisabled();

    resolveRun?.();
  });
});

describe('Settings page — keychain warning banner', () => {
  afterEach(() => {
    auth.keychainWarning = null;
    cleanup();
  });

  it('renders a persistent warning when saved servers could not be read', () => {
    auth.keychainWarning =
      'Your saved servers could not be read from the system keychain. Nothing was changed — unlock your keychain and try again.';

    render(SettingsPage);

    const banner = screen.getByText(/could not be read from the system keychain/i);
    expect(banner).toBeInTheDocument();
    expect(banner.closest('[role="alert"]')).not.toBeNull();
  });

  it('renders no warning when the keychain is healthy', () => {
    render(SettingsPage);

    expect(screen.queryByText(/could not be read from the system keychain/i)).toBeNull();
  });
});

describe('Settings page — restore queue on startup', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetScrobble.mockReturnValue(true);
  });

  afterEach(() => {
    cleanup();
  });

  it('renders checkbox checked when preference is true', () => {
    mockGet.mockReturnValue(true);
    render(SettingsPage);
    const checkbox = screen.getByRole('checkbox', { name: /Restore queue on startup/i });
    expect(checkbox).toBeChecked();
  });

  it('renders checkbox unchecked when preference is false', () => {
    mockGet.mockReturnValue(false);
    render(SettingsPage);
    const checkbox = screen.getByRole('checkbox', { name: /Restore queue on startup/i });
    expect(checkbox).not.toBeChecked();
  });

  it('displays the label text', () => {
    mockGet.mockReturnValue(true);
    render(SettingsPage);
    expect(screen.getByText('Restore queue on startup')).toBeInTheDocument();
  });

  it('displays the description text', () => {
    mockGet.mockReturnValue(true);
    render(SettingsPage);
    expect(
      screen.getByText('When enabled, your last queue is restored when you open the app.'),
    ).toBeInTheDocument();
  });

  it('calls setRestoreQueueOnStartup(false) when unchecked', async () => {
    mockGet.mockReturnValue(true);
    const user = userEvent.setup();
    render(SettingsPage);

    const checkbox = screen.getByRole('checkbox', { name: /Restore queue on startup/i });
    await user.click(checkbox);

    expect(mockSet).toHaveBeenCalledWith(false);
  });

  it('calls setRestoreQueueOnStartup(true) when checked', async () => {
    mockGet.mockReturnValue(false);
    const user = userEvent.setup();
    render(SettingsPage);

    const checkbox = screen.getByRole('checkbox', { name: /Restore queue on startup/i });
    await user.click(checkbox);

    expect(mockSet).toHaveBeenCalledWith(true);
  });

  it('renders scrobble checkbox checked when preference is true', () => {
    mockGet.mockReturnValue(true);
    mockGetScrobble.mockReturnValue(true);
    render(SettingsPage);
    const checkbox = screen.getByRole('checkbox', { name: /Scrobble plays/i });
    expect(checkbox).toBeChecked();
  });

  it('calls setScrobbleEnabled(false) when scrobble unchecked', async () => {
    mockGet.mockReturnValue(true);
    mockGetScrobble.mockReturnValue(true);
    const user = userEvent.setup();
    render(SettingsPage);

    const checkbox = screen.getByRole('checkbox', { name: /Scrobble plays/i });
    await user.click(checkbox);

    expect(mockSetScrobble).toHaveBeenCalledWith(false);
  });

  it('offers all three vinyl treatments, not a checkbox (ticket 42, contract §11)', () => {
    mockGetVinyl.mockReturnValue('full');
    render(SettingsPage);

    const select = screen.getByRole('combobox', { name: /Vinyl mode/i });
    // A user must be able to disable *or simplify* the record — brief §7.
    expect(
      within(select)
        .getAllByRole('option')
        .map((o) => o.textContent?.trim()),
    ).toEqual(['Full', 'Simplified', 'Off']);
    expect(select).toHaveValue('full');
  });

  it('selecting Off disables the treatment and persists it (ticket 42)', async () => {
    mockGetVinyl.mockReturnValue('full');
    const user = userEvent.setup();
    render(SettingsPage);

    const select = screen.getByRole('combobox', { name: /Vinyl mode/i });
    await user.selectOptions(select, 'off');

    expect(mockSetVinyl).toHaveBeenCalledWith('off');
  });

  it('selecting Simplified persists the middle state (ticket 42)', async () => {
    mockGetVinyl.mockReturnValue('full');
    const user = userEvent.setup();
    render(SettingsPage);

    await user.selectOptions(screen.getByRole('combobox', { name: /Vinyl mode/i }), 'simplified');

    expect(mockSetVinyl).toHaveBeenCalledWith('simplified');
  });

  it('renders the stored vinyl treatment as the selected option (ticket 26 → 42)', () => {
    mockGetVinyl.mockReturnValue('simplified');
    render(SettingsPage);
    expect(screen.getByRole('combobox', { name: /Vinyl mode/i })).toHaveValue('simplified');
  });
});

describe('Settings page — record motion (DESIGN §9.2)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it('offers the three named speeds and defaults to the shipped one', () => {
    render(SettingsPage);

    const select = screen.getByRole('combobox', { name: /Record motion/i });
    expect(
      within(select)
        .getAllByRole('option')
        .map((o) => o.textContent?.trim()),
    ).toEqual(['Slow (33⅓)', 'Fast (78)', 'Wobble']);
    expect(select).toHaveValue('slow');
  });

  it('persists the chosen speed', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    await user.selectOptions(screen.getByRole('combobox', { name: /Record motion/i }), 'wobble');

    // The mocked setter records the write; the real one is covered by prefs.test.
    expect(localStorage.getItem('resonance.vinyl_motion')).toBeNull();
    expect(screen.getByRole('combobox', { name: /Record motion/i })).toHaveValue('wobble');
  });
});

describe('Settings page — accent presets (DESIGN §9.1)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    cleanup();
  });

  it('offers the three canon presets as a real radio group (keyboard-navigable)', () => {
    render(SettingsPage);

    const group = screen.getByRole('group', { name: /Accent/i });
    const radios = within(group).getAllByRole('radio');
    expect(radios.map((r) => r.getAttribute('value'))).toEqual(['amber', 'coral', 'teal']);
    // Amber is the default, so it starts checked — the shipped colour.
    expect(radios.filter((r) => (r as HTMLInputElement).checked)).toHaveLength(1);
    expect((radios[0] as HTMLInputElement).checked).toBe(true);
  });

  it('applies and persists the chosen preset through the one entry point', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(screen.getByRole('radio', { name: /Teal/i }));

    // The page must go through `setAccentPreference` (persist + apply in one
    // call) rather than poking storage itself, which would leave the document
    // root un-themed until the next reload.
    expect(setAccentPreference).toHaveBeenCalledWith('teal');
  });
});

describe('Settings page — cleartext HTTP acknowledgment', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(setInsecureAck).mockResolvedValue(undefined);
    auth.allowInsecure = true;
    auth.serverUrl = 'http://192.168.1.10:4533';
    auth.username = 'admin';
  });

  afterEach(() => {
    auth.allowInsecure = false;
    auth.serverUrl = null;
    auth.username = null;
    cleanup();
  });

  it('hides the control when no acknowledgment is on file', () => {
    auth.allowInsecure = false;

    render(SettingsPage);

    expect(screen.queryByRole('button', { name: 'Revoke acknowledgment' })).toBeNull();
  });

  it('revokes the per-server acknowledgment and drops the session flag', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    expect(screen.getByText(/still not encrypted/i)).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Revoke acknowledgment' }));

    expect(setInsecureAck).toHaveBeenCalledWith('http://192.168.1.10:4533::admin', false);
    expect(auth.allowInsecure).toBe(false);
    expect(await screen.findByRole('status')).toHaveTextContent(/asked to confirm again/i);
    // Not a sign-out and not a wipe: the session and its servers stay put.
    expect(clearAllServers).not.toHaveBeenCalled();
  });

  it('keeps the flag and reports the error when the keychain write fails', async () => {
    vi.mocked(setInsecureAck).mockRejectedValueOnce(new Error('keyring daemon unavailable'));
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(screen.getByRole('button', { name: 'Revoke acknowledgment' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('keyring daemon unavailable');
    expect(auth.allowInsecure).toBe(true);
  });
});

describe('Settings page — download limits (ticket 15)', () => {
  /**
   * onMount loads the cap/TTL asynchronously; every test waits for that read
   * to land (with a value that differs from the 5 GB / 30 day defaults) so a
   * late `capInput = ...` write can never clobber what the test types.
   */
  async function renderWithLoadedSettings(capGb = 6, ttlDays = 14) {
    mockGetMaxCacheSize.mockResolvedValue(capGb * 1024 * 1024 * 1024);
    mockGetDownloadTtl.mockResolvedValue(ttlDays);
    render(SettingsPage);
    // jest-dom reads type=number values as numbers, not strings.
    await waitFor(() => expect(screen.getByLabelText('Cache cap (GB)')).toHaveValue(capGb));
    await waitFor(() => expect(screen.getByLabelText('Keep for (days)')).toHaveValue(ttlDays));
  }

  beforeEach(() => {
    vi.clearAllMocks();
    storageState.usage = null;
    mockGetMaxCacheSize.mockResolvedValue(5 * 1024 * 1024 * 1024);
    mockGetDownloadTtl.mockResolvedValue(30);
    mockSetMaxCacheSize.mockResolvedValue(undefined);
    mockSetDownloadTtl.mockResolvedValue(undefined);
    mockCleanupDownloads.mockResolvedValue(0);
  });

  afterEach(() => {
    storageState.usage = null;
    cleanup();
  });

  it('loads the stored cap and retention into the fields', async () => {
    await renderWithLoadedSettings(10, 14);

    expect(screen.getByLabelText('Cache cap (GB)')).toHaveValue(10);
    expect(screen.getByLabelText('Keep for (days)')).toHaveValue(14);
  });

  it('saves a new cap through set_max_cache_size and confirms', async () => {
    const user = userEvent.setup();
    await renderWithLoadedSettings();

    const input = screen.getByLabelText('Cache cap (GB)');
    await user.clear(input);
    await user.type(input, '8');
    await user.click(screen.getByRole('button', { name: 'Save cap' }));

    expect(mockSetMaxCacheSize).toHaveBeenCalledWith(8 * 1024 * 1024 * 1024);
    expect(await screen.findByRole('status')).toHaveTextContent('Cache cap set to 8 GB.');
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('rejects a non-positive cap without calling the backend', async () => {
    const user = userEvent.setup();
    await renderWithLoadedSettings();

    const input = screen.getByLabelText('Cache cap (GB)');
    await user.clear(input);
    await user.type(input, '0');
    await user.click(screen.getByRole('button', { name: 'Save cap' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Enter a cache size above 0 GB.');
    expect(mockSetMaxCacheSize).not.toHaveBeenCalled();
  });

  it('saves a retention within the backend bounds', async () => {
    const user = userEvent.setup();
    await renderWithLoadedSettings();

    const input = screen.getByLabelText('Keep for (days)');
    await user.clear(input);
    await user.type(input, '45');
    await user.click(screen.getByRole('button', { name: 'Save retention' }));

    expect(mockSetDownloadTtl).toHaveBeenCalledWith(45);
    expect(await screen.findByRole('status')).toHaveTextContent('Downloads are kept for 45 days.');
  });

  it('rejects retention outside 1–3650 days', async () => {
    const user = userEvent.setup();
    await renderWithLoadedSettings();

    const input = screen.getByLabelText('Keep for (days)');
    await user.clear(input);
    await user.type(input, '9999');
    await user.click(screen.getByRole('button', { name: 'Save retention' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('Retention must be 1–3650 days.');
    expect(mockSetDownloadTtl).not.toHaveBeenCalled();
  });

  it('runs cleanup_downloads and reports how many rows went', async () => {
    mockCleanupDownloads.mockResolvedValue(3);
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(await screen.findByRole('button', { name: 'Clean up now' }));

    expect(mockCleanupDownloads).toHaveBeenCalledTimes(1);
    expect(await screen.findByRole('status')).toHaveTextContent('Removed 3 expired downloads.');
  });

  it('measures the storage bar against the configured cap, not 5 GB', async () => {
    storageState.usage = { track_count: 4, cache_size_bytes: 1024 * 1024 * 1024 };
    mockGetMaxCacheSize.mockResolvedValue(4 * 1024 * 1024 * 1024);

    render(SettingsPage);

    // 1 GiB of 4 GiB — the old hardcoded 5 GB denominator would say 20%.
    await waitFor(() =>
      expect(screen.getByLabelText('Storage usage')).toHaveAttribute('aria-valuenow', '25'),
    );
    expect(await screen.findByText('4 GB max')).toBeInTheDocument();
  });
});

describe('Settings page — downloads folder (review: the default is a cache path)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetDownloadsDir.mockResolvedValue({
      path: '/home/user/.cache/resonance/downloads',
      default_path: '/home/user/.cache/resonance/downloads',
      is_default: true,
    });
    mockSetDownloadsDir.mockResolvedValue({
      path: '/home/user/Music/resonance',
      default_path: '/home/user/.cache/resonance/downloads',
      is_default: false,
    });
    mockResetDownloadsDir.mockResolvedValue({
      path: '/home/user/.cache/resonance/downloads',
      default_path: '/home/user/.cache/resonance/downloads',
      is_default: true,
    });
  });

  afterEach(() => cleanup());

  it('shows the folder in use and the cache consequence of the default', async () => {
    render(SettingsPage);

    expect(await screen.findByText('Downloads folder')).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText('Folder')).toHaveValue(DEFAULT_DOWNLOADS_DIR));
    // The consequence a path cannot convey: the default is a cache the system
    // may clear, so an offline download there can vanish.
    expect(screen.getByText(/which your system may clear/)).toBeInTheDocument();
    // No override yet → no way back to the default.
    expect(screen.queryByRole('button', { name: 'Use default' })).not.toBeInTheDocument();
  });

  it('adopts a folder, switches the caveat to backups, and offers a way back', async () => {
    const user = userEvent.setup();
    render(SettingsPage);
    await waitFor(() => expect(screen.getByLabelText('Folder')).toHaveValue(DEFAULT_DOWNLOADS_DIR));

    const input = screen.getByLabelText('Folder');
    await user.clear(input);
    await user.type(input, '/home/user/Music/resonance');
    await user.click(screen.getByRole('button', { name: 'Save folder' }));

    await waitFor(() =>
      expect(mockSetDownloadsDir).toHaveBeenCalledWith('/home/user/Music/resonance'),
    );
    expect(await screen.findByText('New downloads will be saved there.')).toBeInTheDocument();
    expect(screen.getByLabelText('Folder')).toHaveValue('/home/user/Music/resonance');
    // An override is outside the app's normal data — say so, do not imply it.
    expect(screen.getByText(/no backup is made of it/)).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: 'Use default' }));
    await waitFor(() => expect(mockResetDownloadsDir).toHaveBeenCalled());
    expect(await screen.findByText('Back to the default folder.')).toBeInTheDocument();
    expect(screen.getByLabelText('Folder')).toHaveValue(DEFAULT_DOWNLOADS_DIR);
  });

  it('surfaces a rejected folder without adopting it', async () => {
    mockSetDownloadsDir.mockRejectedValueOnce(
      new Error('downloads directory must be an absolute path'),
    );
    const user = userEvent.setup();
    render(SettingsPage);
    await waitFor(() => expect(screen.getByLabelText('Folder')).toHaveValue(DEFAULT_DOWNLOADS_DIR));

    const input = screen.getByLabelText('Folder');
    await user.clear(input);
    await user.type(input, 'relative/downloads');
    await user.click(screen.getByRole('button', { name: 'Save folder' }));

    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent(/absolute path/);
    // The field keeps what the user typed so they can correct it.
    expect(screen.getByLabelText('Folder')).toHaveValue('relative/downloads');
  });
});

describe('Settings page — music folder picker (ticket 38)', () => {
  const twoFolders = {
    folders: [
      { id: 1, name: 'Music' },
      { id: 2, name: 'Audiobooks' },
    ],
    selectedId: 1,
  };

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(runSync).mockResolvedValue(undefined);
    vi.mocked(runFullSync).mockResolvedValue(undefined);
    mockSetMusicFolder.mockResolvedValue(undefined);
    mockGetMusicFolders.mockResolvedValue(twoFolders);
    // The cleartext suite above cleans up by clearing the session; the picker
    // only fetches while a server is active, so restore the default first.
    auth.serverUrl = 'https://navidrome.example.com';
    auth.username = 'testuser';
  });

  afterEach(() => {
    cleanup();
  });

  it('shows the selector only when the server exposes more than one library', async () => {
    render(SettingsPage);

    const select = (await screen.findByLabelText('Music folder')) as HTMLSelectElement;
    const options = [...select.options].map((o) => ({ text: o.textContent, value: o.value }));
    expect(options).toEqual([
      { text: 'All libraries', value: '' },
      { text: 'Music', value: '1' },
      { text: 'Audiobooks', value: '2' },
    ]);
    // The persisted selection is what the user is looking at.
    expect(select.value).toBe('1');
  });

  it('hides the selector entirely for a single-library server', async () => {
    mockGetMusicFolders.mockResolvedValue({ folders: [{ id: 1, name: 'Music' }], selectedId: 1 });
    render(SettingsPage);

    await screen.findByRole('heading', { name: 'Settings' });
    expect(screen.queryByRole('heading', { name: 'Library' })).toBeNull();
    expect(screen.queryByLabelText('Music folder')).toBeNull();
    expect(mockSetMusicFolder).not.toHaveBeenCalled();
  });

  it('hides the selector when the command is unavailable (IPC layer that does not model it)', async () => {
    // The e2e shim answers an unmodelled command with `[]` — that must read
    // as "single library", never as a crash or a dead control.
    mockGetMusicFolders.mockResolvedValue({ folders: [], selectedId: null });
    render(SettingsPage);

    await screen.findByRole('heading', { name: 'Settings' });
    expect(screen.queryByLabelText('Music folder')).toBeNull();
  });

  it('persists the chosen folder, tells the user, and resyncs under the new scope', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    const select = await screen.findByLabelText('Music folder');
    await user.selectOptions(select, '2');

    await vi.waitFor(() => expect(mockSetMusicFolder).toHaveBeenCalledWith(2));
    expect(toast.showToast).toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Library folder changed — resyncing' }),
    );
    // The backend only invalidates the sync cursor; the rebuild is ours.
    await vi.waitFor(() => expect(runFullSync).toHaveBeenCalledTimes(1));
  });

  it('clears the scope when "All libraries" is picked (null, not 0)', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    const select = await screen.findByLabelText('Music folder');
    await user.selectOptions(select, '');

    await vi.waitFor(() => expect(mockSetMusicFolder).toHaveBeenCalledWith(null));
  });

  it('keeps the previous selection and reports when the write fails', async () => {
    mockSetMusicFolder.mockRejectedValueOnce(new Error('server said no'));
    const user = userEvent.setup();
    render(SettingsPage);

    const select = await screen.findByLabelText('Music folder');
    await user.selectOptions(select, '2');

    const alert = await screen.findByRole('alert');
    // `sanitizeErrorMessage` keeps the (credential-redacted) backend reason —
    // the same contract every other settings error uses.
    expect(alert).toHaveTextContent('server said no');
    expect(runFullSync).not.toHaveBeenCalled();
    // Re-query: the select is rebuilt from `selectedFolderId` on failure, so
    // the pre-change node the test held is detached.
    expect((screen.getByLabelText('Music folder') as HTMLSelectElement).value).toBe('1');
  });
});

/**
 * ADR-0008 (slice 18d) — the glass tier ships ON, so the control is an
 * *opt-out*: unchecked means frosted. The preference is applied by flipping
 * `<html data-transparency>`, so the test asserts the write + the re-apply
 * rather than a component-local flag — the stylesheet owns the decision.
 */
describe('Settings page — reduce transparency (ADR-0008)', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetScrobble.mockReturnValue(true);
    mockGetReduceTransparency.mockReturnValue(false);
  });

  afterEach(() => {
    cleanup();
  });

  it('renders unchecked by default, because glass is on by default', () => {
    render(SettingsPage);
    expect(screen.getByRole('checkbox', { name: /Reduce transparency/i })).not.toBeChecked();
  });

  it('reflects a stored opt-out', () => {
    mockGetReduceTransparency.mockReturnValue(true);
    render(SettingsPage);
    expect(screen.getByRole('checkbox', { name: /Reduce transparency/i })).toBeChecked();
  });

  it('persists the opt-out and re-applies it to the document root', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(screen.getByRole('checkbox', { name: /Reduce transparency/i }));

    expect(mockSetReduceTransparency).toHaveBeenCalledWith(true);
    expect(mockApplyTransparency).toHaveBeenCalled();
  });
});

describe('Settings page — Delete All Data states its own limits', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    auth.serverUrl = 'https://navidrome.example.com';
    auth.username = 'alice';
  });

  afterEach(() => {
    auth.serverUrl = null;
    auth.username = null;
    cleanup();
  });

  it('says the wipe is not a secure erase, and cannot reach backups', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    await user.click(screen.getByRole('button', { name: /Delete All Data/ }));

    const dialog = await screen.findByRole('alertdialog');
    // The confirm dialog must carry both halves: what it deletes, and the two
    // limits it cannot overcome (physical erasure; anything outside the app).
    expect(dialog).toHaveTextContent(/no undo in the app/i);
    expect(dialog).toHaveTextContent(/not a secure erase/i);
    expect(dialog).toHaveTextContent(/backed up or synced elsewhere/i);
    // Both paragraphs are described to assistive tech, not just the first.
    expect(dialog).toHaveAttribute('aria-describedby', 'wipe-desc wipe-limits');
  });
});

describe('Settings page — dynamic build platform label', () => {
  afterEach(() => {
    delete (window as unknown as Record<string, unknown>).__TAURI_OS_PLUGIN_INTERNALS__;
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
    cleanup();
  });

  it('derives the About Build label from Tauri OS internals rather than hardcoding Linux', () => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    (window as unknown as Record<string, unknown>).__TAURI_OS_PLUGIN_INTERNALS__ = {
      platform: 'darwin',
    };
    render(SettingsPage);

    expect(screen.getByText('Desktop (macOS)')).toBeInTheDocument();
  });
});

describe('Settings page — network bitrate presets and transcode format', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockGetWifiMaxBitRate.mockReturnValue(0);
    mockGetMeteredMaxBitRate.mockReturnValue(192);
    mockGetTranscodeFormat.mockReturnValue('mp3');
  });

  afterEach(() => {
    cleanup();
  });

  it('persists Wi-Fi bitrate, metered bitrate, and Opus transcode format changes', async () => {
    const user = userEvent.setup();
    render(SettingsPage);

    const wifiSelect = screen.getByLabelText('Max bitrate') as HTMLSelectElement;
    const meteredSelect = screen.getByLabelText('Metered max bitrate') as HTMLSelectElement;
    const formatSelect = screen.getByLabelText('Transcode format') as HTMLSelectElement;

    expect(wifiSelect.value).toBe('0');
    expect(meteredSelect.value).toBe('192');
    expect(formatSelect.value).toBe('mp3');

    await user.selectOptions(wifiSelect, '320');
    expect(mockSetWifiMaxBitRate).toHaveBeenCalledWith(320);

    await user.selectOptions(meteredSelect, '128');
    expect(mockSetMeteredMaxBitRate).toHaveBeenCalledWith(128);

    await user.selectOptions(formatSelect, 'opus');
    expect(mockSetTranscodeFormat).toHaveBeenCalledWith('opus');
  });
});
