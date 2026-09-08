import { SubsonicResponseEnvelopeSchema } from '../types/domain';

export class SubsonicError extends Error {
  code?: number;
  constructor(message: string, code?: number) {
    super(message);
    this.name = 'SubsonicError';
    this.code = code;
  }
}

/**
 * Builds the common query parameters for a Subsonic API request.
 */
export function buildSubsonicUrl(
  serverUrl: string,
  endpoint: string,
  username: string,
  token: string,
  salt: string,
): URL {
  // Trim trailing slash from serverUrl
  const baseUrl = serverUrl.replace(/\/$/, '');

  // Make sure endpoint starts with /rest/
  const path = endpoint.startsWith('/rest/') ? endpoint : `/rest/${endpoint}`;

  const url = new URL(`${baseUrl}${path}`);

  // Add required auth params
  url.searchParams.set('u', username);
  url.searchParams.set('t', token);
  url.searchParams.set('s', salt);
  url.searchParams.set('v', '1.16.1');
  url.searchParams.set('c', 'resonance');
  url.searchParams.set('f', 'json');

  return url;
}

/**
 * Ping the server to verify connectivity and credentials.
 */
export async function pingServer(
  serverUrl: string,
  username: string,
  token: string,
  salt: string,
): Promise<boolean> {
  const url = buildSubsonicUrl(serverUrl, 'ping', username, token, salt);

  try {
    const response = await fetch(url.toString());
    if (!response.ok) {
      throw new SubsonicError(`HTTP Error: ${response.status} ${response.statusText}`);
    }

    const data = await response.json();

    // Parse using Zod
    const parsed = SubsonicResponseEnvelopeSchema.parse(data);
    const result = parsed['subsonic-response'];

    if (result.status === 'failed') {
      throw new SubsonicError(result.error?.message || 'Authentication failed', result.error?.code);
    }

    return true;
  } catch (error: unknown) {
    if (error instanceof SubsonicError) {
      throw error;
    }
    // ZodError or network error
    const msg = error instanceof Error ? error.message : String(error);
    throw new SubsonicError(`Failed to ping server: ${msg}`);
  }
}
