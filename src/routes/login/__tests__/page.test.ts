// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, screen, cleanup, fireEvent } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';

// --- Mocks (vi.hoisted ensures these exist before vi.mock factories run) ---

const {
  mockGenerateSalt,
  mockGenerateToken,
  mockSaveCredentials,
  mockUpdateAuth,
  mockLoadCredentials,
  mockClearCredentials,
  mockPingServer,
  mockGoto,
  mockToastSuccess,
  mockToastError,
  mockToastInfo,
} = vi.hoisted(() => ({
  mockGenerateSalt: vi.fn(() => 'testsalt'),
  mockGenerateToken: vi.fn(() => 'testtoken'),
  mockSaveCredentials: vi.fn(),
  mockUpdateAuth: vi.fn(),
  mockLoadCredentials: vi.fn(),
  mockClearCredentials: vi.fn(),
  mockPingServer: vi.fn().mockResolvedValue(true),
  mockGoto: vi.fn(),
  mockToastSuccess: vi.fn(),
  mockToastError: vi.fn(),
  mockToastInfo: vi.fn(),
}));

vi.mock('$lib/services/auth', () => ({
  generateSalt: mockGenerateSalt,
  generateToken: mockGenerateToken,
  saveCredentials: mockSaveCredentials,
  updateAuth: mockUpdateAuth,
  loadCredentials: mockLoadCredentials,
  clearCredentials: mockClearCredentials,
}));

vi.mock('$lib/services/subsonic', () => ({
  pingServer: mockPingServer,
}));

vi.mock('$app/navigation', () => ({
  goto: mockGoto,
}));

vi.mock('$lib/stores/toast.svelte', () => ({
  toast: {
    success: mockToastSuccess,
    error: mockToastError,
    info: mockToastInfo,
  },
}));

vi.mock('$lib/stores/auth.svelte', () => ({
  auth: {
    serverUrl: null as string | null,
    username: null as string | null,
    token: null as string | null,
    salt: null as string | null,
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
    mockGenerateToken.mockReturnValue('testtoken');
    mockPingServer.mockResolvedValue(true);
    mockLoadCredentials.mockResolvedValue(null);
    mockSaveCredentials.mockResolvedValue(undefined);
    mockUpdateAuth.mockResolvedValue(undefined);
    mockGoto.mockResolvedValue(undefined);
    // Reset auth store state
    auth.serverUrl = null;
    auth.username = null;
    auth.token = null;
    auth.salt = null;
  });

  afterEach(() => {
    cleanup();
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
    expect(mockGenerateToken).toHaveBeenCalledWith('secret', 'testsalt');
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
    expect(mockToastSuccess).toHaveBeenCalledWith('Login successful', 'Welcome back!');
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
    expect(mockToastSuccess).toHaveBeenCalledWith('Login successful', 'Welcome back!');
  });
});
