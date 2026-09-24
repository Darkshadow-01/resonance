<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { generateSalt, generateToken, saveCredentials, updateAuth } from '$lib/services/auth';
  import { pingServer } from '$lib/services/subsonic';
  import { getRequireHttps } from '$lib/services/prefs';
  import { goto } from '$app/navigation';
  import { toast } from '$lib/stores/toast.svelte';

  let serverUrl = $state('');
  let username = $state('');
  let password = $state('');
  let isLoading = $state(false);
  let errorMessage = $state('');
  let storageWarning = $state('');
  let httpStep = $state(0); // 0 = idle, 1 = private-host confirm, 2 = public-host typed confirm
  let httpConfirmText = $state('');
  let allowInsecure = false;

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

  /** RFC1918 + loopback + link-local + .local — treated as "trusted LAN" for single-confirm HTTP. */
  function isPrivateHost(url: string): boolean {
    try {
      const host = new URL(url).hostname.toLowerCase();
      if (host === 'localhost' || host === '::1' || host === '[::1]') return true;
      if (host.endsWith('.local') || host.endsWith('.lan') || host.endsWith('.internal'))
        return true;
      const v4 = host.split('.').map((p) => Number(p));
      if (v4.length === 4 && v4.every((n) => Number.isInteger(n) && n >= 0 && n <= 255)) {
        const [a, b] = v4 as [number, number, number, number];
        if (a === 10) return true;
        if (a === 127) return true;
        if (a === 192 && b === 168) return true;
        if (a === 172 && b >= 16 && b <= 31) return true;
        if (a === 169 && b === 254) return true;
      }
      return false;
    } catch {
      return false;
    }
  }

  function hostOf(url: string): string {
    try {
      return new URL(url).hostname;
    } catch {
      return '';
    }
  }

  async function attemptLogin() {
    isLoading = true;
    errorMessage = '';
    storageWarning = '';

    try {
      const salt = generateSalt();
      const token = generateToken(password, salt);

      await pingServer(serverUrl, username, token, salt);

      // Save credentials — surface failure to the user; session still works in-memory.
      try {
        await saveCredentials(serverUrl, username, token, salt, allowInsecure);
      } catch (storageErr) {
        console.warn('Secure storage unavailable, using in-memory credentials:', storageErr);
        storageWarning =
          'Secure keychain unavailable — credentials are only kept in memory and will be lost when you quit. Check your system keyring (Secret Service / KWallet) and log in again once it works.';
        toast.showToast({
          type: 'error',
          title: 'Keychain unavailable',
          message: 'Login works this session only — credentials were not saved.',
        });
      }

      auth.serverUrl = serverUrl;
      auth.username = username;
      auth.token = token;
      auth.salt = salt;
      await updateAuth(serverUrl, username, token, salt);

      // Clear password from memory immediately after successful auth
      password = '';

      await goto('/');
      toast.showToast({ type: 'success', title: 'Login successful', message: 'Welcome back!' });
    } catch (e: unknown) {
      const msg =
        e && typeof e === 'object' && 'message' in e
          ? String((e as { message: unknown }).message)
          : e instanceof Error
            ? e.message
            : String(e);
      if (msg.includes('401')) {
        toast.showToast({
          type: 'error',
          title: 'Invalid credentials',
          message: 'Please check your username and password',
        });
        errorMessage = 'Invalid credentials.';
      } else if (msg.includes('ECONNREFUSED')) {
        toast.showToast({
          type: 'error',
          title: 'Unable to connect',
          message: 'Check server address and try again',
        });
        errorMessage = 'Connection refused. Is the server running.';
      } else {
        toast.showToast({ type: 'error', title: 'Login failed', message: msg || 'Unknown error' });
        errorMessage = msg || 'Failed to connect to server.';
      }
      httpStep = 0;
      httpConfirmText = '';
      allowInsecure = false;
    } finally {
      isLoading = false;
    }
  }

  async function handleLogin(e: Event) {
    e.preventDefault();
    if (!serverUrl || !username || !password) {
      errorMessage = 'Please fill in all fields.';
      return;
    }

    const urlError = validateUrl(serverUrl);
    if (urlError) {
      errorMessage = urlError;
      return;
    }

    // Global HTTPS kill switch: refuse cleartext regardless of host class.
    if (serverUrl.startsWith('http://') && getRequireHttps()) {
      errorMessage =
        'HTTPS is required by your security settings. Use https://, or turn off “Require HTTPS” in Settings → Security.';
      return;
    }

    // HTTPS path
    if (!serverUrl.startsWith('http://')) {
      allowInsecure = false;
      await attemptLogin();
      return;
    }

    // HTTP: private host → single confirm; public host → typed hostname confirm
    if (httpStep === 0) {
      if (isPrivateHost(serverUrl)) {
        httpStep = 1;
      } else {
        httpStep = 2;
        httpConfirmText = '';
      }
      errorMessage = '';
      return;
    }

    if (httpStep === 2) {
      const expected = hostOf(serverUrl);
      if (httpConfirmText.trim().toLowerCase() !== expected.toLowerCase()) {
        errorMessage = `Type the server hostname exactly to continue over HTTP: ${expected}`;
        return;
      }
      allowInsecure = true;
      httpStep = 0;
      httpConfirmText = '';
      await attemptLogin();
      return;
    }

    // httpStep === 1 → private host "Connect Anyway" button calls confirmPrivateHttp
  }

  async function confirmPrivateHttp() {
    allowInsecure = true;
    httpStep = 0;
    await attemptLogin();
  }

  function cancelHttp() {
    httpStep = 0;
    httpConfirmText = '';
    allowInsecure = false;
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
        Resonance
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
        role="alert"
      >
        {errorMessage}
      </div>
    {/if}

    {#if storageWarning}
      <div
        class="p-3 rounded-lg mb-6 text-sm"
        style="background: var(--warning-muted, rgba(234, 179, 8, 0.12)); border: 1px solid var(--warning, #eab308); color: var(--warning-light, #facc15);"
        role="alert"
      >
        {storageWarning}
      </div>
    {/if}

    {#if httpStep === 1}
      <div
        class="p-4 rounded-lg mb-6 text-sm"
        style="background: var(--warning-muted); border: 1px solid var(--warning); color: var(--warning-light);"
        role="alertdialog"
        aria-labelledby="http-warning-title"
        aria-describedby="http-warning-desc"
      >
        <p id="http-warning-title" class="font-medium mb-2">Insecure Connection Warning</p>
        <p id="http-warning-desc" class="mb-3">
          You are about to connect over unencrypted HTTP to a local/private host. Your credentials
          (MD5 token) will be transmitted in plaintext on this network.
        </p>
        <p class="text-xs mb-3" style="opacity: 0.7;">
          We strongly recommend using HTTPS whenever your server supports it.
        </p>
        <div class="flex gap-2">
          <button
            onclick={confirmPrivateHttp}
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

    {#if httpStep === 2}
      <div
        class="p-4 rounded-lg mb-6 text-sm"
        style="background: var(--error-muted); border: 1px solid var(--error); color: var(--error-light);"
        role="alertdialog"
        aria-labelledby="http-public-title"
        aria-describedby="http-public-desc"
      >
        <p id="http-public-title" class="font-medium mb-2">Public HTTP Server</p>
        <p id="http-public-desc" class="mb-3">
          This host is not private. Connecting over HTTP sends your password-derived token in
          plaintext over the public internet. Type the hostname below to confirm you understand the
          risk.
        </p>
        <label for="httpConfirm" class="block text-xs font-medium uppercase tracking-wider mb-1">
          Hostname
        </label>
        <input
          id="httpConfirm"
          type="text"
          bind:value={httpConfirmText}
          placeholder={hostOf(serverUrl)}
          class="w-full rounded-lg px-3 py-2 mb-3"
          style="background: var(--input-bg); border: 1px solid var(--input-border); color: var(--input-text);"
          autocomplete="off"
          spellcheck="false"
        />
        <div class="flex gap-2">
          <button
            onclick={handleLogin}
            disabled={isLoading}
            class="flex-1 font-medium py-2 rounded-lg transition-colors text-sm"
            style="background: var(--color-red-600); color: var(--color-white);"
          >
            Connect Over HTTP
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

    {#if httpStep !== 1 && httpStep !== 2}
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
          disabled={isLoading}
          class="w-full font-medium py-2.5 rounded-lg transition-colors mt-6 disabled:opacity-50 disabled:cursor-not-allowed flex justify-center"
          style="background: var(--accent); color: var(--color-white);"
          aria-label={isLoading ? 'Connecting...' : undefined}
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
