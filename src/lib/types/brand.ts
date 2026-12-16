declare const __brand: unique symbol;

/** Nominal branding helper so IDs from different domains cannot be conflated. */
export type Brand<T, B extends string> = T & { readonly [__brand]: B };

export type TrackId = Brand<string, 'TrackId'>;
export type AlbumId = Brand<string, 'AlbumId'>;
export type ArtistId = Brand<string, 'ArtistId'>;
export type PlaylistId = Brand<string, 'PlaylistId'>;
export type ServerId = Brand<string, 'ServerId'>;

export function isNonEmptyId(value: string | null | undefined): value is string {
  return typeof value === 'string' && value.trim().length > 0;
}

export function asTrackId(id: string): TrackId {
  if (!isNonEmptyId(id)) {
    throw new RangeError('TrackId must be a non-empty string');
  }
  return id as TrackId;
}

export function asAlbumId(id: string): AlbumId {
  if (!isNonEmptyId(id)) {
    throw new RangeError('AlbumId must be a non-empty string');
  }
  return id as AlbumId;
}

export function asArtistId(id: string): ArtistId {
  if (!isNonEmptyId(id)) {
    throw new RangeError('ArtistId must be a non-empty string');
  }
  return id as ArtistId;
}

export function asPlaylistId(id: string): PlaylistId {
  if (!isNonEmptyId(id)) {
    throw new RangeError('PlaylistId must be a non-empty string');
  }
  return id as PlaylistId;
}

export function asServerId(id: string): ServerId {
  if (!isNonEmptyId(id)) {
    throw new RangeError('ServerId must be a non-empty string');
  }
  return id as ServerId;
}

export function parseTrackId(id: string | null | undefined): TrackId | null {
  return isNonEmptyId(id) ? (id as TrackId) : null;
}

export function parseAlbumId(id: string | null | undefined): AlbumId | null {
  return isNonEmptyId(id) ? (id as AlbumId) : null;
}

export function parseArtistId(id: string | null | undefined): ArtistId | null {
  return isNonEmptyId(id) ? (id as ArtistId) : null;
}

export function parsePlaylistId(id: string | null | undefined): PlaylistId | null {
  return isNonEmptyId(id) ? (id as PlaylistId) : null;
}
