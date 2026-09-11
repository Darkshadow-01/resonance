export interface ArtistRow {
  id: string;
  name: string;
  album_count: number | null;
  cover_art: string | null;
  starred: string | null;
}

export interface AlbumRow {
  id: string;
  name: string;
  artist: string;
  artist_id: string;
  song_count: number | null;
  duration: number | null;
  created: string | null;
  cover_art: string | null;
  year: number | null;
  genre: string | null;
  starred: string | null;
}

export interface TrackRow {
  id: string;
  title: string;
  album: string | null;
  artist: string | null;
  track: number | null;
  year: number | null;
  genre: string | null;
  cover_art: string | null;
  size: number | null;
  duration: number;
  bit_rate: number | null;
  path: string | null;
  album_id: string | null;
  artist_id: string | null;
  starred: string | null;
}

export interface PlaylistRow {
  id: string;
  name: string;
  comment: string | null;
  owner: string | null;
  song_count: number | null;
  duration: number | null;
  created: string | null;
  cover_art: string | null;
}

export interface SearchResults {
  artists: ArtistRow[];
  albums: AlbumRow[];
  tracks: TrackRow[];
}

export interface StarredResults {
  artists: ArtistRow[];
  albums: AlbumRow[];
  tracks: TrackRow[];
}

export interface QueuedTrackDto {
  id: string;
  url: string;
  title: string;
  artist: string;
  duration: number;
  cover_art: string | null;
  starred: string | null;
}

export interface QueueState {
  tracks: QueuedTrackDto[];
  index: number;
  shuffle: boolean;
  repeat_mode: string;
}
