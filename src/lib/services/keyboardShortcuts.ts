import { player } from '$lib/stores/player.svelte';
import { goto } from '$app/navigation';

interface Shortcut {
  key: string;
  ctrl?: boolean;
  shift?: boolean;
  alt?: boolean;
  description: string;
  action: () => void;
}

const shortcuts: Shortcut[] = [
  { key: 'Space', description: 'Play/Pause', action: () => player.togglePlay() },
  {
    key: 'ArrowRight',
    shift: true,
    description: 'Next track',
    action: () => player.playNext(),
  },
  {
    key: 'ArrowLeft',
    shift: true,
    description: 'Previous track',
    action: () => player.playPrevious(),
  },
  {
    key: 'ArrowUp',
    description: 'Volume up',
    action: () => player.setVolume(Math.min(player.volume + 0.05, 1)),
  },
  {
    key: 'ArrowDown',
    description: 'Volume down',
    action: () => player.setVolume(Math.max(player.volume - 0.05, 0)),
  },
  {
    key: 'KeyM',
    description: 'Mute/Unmute',
    action: () => player.setVolume(player.volume > 0 ? 0 : 1),
  },
];

let pendingG = false;
let gTimeout: ReturnType<typeof setTimeout> | null = null;

function isInputFocused(): boolean {
  const active = document.activeElement;
  return (
    active instanceof HTMLInputElement ||
    active instanceof HTMLTextAreaElement ||
    active?.getAttribute('contenteditable') === 'true'
  );
}

function handleKeydown(event: KeyboardEvent) {
  if (isInputFocused()) return;

  // g→l sequence: "Go to Library"
  if (pendingG && event.code === 'KeyL') {
    event.preventDefault();
    pendingG = false;
    if (gTimeout) clearTimeout(gTimeout);
    goto('/');
    return;
  }
  if (pendingG) {
    pendingG = false;
    if (gTimeout) clearTimeout(gTimeout);
  }

  if (event.code === 'KeyG' && !event.ctrlKey && !event.altKey && !event.shiftKey) {
    pendingG = true;
    gTimeout = setTimeout(() => {
      pendingG = false;
    }, 1000);
    return;
  }

  const shortcut = shortcuts.find((s) => {
    const keyMatch = s.key === event.code;
    const ctrlMatch = s.ctrl ? event.ctrlKey || event.metaKey : !(event.ctrlKey || event.metaKey);
    const shiftMatch = s.shift ? event.shiftKey : !event.shiftKey;
    const altMatch = s.alt ? event.altKey : !event.altKey;
    return keyMatch && ctrlMatch && shiftMatch && altMatch;
  });

  if (shortcut) {
    event.preventDefault();
    shortcut.action();
  }
}

export function initKeyboardShortcuts() {
  window.addEventListener('keydown', handleKeydown);
  return () => window.removeEventListener('keydown', handleKeydown);
}
