export type DockPosition = 'bottom' | 'top';

const KEYS = {
  sidebarCollapsed: 'resonance.layout.sidebarCollapsed',
  dockPosition: 'resonance.layout.dockPosition',
  ambientGlow: 'resonance.layout.ambientGlow',
} as const;

function readBool(key: string, fallback: boolean): boolean {
  if (typeof window === 'undefined') return fallback;
  try {
    const raw = window.localStorage.getItem(key);
    if (raw === null) return fallback;
    return raw === 'true';
  } catch {
    return fallback;
  }
}

function writeValue(key: string, value: string): void {
  if (typeof window === 'undefined') return;
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // ignore storage errors
  }
}

function readDockPosition(): DockPosition {
  if (typeof window === 'undefined') return 'bottom';
  try {
    const raw = window.localStorage.getItem(KEYS.dockPosition);
    return raw === 'top' ? 'top' : 'bottom';
  } catch {
    return 'bottom';
  }
}

class LayoutStore {
  sidebarCollapsed = $state(false);
  dockPosition = $state<DockPosition>('bottom');
  ambientGlow = $state(true);
  private hydrated = false;

  hydrate(): void {
    if (this.hydrated || typeof window === 'undefined') return;
    this.hydrated = true;
    this.sidebarCollapsed = readBool(KEYS.sidebarCollapsed, false);
    this.dockPosition = readDockPosition();
    this.ambientGlow = readBool(KEYS.ambientGlow, true);
  }

  toggleSidebar(): void {
    this.sidebarCollapsed = !this.sidebarCollapsed;
    writeValue(KEYS.sidebarCollapsed, String(this.sidebarCollapsed));
  }

  setSidebarCollapsed(value: boolean): void {
    this.sidebarCollapsed = value;
    writeValue(KEYS.sidebarCollapsed, String(value));
  }

  toggleDockPosition(): void {
    this.dockPosition = this.dockPosition === 'bottom' ? 'top' : 'bottom';
    writeValue(KEYS.dockPosition, this.dockPosition);
  }

  setDockPosition(pos: DockPosition): void {
    this.dockPosition = pos;
    writeValue(KEYS.dockPosition, pos);
  }

  toggleAmbientGlow(): void {
    this.ambientGlow = !this.ambientGlow;
    writeValue(KEYS.ambientGlow, String(this.ambientGlow));
  }
}

export const layoutPrefs = new LayoutStore();
