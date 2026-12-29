<script lang="ts">
  import { auth } from '$lib/stores/auth.svelte';
  import { updater } from '$lib/stores/updater.svelte';
  import { makeServerId, setInsecureAck } from '$lib/services/auth';
  import { getRequireHttps, setRequireHttps } from '$lib/services/prefs';
  import { APP_VERSION } from '$lib/services/metrics';
  import { getBuildPlatformLabel } from '$lib/utils/platformLabel';
  import { sanitizeErrorMessage } from '$lib/utils/redact';
  import { goto } from '$app/navigation';
  import { replayOnboarding } from '$lib/services/onboarding';
  import { TOUR_STEPS } from '$lib/services/tour';
  import { tour } from '$lib/stores/tour.svelte';
  import InlineError from '$lib/components/Common/InlineError.svelte';
  import { Play, RotateCcw, Shield } from '@lucide/svelte';

  let requireHttps = $state(getRequireHttps());
  let ackError = $state('');
  let ackRevoked = $state(false);

  function currentOutgoingServerId(): string {
    return auth.serverUrl && auth.username ? makeServerId(auth.serverUrl, auth.username) : '';
  }

  async function replaySetup() {
    replayOnboarding();
    await goto('/onboarding');
  }

  async function revokeHttpAck() {
    ackError = '';
    ackRevoked = false;
    try {
      await setInsecureAck(currentOutgoingServerId(), false);
      auth.allowInsecure = false;
      ackRevoked = true;
    } catch (e) {
      ackError = sanitizeErrorMessage(e, 'Could not revoke the HTTP acknowledgement.');
    }
  }
</script>

<div id="security-about" class="scroll-mt-24 space-y-8">
  <!-- Security -->
  <section>
    <h2 class="flex items-center gap-2 eyebrow mb-4">
      <Shield size={14} aria-hidden="true" />
      Security
    </h2>
    <div class="rounded-xl p-5 bg-[var(--color-surface-2)]">
      <label class="flex items-start gap-3 cursor-pointer">
        <input
          type="checkbox"
          checked={requireHttps}
          onchange={(e) => {
            const val = (e.target as HTMLInputElement).checked;
            requireHttps = val;
            setRequireHttps(val);
          }}
          class="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
        />
        <div>
          <span class="text-sm font-medium text-[var(--text-primary)]">Require HTTPS</span>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            Refuse logins to public servers over plain HTTP (the default). Switching it off lets you
            type the hostname to confirm instead. Loopback/LAN servers are never blocked by this —
            they take a one-time warning, remembered per server and revocable below.
          </p>
        </div>
      </label>

      {#if auth.allowInsecure}
        <div class="mt-4 pt-4 border-t border-[var(--border)]">
          <span class="text-sm font-medium text-[var(--text-primary)]">
            Unencrypted connection acknowledged
          </span>
          <p class="text-sm mt-1 text-[var(--text-tertiary)]">
            You allowed Resonance to keep connecting to {auth.serverUrl} over plain HTTP, so this session
            skips the cleartext warning. Your traffic is still not encrypted. Revoking does not sign you
            out — the next login simply asks again.
          </p>
          <button type="button" onclick={revokeHttpAck} class="btn btn-secondary mt-3">
            Revoke acknowledgment
          </button>
          {#if ackRevoked}
            <p class="text-sm mt-2 text-[var(--text-secondary)]" role="status">
              Acknowledgment revoked — you will be asked to confirm again at the next login.
            </p>
          {/if}
          {#if ackError}
            <InlineError message={ackError} class="mt-2" />
          {/if}
        </div>
      {/if}
    </div>
  </section>

  <!-- About -->
  <section>
    <h2 class="eyebrow mb-4">About</h2>
    <div class="rounded-xl p-5 space-y-4 bg-[var(--color-surface-2)]">
      <div class="flex justify-between items-center">
        <span class="text-sm text-[var(--text-tertiary)]">Version</span>
        <span class="text-sm text-[var(--text-primary)]">{APP_VERSION}</span>
      </div>
      <div class="flex justify-between items-center">
        <span class="text-sm text-[var(--text-tertiary)]">Build</span>
        <span class="text-sm text-[var(--text-primary)]">{getBuildPlatformLabel()}</span>
      </div>

      <div class="border-t border-[var(--border-subtle)] pt-4">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <span class="text-sm font-medium text-[var(--text-primary)]">Setup walkthrough</span>
            <p class="text-xs text-[var(--text-tertiary)]">
              Replay server setup, library sync and the default preferences walkthrough.
            </p>
          </div>
          <button
            type="button"
            class="btn btn-secondary inline-flex items-center gap-2 px-4 py-2 text-sm touch-44"
            onclick={replaySetup}
          >
            <RotateCcw size={14} aria-hidden="true" />
            Replay onboarding
          </button>
        </div>
      </div>

      <div class="border-t border-[var(--border-subtle)] pt-4">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <span class="text-sm font-medium text-[var(--text-primary)]">Guided tour</span>
            <p class="text-xs text-[var(--text-tertiary)]">
              Replay the in-app coachmarks for the library, navigation, player, queue and settings.
            </p>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            {#if tour.status === 'paused' || tour.status === 'skipped'}
              <button
                type="button"
                class="btn btn-secondary inline-flex items-center gap-2 px-4 py-2 text-sm touch-44"
                onclick={() => tour.resume()}
              >
                <Play size={14} aria-hidden="true" />
                Resume tour · step {tour.stepIndex + 1} of {TOUR_STEPS.length}
              </button>
            {/if}
            <button
              type="button"
              class="btn btn-secondary inline-flex items-center gap-2 px-4 py-2 text-sm touch-44"
              onclick={() => tour.replay()}
            >
              <RotateCcw size={14} aria-hidden="true" />
              Replay tour
            </button>
          </div>
        </div>
      </div>

      <div class="border-t border-[var(--border-subtle)] pt-4 space-y-3">
        <label class="flex items-center justify-between gap-3 cursor-pointer">
          <span class="text-sm text-[var(--text-secondary)]">Check for updates on startup</span>
          <input
            type="checkbox"
            class="touch-44 accent-[var(--accent)]"
            checked={updater.checkOnStartup}
            onchange={(e) => updater.setCheckOnStartup(e.currentTarget.checked)}
          />
        </label>
        <p class="text-xs text-[var(--text-tertiary)]">
          The check reads a single signed file from this project's GitHub Releases. It sends no
          account, device or listening data, and it is the only request the app makes outside your
          own server.
        </p>

        <div class="flex flex-wrap items-center gap-3">
          <button
            type="button"
            class="btn btn-secondary px-4 py-2 text-sm touch-44"
            disabled={updater.status === 'checking' ||
              updater.status === 'downloading' ||
              updater.status === 'installing'}
            onclick={() => updater.check({ manual: true })}
          >
            {updater.status === 'checking' ? 'Checking…' : 'Check for updates'}
          </button>
          {#if updater.available}
            <button
              type="button"
              class="btn btn-primary px-4 py-2 text-sm touch-44"
              disabled={updater.status === 'downloading' || updater.status === 'installing'}
              onclick={() => updater.install()}
            >
              {#if updater.status === 'downloading'}
                Downloading{updater.progress === null ? '…' : ` ${updater.progress}%`}
              {:else if updater.status === 'installing'}
                Installing…
              {:else}
                Install v{updater.available.version} &amp; restart
              {/if}
            </button>
          {/if}
        </div>

        <p class="text-sm text-[var(--text-secondary)]" aria-live="polite">
          {#if updater.status === 'error'}
            <span role="alert" class="text-[var(--warning)]">
              Could not check for updates: {sanitizeErrorMessage(updater.error)}
            </span>
          {:else if updater.available}
            Version {updater.available.version} is available.
          {:else if updater.status === 'checking'}
            Checking…
          {:else if updater.status === 'downloading'}
            Downloading the update…
          {:else if updater.status === 'installing'}
            Installing — the app will restart.
          {:else if updater.status === 'idle' && updater.checked}
            You are up to date.
          {/if}
        </p>
      </div>
    </div>
  </section>
</div>
