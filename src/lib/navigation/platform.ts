/**
 * Runtime OS-identity helpers.
 *
 * Audio backend selection must follow the host OS rather than viewport width:
 * a narrow desktop window (`<= 767px`) runs on desktop CPAL/WASAPI/CoreAudio/ALSA
 * via `RustAudioController` (or HTML fallback), never `NativeAudioController`.
 */

export type PlatformKind = 'android' | 'ios' | 'desktop';

let testPlatformOverride: PlatformKind | null = null;

/**
 * Test seam for overriding platform identity in unit tests without mutating
 * read-only `navigator` globals. Pass `null` to restore normal detection.
 */
export function setPlatformOverrideForTesting(platform: PlatformKind | null): void {
  testPlatformOverride = platform;
}

function readNavigatorPlatformStrings(): { platform: string; userAgent: string } {
  if (typeof navigator === 'undefined') {
    return { platform: '', userAgent: '' };
  }
  const uadPlatform =
    (navigator as Navigator & { userAgentData?: { platform?: string } }).userAgentData?.platform ??
    '';
  return {
    platform: `${uadPlatform} ${navigator.platform ?? ''}`.trim(),
    userAgent: navigator.userAgent ?? '',
  };
}

export function isAndroidRuntime(): boolean {
  if (testPlatformOverride !== null) {
    return testPlatformOverride === 'android';
  }
  const { platform, userAgent } = readNavigatorPlatformStrings();
  return /android/i.test(platform) || /android/i.test(userAgent);
}

export function isIosRuntime(): boolean {
  if (testPlatformOverride !== null) {
    return testPlatformOverride === 'ios';
  }
  const { platform, userAgent } = readNavigatorPlatformStrings();
  return /iphone|ipad|ipod|ios/i.test(platform) || /iphone|ipad|ipod/i.test(userAgent);
}

/** True on mobile operating systems (Android / iOS), false on desktop OSes regardless of window width. */
export function isMobileOs(): boolean {
  if (testPlatformOverride !== null) {
    return testPlatformOverride === 'android' || testPlatformOverride === 'ios';
  }
  return isAndroidRuntime() || isIosRuntime();
}

export function getPlatformDisplayLabel(opts?: {
  userAgent?: string;
  platform?: string;
  isWebShim?: boolean;
}): string {
  const hasExplicitStrings = opts?.userAgent !== undefined || opts?.platform !== undefined;
  const detected = hasExplicitStrings
    ? { platform: opts?.platform ?? '', userAgent: opts?.userAgent ?? '' }
    : readNavigatorPlatformStrings();
  const combined = `${detected.platform} ${detected.userAgent}`.trim();

  const isWeb =
    opts?.isWebShim !== undefined
      ? opts.isWebShim
      : typeof window !== 'undefined' &&
        Boolean((window as unknown as Record<string, unknown>).__RESONANCE_WEB_SHIM__);

  let osLabel: string | null = null;
  let mobile = false;

  if (!hasExplicitStrings && testPlatformOverride === 'android') {
    osLabel = 'Android';
    mobile = true;
  } else if (!hasExplicitStrings && testPlatformOverride === 'ios') {
    osLabel = 'iOS';
    mobile = true;
  } else if (/android/i.test(combined)) {
    osLabel = 'Android';
    mobile = true;
  } else if (/iphone|ipad|ipod|ios/i.test(combined)) {
    osLabel = 'iOS';
    mobile = true;
  } else if (/mac|darwin|os x/i.test(combined)) {
    osLabel = 'macOS';
  } else if (/win/i.test(combined)) {
    osLabel = 'Windows';
  } else if (/linux|x11|cros/i.test(combined)) {
    osLabel = 'Linux';
  }

  if (isWeb) {
    return osLabel ? `Web (${osLabel})` : 'Web';
  }
  if (mobile) {
    return `Mobile (${osLabel})`;
  }
  return osLabel ? `Desktop (${osLabel})` : 'Desktop';
}
