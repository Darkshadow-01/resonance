<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { generateSalt, generateToken, saveCredentials, updateAuth } from '$lib/services/auth';
  import { pingServer } from '$lib/services/subsonic';
  import { goto } from '$app/navigation';
  import { toast } from '$lib/stores/toast.svelte';

  const MAX_ATTEMPTS = 3;
  const LOCKOUT_MS = 30_000;
  const STORAGE_KEY_ATTEMPTS = 'aurora.login_attempts';
  const STORAGE_KEY_LOCKOUT = 'aurora.login_lockout_until';

  let serverUrl = $state('');
  let username = $state('');
  let password = $state('');
  let isLoading = $state(false);
  let errorMessage = $state('');
  let httpStep = $state(0); // 0 = not started, 1 = first attempt, 2 = confirmed
  let lockoutRemaining = $state(0);
  let lockoutTimer: ReturnType<typeof setInterval> | null = null;

  function getAttempts(): number {
    if (typeof sessionStorage === 'undefined') return 0;
    return parseInt(sessionStorage.getItem(STORAGE_KEY_ATTEMPTS) || '0', 10) || 0;
  }

  function setAttempts(n: number): void {
    if (typeof sessionStorage === 'undefined') return;
    sessionStorage.setItem(STORAGE_KEY_ATTEMPTS, String(n));
  }

  function getLockoutUntil(): number {
    if (typeof sessionStorage === 'undefined') return 0;
    return parseInt(sessionStorage.getItem(STORAGE_KEY_LOCKOUT) || '0', 10) || 0;
  }

  function setLockoutUntil(ts: number): void {
    if (typeof sessionStorage === 'undefined') return;
    sessionStorage.setItem(STORAGE_KEY_LOCKOUT, String(ts));
  }

  function clearLockoutState(): void {
    setAttempts(0);
    setLockoutUntil(0);
    lockoutRemaining = 0;
    if (lockoutTimer) {
      clearInterval(lockoutTimer);
      lockoutTimer = null;
    }
  }

  function updateLockoutTimer(): void {
    const until = getLockoutUntil();
    const now = Date.now();
    if (until > now) {
      lockoutRemaining = Math.ceil((until - now) / 1000);
      if (!lockoutTimer) {
        lockoutTimer = setInterval(() => {
          const remaining = getLockoutUntil() - Date.now();
          if (remaining <= 0) {
            clearLockoutState();
          } else {
            lockoutRemaining = Math.ceil(remaining / 1000);
          }
        }, 1000);
      }
    } else {
      clearLockoutState();
    }
  }

  // Check lockout on mount
  updateLockoutTimer();

  function isLockedOut(): boolean {
    const until = getLockoutUntil();
    return until > Date.now();
  }

  function recordFailure(): void {
    const attempts = getAttempts() + 1;
    setAttempts(attempts);
    if (attempts >= MAX_ATTEMPTS) {
      setLockoutUntil(Date.now() + LOCKOUT_MS);
      updateLockoutTimer();
    }
  }

  function validateUrl(url: string): string | null {
    if (!url) return 'Server URL is required.';
    try {
      const parsed = new URL(url);
      if (parsed.protocol !== 'https:' && parsed.protocol !== 'http:') {
        return 'Server URL must start with https:// or http://';
      }
      if (!parsed.hostname) {
        return 'Server URL must have a valid hostname.';
      }
    } catch {
      return 'Invalid URL format. Example: https://music.yourdomain.com';
    }
    return null;
  }

  async function handleLogin(e: Event) {
    e.preventDefault();
    if (!serverUrl || !username || !password) {
      errorMessage = 'Please fill in all fields.';
      return;
    }

    // Check lockout before proceeding
    if (isLockedOut()) {
      updateLockoutTimer();
      errorMessage = `Too many failed attempts. Try again in ${lockoutRemaining} seconds.`;
      return;
    }

    // Validate URL format
    const urlError = validateUrl(serverUrl);
    if (urlError) {
      errorMessage = urlError;
      return;
    }

    // HTTPS enforcement: require double-confirm for HTTP
    if (serverUrl.startsWith('http://') && httpStep === 0) {
      httpStep = 1;
      errorMessage = '';
      return;
    }

    isLoading = true;
    errorMessage = '';

    try {
      const salt = generateSalt();
      const token = generateToken(password, salt);

      await pingServer(serverUrl, username, token, salt);
      await saveCredentials(serverUrl, username, token, salt);

      auth.serverUrl = serverUrl;
      auth.username = username;
      auth.token = token;
      auth.salt = salt;
      await updateAuth(serverUrl, username, token, salt);

      // Clear password from memory immediately after successful auth
      password = '';

      // Reset rate limiter on successful login
      clearLockoutState();

      await goto('/');
      toast.success('Login successful', 'Welcome back!');
    } catch (e: unknown) {
      const msg = e instanceof Error ? e.message : String(e);
      recordFailure();
      if (msg.includes('401')) {
        toast.error('Invalid credentials', 'Please check your username and password');
      } else if (msg.includes('ECONNREFUSED')) {
        toast.error('Unable to connect', 'Check server address and try again');
      } else {
        toast.error('Login failed', 'An unexpected error occurred');
      }
      const remaining = getLockoutUntil() - Date.now();
      if (remaining > 0) {
        errorMessage = `Too many failed attempts. Try again in ${Math.ceil(remaining / 1000)} seconds.`;
      } else {
        errorMessage = 'Failed to connect to server.';
      }
      httpStep = 0;
    } finally {
      isLoading = false;
    }
  }

  function cancelHttp() {
    httpStep = 0;
    errorMessage = '';
  }
</script>

<div
  class="min-h-screen flex items-center justify-center p-4"
  style="background: var(--bg); color: var(--text-primary);"
>
  <div
    class="max-w-md w-full rounded-xl p-8 shadow-2xl"
    style="background: var(--bg-surface); border: 1px solid var(--border);"
  >
    <div class="text-center mb-8">
      <h1 class="text-3xl font-bold tracking-tight mb-2" style="font-family: var(--font-display);">
        Aurora
        <span
          class="ml-2 px-2 py-0.5 text-xs rounded-full"
          style="background: var(--accent-muted); color: var(--accent-light); border: 1px solid var(--accent-muted);"
        >
          Beta
        </span>
      </h1>
      <p class="text-sm" style="color: var(--text-secondary);">Connect to your Navidrome server</p>
    </div>

    {#if errorMessage}
      <div
        class="p-3 rounded-lg mb-6 text-sm"
        style="background: var(--error-muted); border: 1px solid var(--error); color: var(--error-light);"
      >
        {errorMessage}
      </div>
    {/if}

    {#if httpStep === 1}
      <div
        class="p-4 rounded-lg mb-6 text-sm"
        style="background: var(--warning-muted); border: 1px solid var(--warning); color: var(--warning-light);"
      >
        <p class="font-medium mb-2">Insecure Connection Warning</p>
        <p class="mb-3">
          You are about to connect over unencrypted HTTP. Your credentials (MD5 token) will be
          transmitted in plaintext. This is only safe on a trusted local network.
        </p>
        <p class="text-xs mb-3" style="opacity: 0.7;">
          We strongly recommend using HTTPS. Most Navidrome servers support it via Let's Encrypt or
          reverse proxy.
        </p>
        <div class="flex gap-2">
          <button
            onclick={handleLogin}
            disabled={isLoading}
            class="flex-1 font-medium py-2 rounded-lg transition-colors text-sm"
            style="background: var(--color-yellow-600); color: var(--color-white);"
          >
            Connect Anyway
          </button>
          <button
            onclick={cancelHttp}
            class="flex-1 font-medium py-2 rounded-lg transition-colors text-sm"
            style="background: var(--bg-elevated); color: var(--text-secondary);"
          >
            Go Back
          </button>
        </div>
      </div>
    {/if}

    {#if httpStep !== 1}
      <form onsubmit={handleLogin} class="space-y-4">
        <div>
          <label
            for="serverUrl"
            class="block text-xs font-medium uppercase tracking-wider mb-1"
            style="color: var(--text-secondary);"
          >
            Server URL
          </label>
          <input
            id="serverUrl"
            type="url"
            bind:value={serverUrl}
            placeholder="https://music.yourdomain.com"
            class="w-full rounded-lg px-4 py-2.5 transition-all"
            style="background: var(--input-bg); border: 1px solid var(--input-border); color: var(--input-text);"
            required
          />
        </div>

        <div>
          <label
            for="username"
            class="block text-xs font-medium uppercase tracking-wider mb-1"
            style="color: var(--text-secondary);"
          >
            Username
          </label>
          <input
            id="username"
            type="text"
            bind:value={username}
            class="w-full rounded-lg px-4 py-2.5 transition-all"
            style="background: var(--input-bg); border: 1px solid var(--input-border); color: var(--input-text);"
            required
          />
        </div>

        <div>
          <label
            for="password"
            class="block text-xs font-medium uppercase tracking-wider mb-1"
            style="color: var(--text-secondary);"
          >
            Password
          </label>
          <input
            id="password"
            type="password"
            bind:value={password}
            class="w-full rounded-lg px-4 py-2.5 transition-all"
            style="background: var(--input-bg); border: 1px solid var(--input-border); color: var(--input-text);"
            required
          />
        </div>

        <button
          type="submit"
          disabled={isLoading || isLockedOut()}
          class="w-full font-medium py-2.5 rounded-lg transition-colors mt-6 disabled:opacity-50 disabled:cursor-not-allowed flex justify-center"
          style="background: var(--accent); color: var(--color-white);"
        >
          {#if isLoading}
            <div
              class="w-5 h-5 border-2 rounded-full animate-spin"
              style="border-color: rgba(255,255,255,0.3); border-top-color: var(--color-white);"
            ></div>
          {:else}
            Connect
          {/if}
        </button>
      </form>
    {/if}
  </div>
</div>
