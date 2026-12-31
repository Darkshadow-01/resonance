/**
 * Host classification + cleartext-HTTP login policy.
 *
 * The privacy default is "public HTTP is refused, private HTTP needs one
 * per-server acknowledgement". Both halves of that sentence need the same
 * answer to "what kind of host is this?", so the classification lives here —
 * one pure, unit-tested helper — instead of being re-derived at each call
 * site (the previous inline `isPrivateHost` in the login route was exactly
 * that: a second, quietly diverging copy).
 *
 * Classification is by *routability*, not by what the user typed:
 *   - loopback  — this machine (localhost, 127.0.0.0/8, ::1)
 *   - private   — LAN-routable only (RFC1918, link-local, ULA) and
 *                 non-public name suffixes (mDNS / private DNS: .local, .lan,
 *                 .internal, .home.arpa) — these can never be reached over
 *                 the public internet, so a cleartext login stays on the LAN.
 *   - public    — everything else, including plain hostnames
 *                 (myserver.example.com) and public IPs. Fail-closed: an
 *                 unparseable or empty input classifies as public.
 */

export type HostClass = 'loopback' | 'private' | 'public';

/** What the login form may do with a given URL. */
export type HttpLoginPolicy =
  /** Not cleartext (https://) — no acknowledgement needed. */
  | 'allow'
  /** Cleartext on a loopback/LAN host — needs the per-server acknowledgement. */
  | 'acknowledge'
  /** Cleartext on a public host while Require HTTPS is on — refuse. */
  | 'block';

/** mDNS / private-DNS suffixes: resolvable only on the local network. */
const LAN_SUFFIXES = ['.local', '.lan', '.internal', '.home.arpa'];

/**
 * Best-effort hostname extraction that accepts either a full URL or a bare
 * host (with or without port/brackets), because callers hold both shapes.
 *
 * The scheme is lowercased and trimmed before anything else is looked at, so
 * `HTTP://Host`, ` http://host`, and `Http://host` classify identically — a
 * case trick must not be able to walk a host into the "private" bucket.
 */
export function hostnameOf(input: string): string {
  let s = input.trim().toLowerCase();
  if (!s) return '';

  const scheme = s.match(/^[a-z][a-z0-9+.-]*:\/\//);
  if (scheme) s = s.slice(scheme[0].length);

  const at = s.lastIndexOf('@');
  if (at >= 0) s = s.slice(at + 1);

  // Path / query / fragment never belong to the host.
  const cut = s.search(/[/?#]/);
  if (cut >= 0) s = s.slice(0, cut);

  // `[::1]:8080` — keep the literal, drop the brackets.
  if (s.startsWith('[')) {
    const end = s.indexOf(']');
    return end > 0 ? s.slice(1, end) : s.slice(1);
  }

  // `host:port` — but a bare IPv6 literal has two+ colons and no port to
  // strip (`::1` must not become `1`).
  if ((s.match(/:/g) ?? []).length === 1) {
    const colon = s.lastIndexOf(':');
    if (/^\d+$/.test(s.slice(colon + 1))) s = s.slice(0, colon);
  }

  return s;
}

/** Classify a URL or bare hostname. Unparseable input classifies as public (fail closed). */
export function classifyHost(input: string): HostClass {
  const host = hostnameOf(input);
  if (!host) return 'public';

  // IPv6 literal.
  if (host.includes(':')) {
    if (host === '::1' || host === '0:0:0:0:0:0:0:1') return 'loopback';
    // Unique-local address space, fc00::/7 (the fd00::/8 half is what ships
    // in practice as `fdxx:`).
    if (/^f[cd][0-9a-f]{2}:/.test(host)) return 'private';
    return 'public';
  }

  // Dotted quad.
  const parts = host.split('.');
  if (parts.length === 4 && parts.every((p) => /^\d{1,3}$/.test(p) && Number(p) <= 255)) {
    const first = Number(parts[0]);
    const second = Number(parts[1]);
    if (first === 127) return 'loopback';
    if (first === 10) return 'private';
    if (first === 192 && second === 168) return 'private';
    if (first === 172 && second >= 16 && second <= 31) return 'private';
    if (first === 169 && second === 254) return 'private';
    return 'public';
  }

  if (host === 'localhost' || host.endsWith('.localhost')) return 'loopback';
  if (LAN_SUFFIXES.some((suffix) => host.endsWith(suffix))) return 'private';
  return 'public';
}

/**
 * The login gate's decision for one URL under the current Require-HTTPS
 * setting (default ON):
 *
 *   https://                      → allow
 *   http:// loopback / LAN        → acknowledge (persisted per server)
 *   http:// public + requireHttps → block
 *   http:// public, require off   → acknowledge (typed-hostname confirm)
 */
export function httpLoginPolicy(url: string, requireHttps: boolean): HttpLoginPolicy {
  let parsed: URL;
  try {
    parsed = new URL(url.trim());
  } catch {
    // Unparseable input is not this function's to accept — fail closed.
    return 'block';
  }
  const protocol = parsed.protocol.toLowerCase();
  if ((protocol !== 'http:' && protocol !== 'https:') || !parsed.hostname) return 'block';
  if (protocol === 'https:') return 'allow';
  if (classifyHost(url) === 'public') return requireHttps ? 'block' : 'acknowledge';
  return 'acknowledge';
}
