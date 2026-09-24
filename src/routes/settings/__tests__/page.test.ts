// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup } from '@testing-library/svelte';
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
    refreshServers: vi.fn().mockResolvedValue(undefined),
    switchTo: vi.fn().mockResolvedValue(true),
    removeServer: vi.fn().mockResolvedValue(undefined),
  },
}));

vi.mock('$app/navigation', () => ({
  goto: vi.fn(),
}));

vi.mock('$lib/services/sync', () => ({
  runSync: vi.fn(),
}));

vi.mock('$lib/stores/downloads.svelte', () => ({
  downloads: {
    storageUsage: null,
    refreshStorageUsage: vi.fn(),
    clearCache: vi.fn(),
  },
}));

vi.mock('$lib/services/download', () => ({
  wipeAllData: vi.fn().mockResolvedValue(undefined),
}));

vi.mock('$lib/services/auth', () => ({
  clearAllServers: vi.fn().mockResolvedValue(undefined),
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
const mockGetRequireHttps = vi.fn(() => false);
const mockSetRequireHttps = vi.fn();

vi.mock('$lib/services/prefs', () => ({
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
  VALID_BITRATES: [0, 128, 192, 256, 320],
  VALID_CROSSFADE_SECONDS: [0, 2, 5, 10],
  VALID_REPLAYGAIN_MODES: ['off', 'track', 'album'],
  migrateLegacyKeys: vi.fn(),
}));

import SettingsPage from '../+page.svelte';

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
});
