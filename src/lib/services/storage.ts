/**
 * Tiny localStorage adapter: absence (SSR/tests), malformed values and quota
 * failures become the caller's fallback instead of `typeof`/try-catch noise.
 * Keys stay explicit at each typed preference entry point.
 */
function storage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

export function read<T>(key: string, decode: (raw: string) => T, fallback: T): T {
  const store = storage();
  if (!store) return fallback;
  try {
    const raw = store.getItem(key);
    return raw === null ? fallback : decode(raw);
  } catch {
    return fallback;
  }
}

/** Write a value, or remove the key when `value` is null. */
export function write(key: string, value: string | null): boolean {
  const store = storage();
  if (!store) return false;
  try {
    if (value === null) store.removeItem(key);
    else store.setItem(key, value);
    return true;
  } catch {
    // SSR/private mode/quota — preferences are best-effort.
    return false;
  }
}
