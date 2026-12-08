<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { auth } from '$lib/stores/auth.svelte';
  import {
    generateSalt,
    saveCredentials,
    updateAuth,
    hasInsecureAck,
    type KeychainFailure,
    type TokenDerivation,
  } from '$lib/services/auth';
  import { pingServer } from '$lib/services/subsonic';
  import { getRequireHttps } from '$lib/services/prefs';
  import { classifyHost, hostnameOf, httpLoginPolicy } from '$lib/utils/hostClass';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { goto } from '$app/navigation';
  import { toast } from '$lib/stores/toast.svelte';
  import BrandMark from '$lib/components/Common/BrandMark.svelte';

  let serverUrl = $state('');
  let username = $state('');
  let password = $state('');
  let isLoading = $state(false);
  let errorMessage = $state('');
  let storageWarning = $state('');
  let httpStep = $state(0); // 0 = idle, 1 = loopback/LAN confirm, 2 = public-host typed confirm
  let httpConfirmText = $state('');
  /**
   * Cleartext acknowledgement for the attempt currently being made. It is
   * only ever set to true on a path that gated on the CURRENT url (private-
   * host confirm, or typed public-host confirm) — never by the HTTPS path,
   * and never carried across a failed attempt.
   */
  let allowInsecure = false;
  const isWebPreview = typeof window !== 'undefined' && '__RESONANCE_WEB_SHIM__' in window;

  async function openDemoLibrary() {
    serverUrl = 'https://demo.resonance.local';
    username = 'demo';
    password = 'demo';
    allowInsecure = false;
    await attemptLogin();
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

  /**
   * Loopback-vs-LAN-vs-public lives in `$lib/utils/hostClass` (shared with
   * the Require-HTTPS policy check below) so this route can't drift from the
   * classification the gate is judged on. `hostnameOf` also feeds the typed
   * confirmation placeholder.
   */

  /** Structural check for the typed KeychainError shape (kind of failure). */
  function keychainFailure(e: unknown): KeychainFailure | null {
    if (e && typeof e === 'object' && 'failure' in e) {
      const f = (e as { failure: unknown }).failure;
      if (f === 'read' || f === 'malformed' || f === 'write') return f;
    }
    return null;
  }

  /**
   * Structured AppError kind carried by `pingServer` as `error.cause` —
   * the serialized `{ type, message }` from Rust. `'Authentication'` means
   * the server rejected the credentials themselves (Subsonic codes 40/41),
   * so the UI can prompt a re-auth instead of pattern-matching on message
   * text that a server could influence.
   */
  function causeType(e: unknown): unknown {
    if (!e || typeof e !== 'object' || !('cause' in e)) return undefined;
    const cause = (e as { cause?: unknown }).cause;
    if (!cause || typeof cause !== 'object' || !('type' in cause)) return undefined;
    return (cause as { type?: unknown }).type;
  }

  async function attemptLogin() {
    isLoading = true;
    errorMessage = '';
    storageWarning = '';

    try {
      const salt = generateSalt();
      // MD5(password + salt) is derived in Rust — the plaintext password
      // crosses the IPC boundary and never appears in a JS module graph.
      const { token } = await invoke<TokenDerivation>('derive_subsonic_token', {
        password,
        salt,
      });

      await pingServer(serverUrl, username, token, salt);

      // Save credentials — surface failure to the user; session still works in-memory.
      try {
        await saveCredentials(serverUrl, username, token, salt, allowInsecure);
      } catch (storageErr) {
        console.warn(
          'Secure storage unavailable, using in-memory credentials:',
          sanitizeErrorMessage(storageErr),
        );
        const failure = keychainFailure(storageErr);
        if (failure === 'read' || failure === 'malformed') {
          // Persistent banner: the save was REFUSED because the existing list
          // could not be read — say so, and say what is at stake.
          storageWarning =
            'Your saved servers could not be read from your system keychain, so saving was blocked — saving now could overwrite them. This login only lasts until you quit the app. Unlock your keychain and log in again.';
          toast.showToast({
            type: 'warning',
            title: 'Saved servers could not be read',
            message:
              'Saving was blocked to protect them — unlock your keychain, then log in again.',
            timeout: 0,
          });
        } else {
          storageWarning =
            'Secure keychain unavailable — credentials are only kept in memory and will be lost when you quit. Unlock your keychain and log in again.';
          toast.showToast({
            type: 'error',
            title: 'Keychain unavailable',
            message: 'Login works this session only — credentials were not saved.',
          });
        }
      }

      auth.serverUrl = serverUrl;
      auth.username = username;
      auth.token = token;
      auth.salt = salt;
      // Surfaces the cleartext state to the shell immediately (the persistent
      // HTTP indicator reads it); it is also derived from the server scheme.
      auth.allowInsecure = allowInsecure;
      await updateAuth(serverUrl, username, token, salt);

      // Clear password from memory immediately after successful auth
      password = '';

      await goto('/');
      toast.showToast({ type: 'success', title: 'Login successful', message: 'Welcome back!' });
    } catch (e: unknown) {
      const msg = sanitizeErrorMessage(e);
      if (causeType(e) === 'Authentication' || msg.includes('401')) {
        // Credential rejection (Subsonic 40/41, tagged AppError::Authentication
        // by the Rust ping path) — steer straight to a re-auth prompt.
        toast.showToast({
          type: 'error',
          title: 'Invalid credentials',
          message: 'Please check your username and password',
        });
        errorMessage = 'Invalid credentials.';
      } else if (msg.includes('ECONNREFUSED') || msg.includes('Connection failed')) {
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
      // A failed attempt closes any HTTP confirm dialog and drops the
      // acknowledgement for the NEXT attempt (typed URL/username/password are
      // deliberately kept so the user can retry without retyping them).
      httpStep = 0;
      httpConfirmText = '';
      allowInsecure = false;
    } finally {
      isLoading = false;
    }
  }

  async function handleLogin(e: Event) {
    e.preventDefault();
    // Mobile keyboards insert a trailing space on autocomplete; to the server
    // "darkshadow " is a different user than "darkshadow" — Subsonic error 40,
    // "Wrong username or password", which sent the first real device login
    // attempt in circles. Normalize URL and username at the point of use so
    // the fields visibly self-correct; the password is deliberately NOT
    // trimmed (leading/trailing spaces may be part of it).
    serverUrl = serverUrl.trim();
    username = username.trim();
    if (!serverUrl || !username || !password) {
      errorMessage = 'Please fill in all fields.';
      return;
    }

    const urlError = validateUrl(serverUrl);
    if (urlError) {
      errorMessage = urlError;
      return;
    }

    // One classification, one policy (see $lib/utils/hostClass):
    //   https://                      → go straight through
    //   http:// loopback / LAN        → one warning, remembered per server
    //   http:// public + Require HTTPS→ refuse (the default)
    //   http:// public, Require off   → typed-hostname confirmation, every time
    const policy = httpLoginPolicy(serverUrl, getRequireHttps());

    if (policy === 'block') {
      errorMessage =
        'HTTPS is required by your security settings: this is a public host reached over plain HTTP, so your credentials would travel unencrypted. Use https://, or turn off “Require HTTPS” in Settings → Security to allow it.';
      return;
    }

    // HTTPS path — no acknowledgement needed, and any stale HTTP
    // acknowledgement from a previous attempt is dropped.
    if (policy === 'allow') {
      allowInsecure = false;
      await attemptLogin();
      return;
    }

    // Cleartext path.
    if (httpStep === 0) {
      if (classifyHost(serverUrl) === 'public') {
        // Public host reached over HTTP (Require HTTPS switched off): the
        // typed confirmation is deliberately NOT skippable by a persisted
        // acknowledgement — the risk is per-attempt, not per-server.
        httpStep = 2;
        httpConfirmText = '';
      } else if (await hasInsecureAck(serverUrl, username)) {
        // Loopback/LAN host the user already acknowledged: proceed without
        // re-prompting. The ack lives in the keychain, so it holds across
        // restarts; revoking it in Settings makes the gate ask again.
        allowInsecure = true;
        await attemptLogin();
        return;
      } else {
        httpStep = 1;
      }
      errorMessage = '';
      return;
    }

    if (httpStep === 2) {
      const expected = hostnameOf(serverUrl);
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

    // httpStep === 1 → loopback/LAN "Connect Anyway" button calls confirmPrivateHttp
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
    style="background: var(--bg-surface); border: var(--border-w) solid var(--border);"
  >
    <div class="text-center mb-8">
      <h1 class="heading heading-1 heading-serif mb-2 flex items-center justify-center gap-2.5">
        <BrandMark size={26} />
        Resonance
        <span
          class="ml-2 px-2 py-0.5 meta rounded-full"
          style="background: var(--accent-muted); color: var(--accent-light); border: var(--border-w) solid var(--accent-muted);"
        >
          Beta
        </span>
      </h1>
      <p class="text-sm" style="color: var(--text-secondary);">Connect to your Navidrome server</p>
      <!-- Honest onboarding (review item 4 / the "unsigned binary vs a
           distrust-driven audience" finding): tucked into a calm disclosure so
           the login card stays serene while keeping the checksum guide accessible. -->
      <details class="mt-2 text-xs" style="color: var(--text-tertiary);">
        <summary class="cursor-pointer select-none hover:opacity-80">
          Verify build integrity
        </summary>
        <p class="mt-1.5">
          Pre-1.0 beta · unsigned builds · verify <code>SHA256SUMS.txt</code> before running
        </p>
      </details>
    </div>

    {#if errorMessage}
      <div
        class="p-3 rounded-lg mb-6 text-sm"
        style="background: var(--error-muted); border: var(--border-w) solid var(--error); color: var(--error-light);"
        role="alert"
      >
        {errorMessage}
      </div>
    {/if}

    {#if storageWarning}
      <div
        class="p-3 rounded-lg mb-6 text-sm"
        style="background: var(--warning-muted); border: var(--border-w) solid var(--warning); color: var(--warning-light);"
        role="alert"
      >
        {storageWarning}
      </div>
    {/if}

    {#if httpStep === 1}
      <div
        class="p-4 rounded-lg mb-6 text-sm"
        style="background: var(--warning-muted); border: var(--border-w) solid var(--warning); color: var(--warning-light);"
        role="alertdialog"
        aria-labelledby="http-warning-title"
        aria-describedby="http-warning-desc"
      >
        <p id="http-warning-title" class="font-medium mb-2">Insecure Connection Warning</p>
        <p id="http-warning-desc" class="mb-3">
          You are about to connect over unencrypted HTTP to a local/private host. Your password
          never leaves this device unhashed, but the sign-in key sent in its place travels in plain
          text on this network.
        </p>
        <p class="text-sm mb-3" style="opacity: 0.7;">
          We strongly recommend using HTTPS whenever your server supports it.
        </p>
        <div class="flex gap-2">
          <button
            onclick={confirmPrivateHttp}
            disabled={isLoading}
            class="btn btn-warning flex-1 rounded-lg"
          >
            Connect Anyway
          </button>
          <button
            onclick={cancelHttp}
            class="btn btn-secondary flex-1 font-medium py-2 rounded-lg transition-colors text-sm touch-44"
          >
            Go Back
          </button>
        </div>
      </div>
    {/if}

    {#if httpStep === 2}
      <div
        class="p-4 rounded-lg mb-6 text-sm"
        style="background: var(--error-muted); border: var(--border-w) solid var(--error); color: var(--error-light);"
        role="alertdialog"
        aria-labelledby="http-public-title"
        aria-describedby="http-public-desc"
      >
        <p id="http-public-title" class="font-medium mb-2">Public HTTP Server</p>
        <p id="http-public-desc" class="mb-3">
          This host is not private. Connecting over HTTP sends a sign-in key derived from your
          password in plain text over the public internet. Type the hostname below to confirm you
          understand the risk.
        </p>
        <label for="httpConfirm" class="block eyebrow mb-1" style="color: var(--text-secondary);">
          Hostname
        </label>
        <input
          id="httpConfirm"
          type="text"
          bind:value={httpConfirmText}
          placeholder={hostnameOf(serverUrl)}
          class="w-full rounded-lg px-3 py-3 mb-3"
          style="background: var(--input-bg); border: var(--border-w) solid var(--input-border); color: var(--input-text);"
          autocomplete="off"
          spellcheck="false"
        />
        <div class="flex gap-2">
          <button
            onclick={handleLogin}
            disabled={isLoading}
            class="btn btn-danger flex-1 rounded-lg"
          >
            Connect Over HTTP
          </button>
          <button
            onclick={cancelHttp}
            class="btn btn-secondary flex-1 font-medium py-2 rounded-lg transition-colors text-sm touch-44"
          >
            Go Back
          </button>
        </div>
      </div>
    {/if}

    {#if httpStep !== 1 && httpStep !== 2}
      <form onsubmit={handleLogin} class="space-y-4">
        <div>
          <label for="serverUrl" class="block eyebrow mb-1" style="color: var(--text-secondary);">
            Server URL
          </label>
          <input
            id="serverUrl"
            type="url"
            bind:value={serverUrl}
            placeholder="https://music.yourdomain.com"
            class="w-full rounded-lg px-4 py-3 transition-colors"
            style="background: var(--input-bg); border: var(--border-w) solid var(--input-border); color: var(--input-text);"
            required
          />
        </div>

        <div>
          <label for="username" class="block eyebrow mb-1" style="color: var(--text-secondary);">
            Username
          </label>
          <input
            id="username"
            type="text"
            bind:value={username}
            class="w-full rounded-lg px-4 py-3 transition-colors"
            style="background: var(--input-bg); border: var(--border-w) solid var(--input-border); color: var(--input-text);"
            required
          />
        </div>

        <div>
          <label for="password" class="block eyebrow mb-1" style="color: var(--text-secondary);">
            Password
          </label>
          <input
            id="password"
            type="password"
            bind:value={password}
            class="w-full rounded-lg px-4 py-3 transition-colors"
            style="background: var(--input-bg); border: var(--border-w) solid var(--input-border); color: var(--input-text);"
            required
          />
        </div>

        <button
          type="submit"
          disabled={isLoading}
          class="w-full font-medium py-2.5 rounded-full mt-6 disabled:opacity-50 disabled:cursor-not-allowed flex justify-center btn btn-primary touch-44"
          aria-label={isLoading ? 'Connecting...' : undefined}
        >
          {#if isLoading}
            <div class="spinner spinner-inverse w-5 h-5" aria-hidden="true"></div>
          {:else}
            Connect
          {/if}
        </button>

        {#if isWebPreview}
          <button
            type="button"
            onclick={openDemoLibrary}
            disabled={isLoading}
            class="w-full font-medium py-2.5 rounded-full mt-3 disabled:opacity-50 disabled:cursor-not-allowed flex justify-center btn btn-secondary touch-44"
          >
            Open demo library
          </button>
        {/if}
      </form>
    {/if}
  </div>
</div>
