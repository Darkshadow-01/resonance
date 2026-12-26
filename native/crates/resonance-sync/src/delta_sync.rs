use crate::subsonic::{AuthCredentials, SubsonicClient};
use resonance_domain::{Album, AppResult, Artist, AudioCodec, ReplayGainMetadata, Track};
use resonance_store::{StoreWriter, WriteCommand};
use std::sync::mpsc;
use std::time::Duration;

const SYNC_BATCH_ROWS: usize = 300;
const YIELD_BETWEEN_BATCHES_MS: u64 = 5;

#[derive(Debug, Clone)]
pub struct SyncProgress {
    pub phase: &'static str,
    pub completed: u64,
    pub total: u64,
}

/// Batched delta sync engine. Commits 300 rows per SQLite transaction then yields
/// briefly so concurrent WAL readers remain <2 ms during a 50k-track import.
pub struct DeltaSyncEngine<'a> {
    client: &'a SubsonicClient,
    writer: &'a StoreWriter,
}

impl<'a> DeltaSyncEngine<'a> {
    pub fn new(client: &'a SubsonicClient, writer: &'a StoreWriter) -> Self {
        Self { client, writer }
    }

    pub async fn sync_artists(&self, server_id: &str, creds: &AuthCredentials) -> AppResult<u64> {
        let sr = self.client.get_json(creds, "getArtists", &[]).await?;
        let mut parsed = Vec::new();

        if let Some(indexes) = sr
            .get("artists")
            .and_then(|a| a.get("index"))
            .and_then(|i| i.as_array())
        {
            for idx in indexes {
                if let Some(items) = idx.get("artist").and_then(|a| a.as_array()) {
                    for a in items {
                        let Some(id) = a.get("id").and_then(|v| v.as_str()) else {
                            continue;
                        };
                        parsed.push(Artist {
                            id: id.to_string(),
                            server_id: server_id.to_string(),
                            name: a.get("name").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
                            album_count: a.get("albumCount").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                            cover_art_id: a.get("coverArt").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                            starred_at_ms: None,
                        });
                    }
                }
            }
        }

        let total = parsed.len() as u64;
        for chunk in parsed.chunks(SYNC_BATCH_ROWS) {
            let (tx, rx) = mpsc::channel();
            self.writer.send(WriteCommand::UpsertArtistsBatch {
                artists: chunk.to_vec(),
                reply: tx,
            })?;
            let _ = rx.recv();
            tokio::time::sleep(Duration::from_millis(YIELD_BETWEEN_BATCHES_MS)).await;
        }
        Ok(total)
    }

    pub async fn sync_albums_page(
        &self,
        server_id: &str,
        creds: &AuthCredentials,
        offset: usize,
        size: usize,
    ) -> AppResult<Vec<Album>> {
        let off_s = offset.to_string();
        let size_s = size.to_string();
        let sr = self
            .client
            .get_json(
                creds,
                "getAlbumList2",
                &[
                    ("type", "alphabeticalByName"),
                    ("offset", &off_s),
                    ("size", &size_s),
                ],
            )
            .await?;

        let mut albums = Vec::new();
        if let Some(items) = sr
            .get("albumList2")
            .and_then(|a| a.get("album"))
            .and_then(|i| i.as_array())
        {
            for al in items {
                let Some(id) = al.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                albums.push(Album {
                    id: id.to_string(),
                    server_id: server_id.to_string(),
                    name: al.get("name").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
                    artist: al.get("artist").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
                    artist_id: al.get("artistId").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                    year: al.get("year").and_then(|v| v.as_i64()).map(|y| y as i32),
                    genre: al.get("genre").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                    track_count: al.get("songCount").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
                    duration_ms: al.get("duration").and_then(|v| v.as_u64()).unwrap_or(0) * 1_000,
                    cover_art_id: al.get("coverArt").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                    starred_at_ms: None,
                    created_at_ms: 0,
                });
            }
        }

        if !albums.is_empty() {
            let (tx, rx) = mpsc::channel();
            self.writer.send(WriteCommand::UpsertAlbumsBatch {
                albums: albums.clone(),
                reply: tx,
            })?;
            let _ = rx.recv();
        }
        Ok(albums)
    }

    /// Syncs all tracks for one album including codec hi-res metadata and ReplayGain tags.
    pub async fn sync_album_tracks(
        &self,
        server_id: &str,
        creds: &AuthCredentials,
        album_id: &str,
    ) -> AppResult<u64> {
        let sr = self
            .client
            .get_json(creds, "getAlbum", &[("id", album_id)])
            .await?;

        let mut tracks = Vec::new();
        if let Some(songs) = sr
            .get("album")
            .and_then(|a| a.get("song"))
            .and_then(|s| s.as_array())
        {
            for s in songs {
                let Some(id) = s.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let suffix = s.get("suffix").and_then(|v| v.as_str()).unwrap_or("");
                let rg_obj = s.get("replayGain");
                tracks.push(Track {
                    id: id.to_string(),
                    server_id: server_id.to_string(),
                    title: s.get("title").and_then(|v| v.as_str()).unwrap_or("Untitled").to_string(),
                    artist: s.get("artist").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string(),
                    artist_id: s.get("artistId").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                    album: s.get("album").and_then(|v| v.as_str()).unwrap_or("").to_string(),
                    album_id: Some(album_id.to_string()),
                    track_number: s.get("track").and_then(|v| v.as_u64()).map(|v| v as u32),
                    disc_number: s.get("discNumber").and_then(|v| v.as_u64()).map(|v| v as u32),
                    year: s.get("year").and_then(|v| v.as_i64()).map(|v| v as i32),
                    genre: s.get("genre").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                    duration_ms: s.get("duration").and_then(|v| v.as_u64()).unwrap_or(0) * 1_000,
                    cover_art_id: s.get("coverArt").and_then(|v| v.as_str()).map(ToOwned::to_owned),
                    codec: AudioCodec::from_suffix(suffix),
                    bitrate_kbps: s.get("bitRate").and_then(|v| v.as_u64()).map(|v| v as u32),
                    sample_rate_hz: s.get("samplingRate").and_then(|v| v.as_u64()).map(|v| v as u32),
                    bit_depth: s.get("bitDepth").and_then(|v| v.as_u64()).map(|v| v as u8),
                    channels: s.get("channelCount").and_then(|v| v.as_u64()).map(|v| v as u8),
                    file_size_bytes: s.get("size").and_then(|v| v.as_u64()),
                    starred_at_ms: None,
                    rating: s.get("userRating").and_then(|v| v.as_u64()).map(|v| v as u8),
                    replay_gain: ReplayGainMetadata {
                        track_gain_db: rg_obj.and_then(|r| r.get("trackGain")).and_then(|v| v.as_f64()).map(|v| v as f32),
                        track_peak: rg_obj.and_then(|r| r.get("trackPeak")).and_then(|v| v.as_f64()).map(|v| v as f32),
                        album_gain_db: rg_obj.and_then(|r| r.get("albumGain")).and_then(|v| v.as_f64()).map(|v| v as f32),
                        album_peak: rg_obj.and_then(|r| r.get("albumPeak")).and_then(|v| v.as_f64()).map(|v| v as f32),
                    },
                });
            }
        }

        let total = tracks.len() as u64;
        for chunk in tracks.chunks(SYNC_BATCH_ROWS) {
            let (tx, rx) = mpsc::channel();
            self.writer.send(WriteCommand::UpsertTracksBatch {
                tracks: chunk.to_vec(),
                reply: tx,
            })?;
            let _ = rx.recv();
            tokio::time::sleep(Duration::from_millis(YIELD_BETWEEN_BATCHES_MS)).await;
        }
        Ok(total)
    }
}
