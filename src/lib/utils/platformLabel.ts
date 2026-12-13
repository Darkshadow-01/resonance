export interface PlatformEnv {
  tauriOsPlatform?: string | null;
  hasTauriInternals?: boolean;
  userAgentDataPlatform?: string | null;
  navigatorPlatform?: string | null;
  userAgent?: string | null;
  maxTouchPoints?: number;
}

type OsFamily = 'Linux' | 'macOS' | 'Windows' | 'Android' | 'iOS';

function normalizeOsToken(raw: string | null | undefined, maxTouchPoints = 0): OsFamily | null {
  if (!raw) return null;
  const val = raw.trim().toLowerCase();
  if (!val) return null;

  if (val.includes('android')) return 'Android';
  if (val === 'ios' || /iphone|ipad|ipod/.test(val)) return 'iOS';
  if (val.includes('mac') && maxTouchPoints > 1 && val.includes('intel')) return 'iOS';
  if (val === 'darwin' || val.includes('mac')) return 'macOS';
  if (val.includes('win')) return 'Windows';
  if (val.includes('linux') || val.includes('x11')) return 'Linux';
  return null;
}

function readGlobalPlatformEnv(): PlatformEnv {
  if (typeof window === 'undefined' && typeof navigator === 'undefined') {
    return {};
  }
  const win = typeof window !== 'undefined' ? (window as unknown as Record<string, unknown>) : null;
  const tauriOs = win?.__TAURI_OS_PLUGIN_INTERNALS__ as { platform?: string } | undefined;
  const nav =
    typeof navigator !== 'undefined'
      ? (navigator as Navigator & { userAgentData?: { platform?: string } })
      : undefined;

  return {
    tauriOsPlatform: typeof tauriOs?.platform === 'string' ? tauriOs.platform : null,
    hasTauriInternals: Boolean(win && '__TAURI_INTERNALS__' in win),
    userAgentDataPlatform: nav?.userAgentData?.platform ?? null,
    navigatorPlatform: nav?.platform ?? null,
    userAgent: nav?.userAgent ?? null,
    maxTouchPoints: nav?.maxTouchPoints ?? 0,
  };
}

/**
 * Derive the human-readable Build label dynamically from Tauri OS internals
 * when present, falling back to browser navigator hints.
 */
export function getBuildPlatformLabel(env: PlatformEnv = readGlobalPlatformEnv()): string {
  const touchPoints = env.maxTouchPoints ?? 0;
  const tauriOs = normalizeOsToken(env.tauriOsPlatform, touchPoints);
  if (tauriOs) {
    const shell = tauriOs === 'Android' || tauriOs === 'iOS' ? 'Mobile' : 'Desktop';
    return `${shell} (${tauriOs})`;
  }

  const browserOs =
    normalizeOsToken(env.userAgentDataPlatform, touchPoints) ??
    normalizeOsToken(env.navigatorPlatform, touchPoints) ??
    normalizeOsToken(env.userAgent, touchPoints);

  if (env.hasTauriInternals) {
    if (!browserOs) return 'Desktop';
    const shell = browserOs === 'Android' || browserOs === 'iOS' ? 'Mobile' : 'Desktop';
    return `${shell} (${browserOs})`;
  }

  return browserOs ? `Web (${browserOs})` : 'Web';
}
