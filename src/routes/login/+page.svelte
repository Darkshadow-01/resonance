<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { generateSalt, generateToken, saveCredentials, updateAuth } from '$lib/services/auth';
  import { pingServer } from '$lib/services/subsonic';
  import { handleError } from '$lib/services/error';
  import { goto } from '$app/navigation';
  import { toast } from '$lib/stores/toast.svelte';

  let serverUrl = $state('');
  let username = $state('');
  let password = $state('');
  let isLoading = $state(false);
  let errorMessage = $state('');
  let httpStep = $state(0); // 0 = not started, 1 = first attempt, 2 = confirmed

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

      await goto('/');
      toast.success('Login successful', 'Welcome back!');
    } catch (e: unknown) {
      const err = handleError(e);
      if (err.message?.includes('401')) {
        toast.error('Invalid credentials', 'Please check your username and password');
      } else if (err.message?.includes('ECONNREFUSED')) {
        toast.error('Unable to connect', 'Check server address and try again');
      } else {
        toast.error('Login failed', 'An unexpected error occurred');
      }
      errorMessage = err.message || 'Failed to connect to server.';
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

<div class="min-h-screen flex items-center justify-center bg-zinc-950 text-white p-4">
  <div class="max-w-md w-full bg-zinc-900 rounded-xl p-8 shadow-2xl border border-zinc-800">
    <div class="text-center mb-8">
      <h1 class="text-3xl font-bold tracking-tight mb-2">
        Aurora
        <span class="ml-2 px-2 py-0.5 text-xs bg-blue-500/20 text-blue-400 rounded-full border border-blue-500/30">
          Beta
        </span>
      </h1>
      <p class="text-zinc-400 text-sm">Connect to your Navidrome server</p>
    </div>

    {#if errorMessage}
      <div class="bg-red-500/10 border border-red-500/50 text-red-400 p-3 rounded-lg mb-6 text-sm">
        {errorMessage}
      </div>
    {/if}

    {#if httpStep === 1}
      <div
        class="bg-yellow-500/10 border border-yellow-500/50 text-yellow-400 p-4 rounded-lg mb-6 text-sm"
      >
        <p class="font-medium mb-2">Insecure Connection Warning</p>
        <p class="mb-3">
          You are about to connect over unencrypted HTTP. Your credentials (MD5 token) will be
          transmitted in plaintext. This is only safe on a trusted local network.
        </p>
        <p class="text-xs text-yellow-500/70 mb-3">
          We strongly recommend using HTTPS. Most Navidrome servers support it via Let's Encrypt or
          reverse proxy.
        </p>
        <div class="flex gap-2">
          <button
            onclick={handleLogin}
            disabled={isLoading}
            class="flex-1 bg-yellow-600 hover:bg-yellow-500 text-white font-medium py-2 rounded-lg transition-colors text-sm"
          >
            Connect Anyway
          </button>
          <button
            onclick={cancelHttp}
            class="flex-1 bg-zinc-800 hover:bg-zinc-700 text-zinc-300 font-medium py-2 rounded-lg transition-colors text-sm"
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
            class="block text-xs font-medium text-zinc-400 uppercase tracking-wider mb-1"
            >Server URL</label
          >
          <input
            id="serverUrl"
            type="url"
            bind:value={serverUrl}
            placeholder="https://music.yourdomain.com"
            class="w-full bg-zinc-950 border border-zinc-800 rounded-lg px-4 py-2.5 text-white placeholder:text-zinc-600 focus:outline-none focus:ring-2 focus:ring-blue-500 transition-all"
            required
          />
        </div>

        <div>
          <label
            for="username"
            class="block text-xs font-medium text-zinc-400 uppercase tracking-wider mb-1"
            >Username</label
          >
          <input
            id="username"
            type="text"
            bind:value={username}
            class="w-full bg-zinc-950 border border-zinc-800 rounded-lg px-4 py-2.5 text-white placeholder:text-zinc-600 focus:outline-none focus:ring-2 focus:ring-blue-500 transition-all"
            required
          />
        </div>

        <div>
          <label
            for="password"
            class="block text-xs font-medium text-zinc-400 uppercase tracking-wider mb-1"
            >Password</label
          >
          <input
            id="password"
            type="password"
            bind:value={password}
            class="w-full bg-zinc-950 border border-zinc-800 rounded-lg px-4 py-2.5 text-white placeholder:text-zinc-600 focus:outline-none focus:ring-2 focus:ring-blue-500 transition-all"
            required
          />
        </div>

        <button
          type="submit"
          disabled={isLoading}
          class="w-full bg-blue-600 hover:bg-blue-500 text-white font-medium py-2.5 rounded-lg transition-colors mt-6 disabled:opacity-50 disabled:cursor-not-allowed flex justify-center"
        >
          {#if isLoading}
            <div
              class="w-5 h-5 border-2 border-white/30 border-t-white rounded-full animate-spin"
            ></div>
          {:else}
            Connect
          {/if}
        </button>
      </form>
    {/if}
  </div>
</div>
