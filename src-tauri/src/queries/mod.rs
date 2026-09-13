mod albums;
mod artists;
mod playlists;
mod search;
mod tracks;

pub use albums::*;
pub use artists::*;
pub use playlists::*;
pub use search::*;
pub use tracks::*;

use crate::db::DbState;
use crate::error::AppResult;
use serde::Serialize;
use tauri::State;

use self::albums::map_album;
use self::artists::map_artist;
use self::tracks::map_track;

#[derive(Serialize, Debug)]
pub struct EntityResults {
    pub artists: Vec<artists::ArtistRow>,
    pub albums: Vec<albums::AlbumRow>,
    pub tracks: Vec<tracks::TrackRow>,
}

#[tauri::command]
pub fn get_starred(db_state: State<'_, DbState>) -> AppResult<EntityResults> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;

    let mut stmt = conn.prepare(
        "SELECT id, name, album_count, cover_art, starred FROM artists WHERE starred IS NOT NULL ORDER BY starred DESC",
    )?;
    let artists = stmt
        .query_map([], map_artist)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums WHERE starred IS NOT NULL ORDER BY starred DESC",
    )?;
    let albums = stmt
        .query_map([], map_album)?
        .collect::<Result<Vec<_>, _>>()?;

    let mut stmt = conn.prepare(
        "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred
         FROM tracks WHERE starred IS NOT NULL ORDER BY starred DESC",
    )?;
    let tracks = stmt
        .query_map([], map_track)?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(EntityResults {
        artists,
        albums,
        tracks,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    fn seed_all(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-2', 'Björk', 5);
             INSERT OR IGNORE INTO albums (id, name, artist, artist_id, song_count, year, genre, created, starred)
             VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1', 12, 1997, 'Alt Rock', '2024-01-01', '2024-01-01');
             INSERT INTO tracks (id, title, album, artist, track, duration, album_id, artist_id, starred)
             VALUES ('tr-1', 'Paranoid Android', 'OK Computer', 'Radiohead', 2, 382, 'al-1', 'ar-1', '2024-01-01');
             INSERT INTO tracks (id, title, album, artist, track, duration, album_id, artist_id)
             VALUES ('tr-2', 'Let Down', 'OK Computer', 'Radiohead', 5, 298, 'al-1', 'ar-1');",
        ).unwrap();
    }

    #[test]
    fn get_starred_returns_only_starred() {
        let conn = db::in_memory_db();
        seed_all(&conn);
        let mut stmt = conn
            .prepare("SELECT id, name, album_count, cover_art, starred FROM artists WHERE starred IS NOT NULL ORDER BY starred DESC")
            .unwrap();
        let rows: Vec<artists::ArtistRow> = stmt
            .query_map([], map_artist)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "ar-1");
    }
}
