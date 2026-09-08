import { buildSubsonicUrl } from './subsonic';

export interface AuthCredentials {
  serverUrl: string | null;
  username: string | null;
  token: string | null;
  salt: string | null;
}

export function getCoverArtUrl(
  auth: AuthCredentials,
  coverArt: string | null,
  size = '300',
): string | null {
  if (!coverArt || !auth.serverUrl || !auth.username || !auth.token || !auth.salt) return null;
  const url = buildSubsonicUrl(auth.serverUrl, 'getCoverArt', auth.username, auth.token, auth.salt);
  url.searchParams.set('id', coverArt);
  url.searchParams.set('size', size);
  return url.toString();
}

export function handleImageError(e: Event) {
  const img = e.currentTarget as HTMLImageElement;
  img.style.display = 'none';
}
