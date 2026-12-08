import { player } from './player.svelte';
import { toast } from './toast.svelte';

export type SleepPreset = 15 | 30 | 45 | 60 | 'end_of_track';

const FADE_WINDOW_SEC = 15;

export class SleepTimerStore {
  mode: 'idle' | 'countdown' | 'end_of_track' = $state('idle');
  preset: SleepPreset | null = $state(null);
  remainingSec: number = $state(0);

  private intervalId: ReturnType<typeof setInterval> | null = null;
  private startTrackId: string | null = null;

  active = $derived(this.mode !== 'idle');
  isFading = $derived(
    this.mode === 'countdown' && this.remainingSec > 0 && this.remainingSec <= FADE_WINDOW_SEC,
  );
  formattedRemaining = $derived.by(() => {
    if (this.mode === 'idle') return '';
    if (this.mode === 'end_of_track') return 'End of track';
    const mins = Math.floor(this.remainingSec / 60);
    const secs = this.remainingSec % 60;
    return `${mins}:${String(secs).padStart(2, '0')}`;
  });

  private setGainMultiplier(mult: number): void {
    const target = player as { setSleepGainMultiplier?: (m: number) => void };
    target.setSleepGainMultiplier?.(mult);
  }

  private stopInterval(): void {
    if (this.intervalId !== null) {
      clearInterval(this.intervalId);
      this.intervalId = null;
    }
  }

  start(preset: SleepPreset): void {
    this.stopInterval();
    this.setGainMultiplier(1);
    this.preset = preset;

    if (preset === 'end_of_track') {
      this.mode = 'end_of_track';
      this.remainingSec = 0;
      this.startTrackId = player.currentTrack?.id ?? null;
    } else {
      this.mode = 'countdown';
      this.remainingSec = Math.max(1, Math.round(preset * 60));
      this.startTrackId = null;
    }

    this.intervalId = setInterval(() => {
      this.tick();
    }, 1000);
  }

  private tick(): void {
    if (this.mode === 'idle') {
      this.stopInterval();
      return;
    }

    if (this.mode === 'end_of_track') {
      const currentId = player.currentTrack?.id ?? null;
      const trackChanged = this.startTrackId !== null && currentId !== this.startTrackId;
      const nearTrackEnd =
        player.duration > 0 &&
        Number.isFinite(player.currentTime) &&
        player.duration - player.currentTime <= 0.6;
      if (trackChanged || nearTrackEnd) {
        this.finish();
      }
      return;
    }

    this.remainingSec = Math.max(0, this.remainingSec - 1);
    if (this.remainingSec <= FADE_WINDOW_SEC && this.remainingSec > 0) {
      this.setGainMultiplier(this.remainingSec / FADE_WINDOW_SEC);
    } else if (this.remainingSec > FADE_WINDOW_SEC) {
      this.setGainMultiplier(1);
    }

    if (this.remainingSec <= 0) {
      this.finish();
    }
  }

  private finish(): void {
    this.stopInterval();
    if (player.isPlaying) {
      player.togglePlay();
    }
    this.mode = 'idle';
    this.preset = null;
    this.remainingSec = 0;
    this.startTrackId = null;
    this.setGainMultiplier(1);
    toast.showToast({
      type: 'info',
      title: 'Sleep timer ended',
      message: 'Playback paused gently',
    });
  }

  extend(minutes = 15): void {
    if (this.mode === 'idle') {
      this.start(
        (minutes === 15 || minutes === 30 || minutes === 45 || minutes === 60
          ? minutes
          : 15) as SleepPreset,
      );
      return;
    }
    if (this.mode === 'end_of_track') {
      this.mode = 'countdown';
      this.preset = 15;
      this.remainingSec = minutes * 60;
      this.startTrackId = null;
      this.setGainMultiplier(1);
      return;
    }
    this.remainingSec += Math.round(minutes * 60);
    this.setGainMultiplier(1);
  }

  cancel(): void {
    this.stopInterval();
    this.mode = 'idle';
    this.preset = null;
    this.remainingSec = 0;
    this.startTrackId = null;
    this.setGainMultiplier(1);
  }
}

export const sleepTimer = new SleepTimerStore();
