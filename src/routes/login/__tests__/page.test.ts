// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

// --- Mocks (vi.hoisted ensures these exist before vi.mock factories run) ---

const {
  mockGenerateSalt,
  mockSaveCredentials,
  mockUpdateAuth,
  mockLoadCredentials,
  mockClearCredentials,
  mockPingServer,
  mockGoto,
  mockShowToast,
  mockInvoke,
  mockHasInsecureAck,
} = vi.hoisted(() => ({
  mockGenerateSalt: vi.fn(() => 'testsalt'),
  mockSaveCredentials: vi.fn(),
  mockUpdateAuth: vi.fn(),
  mockLoadCredentials: vi.fn(),
  mockClearCredentials: vi.fn(),
  mockPingServer: vi.fn().mockResolvedValue(true),
  mockGoto: vi.fn(),
  mockShowToast: vi.fn(),
  // Token derivation now crosses the real IPC seam: derive_subsonic_token.
  mockInvoke: vi.fn(),
  // Per-server cleartext acknowledgement read from the keychain; false unless
  // a test seeds one, which is what a fresh install looks like.
  mockHasInsecureAck: vi.fn(() => false),
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: mockInvoke,
}));

vi.mock('$lib/services/auth', () => ({
  generateSalt: mockGenerateSalt,
  saveCredentials: mockSaveCredentials,
  updateAuth: mockUpdateAuth,
  loadCredentials: mockLoadCredentials,
  clearCredentials: mockClearCredentials,
  hasInsecureAck: mockHasInsecureAck,
  // Real scheme classification (URL parser, not a string prefix) — the login
  // gate's HTTP/HTTPS decision is exactly what these tests exercise.
  isHttpUrl: (url: string) => {
    try {
      return new URL(url).protocol === 'http:';
    } catch {
      return false;
    }
  },
}));

vi.mock('$lib/services/subsonic', () => ({
  pingServer: mockPingServer,
}));

const { mockGetRequireHttps } = vi.hoisted(() => ({
  // Production default: ON (public http:// is refused unless switched off).
  mockGetRequireHttps: vi.fn(() => true),
}));

vi.mock('$lib/services/prefs', () => ({
  getRequireHttps: mockGetRequireHttps,
}));

vi.mock('$app/navigation', () => ({
  goto: mockGoto,
}));

vi.mock('$lib/stores/toast.svelte', () => ({
  toast: {
    showToast: mockShowToast,
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: null as string | null,
    username: null as string | null,
    token: null as string | null,
    salt: null as string | null,
    allowInsecure: false as boolean,
    get isAuthenticated() {
      return false;
    },
    isInitialized: true,
    logout: vi.fn(),
  },
}));

import { auth } from '$lib/stores/auth.svelte';
import LoginPage from '../+page.svelte';

describe('Login page', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    // Restore mock implementations cleared by clearAllMocks
    mockGenerateSalt.mockReturnValue('testsalt');
    mockInvoke.mockResolvedValue({ token: 'testtoken', salt: 'testsalt' });
    mockPingServer.mockResolvedValue(true);
    mockLoadCredentials.mockResolvedValue(null);
    mockSaveCredentials.mockResolvedValue(undefined);
    mockUpdateAuth.mockResolvedValue(undefined);
    mockGoto.mockResolvedValue(undefined);
    mockGetRequireHttps.mockReturnValue(true);
    mockHasInsecureAck.mockResolvedValue(false);
    // Reset auth store state
    auth.serverUrl = null;
    auth.username = null;
    auth.token = null;
    auth.salt = null;
    auth.allowInsecure = false;
  });

  afterEach(() => {
    cleanup();
  });

  it('says it is an unsigned beta and points at the checksum (item 4)', () => {
    render(LoginPage);

    expect(screen.getByText(/unsigned builds/)).toBeInTheDocument();
    expect(screen.getByText('SHA256SUMS.txt')).toBeInTheDocument();
  });

  it('renders server URL, username, password inputs and Connect button', () => {
    render(LoginPage);

    expect(screen.getByLabelText('Server URL')).toBeInTheDocument();
    expect(screen.getByLabelText('Username')).toBeInTheDocument();
    expect(screen.getByLabelText('Password')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Connect' })).toBeInTheDocument();
  });

  it('shows validation error and does not call pingServer when submitting empty fields', async () => {
    render(LoginPage);

    // fireEvent.submit bypasses native required attribute constraint validation
    const form = document.querySelector('form')!;
    await fireEvent.submit(form);

    expect(screen.getByText('Please fill in all fields.')).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
  });

  it('calls auth flow with correct arguments on valid HTTPS login', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(mockGenerateSalt).toHaveBeenCalledOnce();
    // Hashing happens in Rust now: the plaintext password only ever crosses
    // the IPC boundary into derive_subsonic_token, never through JS hashing.
    expect(mockInvoke).toHaveBeenCalledWith('derive_subsonic_token', {
      password: 'secret',
      salt: 'testsalt',
    });
    expect(mockPingServer).toHaveBeenCalledWith(
      'https://music.example.com',
      'admin',
      'testtoken',
      'testsalt',
    );
    expect(mockSaveCredentials).toHaveBeenCalledWith(
      'https://music.example.com',
      'admin',
      'testtoken',
      'testsalt',
      false,
    );
    expect(auth.serverUrl).toBe('https://music.example.com');
    expect(auth.username).toBe('admin');
    expect(auth.token).toBe('testtoken');
    expect(auth.salt).toBe('testsalt');
    expect(mockUpdateAuth).toHaveBeenCalledWith(
      'https://music.example.com',
      'admin',
      'testtoken',
      'testsalt',
    );
    expect(mockGoto).toHaveBeenCalledWith('/');
    expect(mockShowToast).toHaveBeenCalledWith({
      type: 'success',
      title: 'Login successful',
      message: 'Welcome back!',
    });
  });

  it('trims keyboard-whitespace from URL and username but never from the password', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    // Mobile autocomplete leaves a trailing space; "admin " is a different
    // Subsonic user than "admin" (error 40, seen on first device login).
    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com ');
    await user.type(screen.getByLabelText('Username'), ' admin ');
    await user.type(screen.getByLabelText('Password'), 'secret ');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(mockPingServer).toHaveBeenCalledWith(
      'https://music.example.com',
      'admin',
      'testtoken',
      'testsalt',
    );
    // Password asymmetry is deliberate: spaces may be part of it.
    expect(mockInvoke).toHaveBeenCalledWith('derive_subsonic_token', {
      password: 'secret ',
      salt: 'testsalt',
    });
    expect(auth.username).toBe('admin');
    expect((screen.getByLabelText('Username') as HTMLInputElement).value).toBe('admin');
  });

  it('shows keychain warning when saveCredentials fails but still logs in', async () => {
    mockSaveCredentials.mockRejectedValueOnce(new Error('keyring locked'));
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(await screen.findByText(/Secure keychain unavailable/i)).toBeInTheDocument();
    expect(mockGoto).toHaveBeenCalledWith('/');
    expect(auth.token).toBe('testtoken');
  });

  it('shows a persistent warning when saved servers could not be read, without leaking credentials', async () => {
    // Typed keychain read failure: the save was refused to protect existing servers.
    mockSaveCredentials.mockRejectedValueOnce(
      Object.assign(new Error('static safe message'), { name: 'KeychainError', failure: 'read' }),
    );
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'zoe');
    await user.type(screen.getByLabelText('Password'), 'fake-password-0123');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    const banner = await screen.findByText(/could not be read from your system keychain/i);

    // Conveys both facts: the list could not be read, and saving was blocked
    // because saving now could lose them.
    expect(banner.textContent).toMatch(/saving was blocked/i);
    expect(banner.textContent).toMatch(/overwrite/i);
    // Actionable: tells the user what to fix.
    expect(banner.textContent).toMatch(/keychain/i);
    expect(banner.textContent).toMatch(/log in again/i);

    // No credential material in the warning.
    expect(banner.textContent).not.toContain('fake-password-0123');
    expect(banner.textContent).not.toContain('testtoken');
    expect(banner.textContent).not.toContain('testsalt');
    expect(banner.textContent).not.toContain('https://music.example.com');
    expect(banner.textContent).not.toMatch(/https?:\/\//);

    // Persistent toast (timeout 0 = no auto-dismiss flash) + session still works.
    expect(mockShowToast).toHaveBeenCalledWith(
      expect.objectContaining({ type: 'warning', timeout: 0 }),
    );
    expect(mockGoto).toHaveBeenCalledWith('/');
    expect(auth.token).toBe('testtoken');
  });

  it('blocks public HTTP when Require HTTPS pref is on (the default)', async () => {
    // Require HTTPS is ON unless the user explicitly turned it off, and a
    // public host over plain HTTP is exactly what it exists to refuse.
    mockGetRequireHttps.mockReturnValue(true);
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(screen.getByText(/HTTPS is required by your security settings/i)).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
    expect(mockHasInsecureAck).not.toHaveBeenCalled();
  });

  it('Require HTTPS does not block loopback/LAN — those take the warning path instead', async () => {
    mockGetRequireHttps.mockReturnValue(true);
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    // Not refused: the cleartext warning is shown instead.
    expect(
      screen.queryByText(/HTTPS is required by your security settings/i),
    ).not.toBeInTheDocument();
    expect(screen.getByText('Insecure Connection Warning')).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
  });

  it('shows URL validation error for invalid URL and does not call pingServer', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    // Fill username and password (satisfies required), type invalid URL
    await user.type(screen.getByLabelText('Server URL'), 'not-a-url');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');

    // fireEvent.submit bypasses native URL type constraint validation
    const form = document.querySelector('form')!;
    await fireEvent.submit(form);

    expect(screen.getByText(/Invalid URL format/)).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
  });

  it('shows HTTP warning for http:// URL; Go Back returns to form without calling pingServer', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    // Warning appears, form is hidden
    expect(screen.getByText('Insecure Connection Warning')).toBeInTheDocument();
    expect(screen.queryByLabelText('Server URL')).not.toBeInTheDocument();

    // Go Back restores the form
    await user.click(screen.getByRole('button', { name: 'Go Back' }));
    expect(screen.queryByText('Insecure Connection Warning')).not.toBeInTheDocument();
    expect(screen.getByLabelText('Server URL')).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
  });

  it('HTTP Connect Anyway proceeds through the successful auth flow', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    // Warning appears, click Connect Anyway
    expect(screen.getByText('Insecure Connection Warning')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Connect Anyway' }));

    // Auth flow runs
    expect(mockPingServer).toHaveBeenCalledWith(
      'http://localhost:8080',
      'admin',
      'testtoken',
      'testsalt',
    );
    expect(mockGoto).toHaveBeenCalledWith('/');
    expect(mockShowToast).toHaveBeenCalledWith({
      type: 'success',
      title: 'Login successful',
      message: 'Welcome back!',
    });
  });

  it('HTTPS needs no acknowledgement: no HTTP warning, allowInsecure saved false', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    // Login completes without any HTTP confirmation step.
    await vi.waitFor(() => {
      expect(mockGoto).toHaveBeenCalledWith('/');
      expect(mockSaveCredentials).toHaveBeenCalledWith(
        'https://music.example.com',
        'admin',
        'testtoken',
        'testsalt',
        false,
      );
    });
    expect(screen.queryByText('Insecure Connection Warning')).not.toBeInTheDocument();
    expect(auth.allowInsecure).toBe(false);
  });

  it('a capitalised HTTP scheme is still cleartext: acknowledgement required', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    // `HTTP://` — the scheme is uppercase, so a raw `startsWith('http://')`
    // check would have classified this as "not HTTP" and skipped the gate.
    await user.type(screen.getByLabelText('Server URL'), 'HTTP://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(screen.getByText('Insecure Connection Warning')).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
    expect(mockSaveCredentials).not.toHaveBeenCalled();
  });

  it('Require HTTPS blocks a capitalised http:// URL as well', async () => {
    mockGetRequireHttps.mockReturnValue(true);
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'HTTP://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(screen.getByText(/HTTPS is required by your security settings/i)).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
  });

  it('records the HTTP acknowledgement: saved per server and surfaced on the auth store', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));
    await user.click(screen.getByRole('button', { name: 'Connect Anyway' }));

    expect(mockSaveCredentials).toHaveBeenCalledWith(
      'http://localhost:8080',
      'admin',
      'testtoken',
      'testsalt',
      true,
    );
    // The shell's indicator reads this to render the persistent HTTP warning.
    expect(auth.allowInsecure).toBe(true);
  });

  it('keeps typed input after a failed attempt, drops the ack, and re-gates the retry', async () => {
    mockPingServer.mockRejectedValueOnce(new Error('Connection failed'));
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));
    await user.click(screen.getByRole('button', { name: 'Connect Anyway' }));

    expect(await screen.findByText(/Connection refused/i)).toBeInTheDocument();
    // Input survives the failure — nothing to retype.
    expect(screen.getByLabelText('Server URL')).toHaveValue('http://localhost:8080');
    expect(screen.getByLabelText('Username')).toHaveValue('admin');
    expect(screen.getByLabelText('Password')).toHaveValue('secret');
    // The acknowledgement belongs to the failed attempt only.
    expect(auth.allowInsecure).toBe(false);

    // Retrying goes through the HTTP warning again — no ungated network call.
    await user.click(screen.getByRole('button', { name: 'Connect' }));
    expect(screen.getByText('Insecure Connection Warning')).toBeInTheDocument();
    expect(mockPingServer).toHaveBeenCalledTimes(1);
    expect(mockSaveCredentials).not.toHaveBeenCalled();
  });

  it('never renders or logs credential material when a step fails', async () => {
    const consoleCalls: unknown[][] = [];
    const spied = (['warn', 'error', 'log', 'info'] as const).map((method) =>
      vi.spyOn(console, method).mockImplementation((...args: unknown[]) => {
        consoleCalls.push(args);
      }),
    );
    // A failing step whose raw error text is stuffed with credential material:
    // whatever reaches the DOM, a toast, or the console must be redacted.
    mockSaveCredentials.mockRejectedValueOnce(
      new Error('keychain write failed for password=hunter2 t=abc123token'),
    );
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'hunter2');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(await screen.findByText(/Secure keychain unavailable/i)).toBeInTheDocument();

    const rendered = document.body.textContent ?? '';
    expect(rendered).not.toContain('hunter2'); // typed password
    expect(rendered).not.toContain('abc123token'); // token material in the error
    expect(rendered).not.toContain('testtoken'); // derived token

    // The storage failure IS logged — with the secrets stripped.
    expect(consoleCalls.length).toBeGreaterThan(0);
    for (const call of mockShowToast.mock.calls) {
      const text = JSON.stringify(call);
      expect(text).not.toContain('hunter2');
      expect(text).not.toContain('abc123token');
      expect(text).not.toContain('testtoken');
    }
    for (const call of consoleCalls) {
      const text = JSON.stringify(call);
      expect(text).not.toContain('hunter2');
      expect(text).not.toContain('abc123token');
      expect(text).not.toContain('testtoken');
    }

    for (const spy of spied) spy.mockRestore();
  });

  it('re-auth prompt fires when the server rejects the credentials (Subsonic 40)', async () => {
    // The Rust ping path tags codes 40/41 as AppError::Authentication, which
    // serializes over IPC as { type: 'Authentication', message }; pingServer
    // carries that object as the thrown Error's cause.
    mockPingServer.mockRejectedValueOnce(
      new Error('Wrong username or password.', {
        cause: { type: 'Authentication', message: 'Wrong username or password.' },
      }),
    );
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'wrong-password');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(await screen.findByText('Invalid credentials.')).toBeInTheDocument();
    expect(mockShowToast).toHaveBeenCalledWith({
      type: 'error',
      title: 'Invalid credentials',
      message: 'Please check your username and password',
    });
    expect(mockGoto).not.toHaveBeenCalled();
  });

  it('a non-credential rejection (kind Network) is not mislabelled as re-auth', async () => {
    mockPingServer.mockRejectedValueOnce(
      new Error('The requested data was not found.', {
        cause: { type: 'Network', message: 'The requested data was not found.' },
      }),
    );
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('The requested data was not found.');
    expect(mockShowToast).toHaveBeenCalledWith(expect.objectContaining({ title: 'Login failed' }));
    expect(mockShowToast).not.toHaveBeenCalledWith(
      expect.objectContaining({ title: 'Invalid credentials' }),
    );
    expect(mockGoto).not.toHaveBeenCalled();
  });

  it('clears the typed password from state after login and never stores it', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'https://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'hunter2');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    await vi.waitFor(() => {
      expect(mockGoto).toHaveBeenCalledWith('/');
    });
    // Password state is wiped the moment auth succeeds:
    expect(screen.getByLabelText('Password')).toHaveValue('');

    // Every persistence/transport hop carries token+salt, never the password.
    // (derive_subsonic_token is the one deliberate exception: the plaintext
    // must cross IPC exactly once to be hashed inside Rust.)
    const hops = [
      ...mockPingServer.mock.calls,
      ...mockSaveCredentials.mock.calls,
      ...mockUpdateAuth.mock.calls,
    ];
    expect(hops.length).toBeGreaterThan(0);
    for (const hop of hops) {
      expect(JSON.stringify(hop)).not.toContain('hunter2');
    }
    expect(mockInvoke).toHaveBeenCalledWith('derive_subsonic_token', {
      password: 'hunter2',
      salt: 'testsalt',
    });
  });

  it('a remembered acknowledgement skips the warning and proceeds straight to login', async () => {
    // The keychain already holds this server's cleartext acknowledgement
    // (granted on an earlier login, surviving a restart).
    mockHasInsecureAck.mockResolvedValue(true);
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(screen.queryByText('Insecure Connection Warning')).not.toBeInTheDocument();
    expect(mockHasInsecureAck).toHaveBeenCalledWith('http://localhost:8080', 'admin');
    await vi.waitFor(() => {
      expect(mockPingServer).toHaveBeenCalledWith(
        'http://localhost:8080',
        'admin',
        'testtoken',
        'testsalt',
      );
    });
    // The acknowledgement travels with the credentials, so the shell's
    // indicator keeps showing for this session.
    expect(mockSaveCredentials).toHaveBeenCalledWith(
      'http://localhost:8080',
      'admin',
      'testtoken',
      'testsalt',
      true,
    );
    expect(auth.allowInsecure).toBe(true);
  });

  it('an unacknowledged loopback host still shows the warning (fail closed)', async () => {
    mockHasInsecureAck.mockResolvedValue(false);
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://127.0.0.1:4533');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(screen.getByText('Insecure Connection Warning')).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
  });

  it('public HTTP with Require HTTPS off demands the typed hostname, every attempt', async () => {
    mockGetRequireHttps.mockReturnValue(false);
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://music.example.com');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    expect(screen.getByText('Public HTTP Server')).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();

    // A remembered acknowledgement does NOT skip this one — the risk here is
    // the public internet, so the host has to be typed.
    mockHasInsecureAck.mockResolvedValue(true);

    // Wrong hostname → refused, no network call.
    await user.type(screen.getByLabelText('Hostname'), 'wrong.example.net');
    await user.click(screen.getByRole('button', { name: 'Connect Over HTTP' }));
    expect(await screen.findByText(/Type the server hostname exactly/i)).toBeInTheDocument();
    expect(mockPingServer).not.toHaveBeenCalled();
    expect(screen.getByText('Public HTTP Server')).toBeInTheDocument();

    // Right hostname → the acknowledgement is recorded and login runs.
    await user.clear(screen.getByLabelText('Hostname'));
    await user.type(screen.getByLabelText('Hostname'), 'music.example.com');
    await user.click(screen.getByRole('button', { name: 'Connect Over HTTP' }));

    await vi.waitFor(() => {
      expect(mockPingServer).toHaveBeenCalledWith(
        'http://music.example.com',
        'admin',
        'testtoken',
        'testsalt',
      );
    });
    expect(mockSaveCredentials).toHaveBeenCalledWith(
      'http://music.example.com',
      'admin',
      'testtoken',
      'testsalt',
      true,
    );
    expect(auth.allowInsecure).toBe(true);
    // The typed confirmation is per attempt: it never persists an ack that a
    // later login could consult — there is no keychain read on this path.
    expect(mockHasInsecureAck).not.toHaveBeenCalled();
  });

  it('the cleartext CTAs use the design-system button classes, not inline token fills', async () => {
    const user = userEvent.setup();
    render(LoginPage);

    await user.type(screen.getByLabelText('Server URL'), 'http://localhost:8080');
    await user.type(screen.getByLabelText('Username'), 'admin');
    await user.type(screen.getByLabelText('Password'), 'secret');
    await user.click(screen.getByRole('button', { name: 'Connect' }));

    const connectAnyway = screen.getByRole('button', { name: 'Connect Anyway' });
    expect(connectAnyway.className).toContain('btn');
    expect(connectAnyway.className).toContain('btn-warning');
    expect(connectAnyway.getAttribute('style') ?? '').not.toMatch(/yellow-600/);
  });
});
