#![allow(clippy::expect_used, clippy::unwrap_used)]

use resonance_domain::{Album, PinKind};
use resonance_store::{open_read_conn, open_write_conn, DownloadsRepo, LibraryReader, OutboxRepo};
use rusqlite::params;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_db_path(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    std::env::temp_dir().join(format!("resonance_{tag}_{nanos}.sqlite"))
}

#[test]
fn wal_keyset_pagination_and_pin_protected_lru() {
    let path = temp_db_path("store");
    let conn = open_write_conn(&path).expect("open write");
    conn.execute(
        "INSERT INTO servers (id, url, username, last_active_at) VALUES ('s1', 'https://example.test', 'u', 1)",
        [],
    )
    .unwrap();

    for i in 0..5 {
        let al = Album {
            id: format!("a-{i}"),
            server_id: "s1".into(),
            name: format!("Album {i}"),
            artist: "Artist".into(),
            artist_id: None,
            year: Some(2024),
            genre: None,
            track_count: 1,
            duration_ms: 1000,
            cover_art_id: None,
            starred_at_ms: None,
            created_at_ms: i as i64,
        };
        conn.execute(
            "INSERT INTO albums (id, server_id, name, sort_name, artist, track_count, duration_ms, created_at_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![al.id, al.server_id, al.name, al.name.to_lowercase(), al.artist, al.track_count, al.duration_ms as i64, al.created_at_ms],
        )
        .unwrap();
    }

    // Track t1 is pinned; track t2 is unpinned and eligible for LRU eviction.
    conn.execute(
        "INSERT INTO downloads (server_id, track_id, state, part_path, final_path, downloaded_bytes, last_accessed_ms)
         VALUES ('s1', 't1', 'complete', '/p/1.part', '/f/1.flac', 1000, 10),
                ('s1', 't2', 'complete', '/p/2.part', '/f/2.flac', 2000, 20)",
        [],
    )
    .unwrap();
    let dl = DownloadsRepo::new(&conn);
    dl.add_pin("s1", "t1", PinKind::Album, "a-0", 1).unwrap();
    let evict = dl.unpinned_lru_candidates(10).unwrap();
    assert_eq!(evict.len(), 1);
    assert_eq!(evict[0].1, "t2");

    let outbox = OutboxRepo::new(&conn);
    outbox.enqueue("s1", "star", "{\"id\":\"t1\"}", 100).unwrap();
    let due = outbox.fetch_due("s1", 100, 10).unwrap();
    assert_eq!(due.len(), 1);
    outbox.complete(due[0].seq).unwrap();
    assert!(outbox.fetch_due("s1", 100, 10).unwrap().is_empty());

    let reader_conn = open_read_conn(&path).expect("open read");
    let reader = LibraryReader::new(&reader_conn);
    let page1 = reader.albums_page("s1", 3, None).unwrap();
    assert_eq!(page1.items.len(), 3);
    assert!(page1.next_cursor.is_some());
    let page2 = reader.albums_page("s1", 3, page1.next_cursor.as_ref()).unwrap();
    assert_eq!(page2.items.len(), 2);
    assert!(page2.next_cursor.is_none());

    let _ = std::fs::remove_file(path);
}
