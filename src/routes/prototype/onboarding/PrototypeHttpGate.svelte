<script lang="ts">
  // PROTOTYPE ONLY — cleartext-HTTP confirmation UI, mirroring hostClass policy.
  import { hostnameOf } from '$lib/utils/hostClass';
  import type { OnboardingPrototypeState } from './prototypeState.svelte';

  let { state }: { state: OnboardingPrototypeState } = $props();
</script>

{#if state.httpGate === 'confirm-private'}
  <div
    role="alertdialog"
    aria-labelledby="proto-http-private-title"
    class="rounded-xl border p-4 text-sm"
    style="background: var(--warning-muted); border-color: var(--warning); color: var(--warning-light);"
  >
    <p id="proto-http-private-title" class="mb-1.5 font-semibold">Insecure HTTP — private host</p>
    <p class="mb-3 leading-relaxed">
      <span class="font-mono">{hostnameOf(state.serverUrl)}</span> is on your local network. Your
      password is never sent, but the sign-in token travels unencrypted on this LAN.
    </p>
    <div class="flex flex-wrap gap-2">
      <button type="button" class="btn btn-warning btn-sm" onclick={() => state.confirmPrivateHttp()}>
        Connect anyway
      </button>
      <button type="button" class="btn btn-secondary btn-sm" onclick={() => state.cancelGate()}>
        Go back
      </button>
    </div>
  </div>
{:else if state.httpGate === 'typed-public'}
  <div
    role="alertdialog"
    aria-labelledby="proto-http-public-title"
    class="rounded-xl border p-4 text-sm"
    style="background: var(--error-muted); border-color: var(--error); color: var(--error-light);"
  >
    <p id="proto-http-public-title" class="mb-1.5 font-semibold">Public host over HTTP</p>
    <p class="mb-3 leading-relaxed">
      This host is not private and Require HTTPS is off. The sign-in token would cross the public
      internet in plain text. Type the hostname to confirm you understand the risk.
    </p>
    <label for="proto-http-confirm" class="eyebrow mb-1 block" style="color: var(--text-secondary);">
      Hostname — {hostnameOf(state.serverUrl)}
    </label>
    <input
      id="proto-http-confirm"
      type="text"
      bind:value={state.typedConfirm}
      placeholder={hostnameOf(state.serverUrl)}
      autocomplete="off"
      spellcheck="false"
      class="mb-2 h-10 w-full rounded-lg px-3 text-sm"
      style="background: var(--input-bg); border: var(--border-w) solid var(--input-border); color: var(--input-text);"
    />
    {#if state.confirmError}
      <p class="mb-2 text-xs" role="alert">{state.confirmError}</p>
    {/if}
    <div class="flex flex-wrap gap-2">
      <button
        type="button"
        class="btn btn-danger btn-sm"
        onclick={() => state.confirmPublicHttp()}
        disabled={!state.typedConfirm.trim()}
      >
        Connect over HTTP
      </button>
      <button type="button" class="btn btn-secondary btn-sm" onclick={() => state.cancelGate()}>
        Go back
      </button>
    </div>
  </div>
{/if}
