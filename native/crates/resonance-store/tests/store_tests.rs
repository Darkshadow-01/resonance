#![allow(clippy::expect_used, clippy::unwrap_used)]

use resonance_domain::{Album, PinKind, QueueState};
use resonance_store::{
    load_player_queue, open_read_conn, open_write_conn, DownloadsRepo, LibraryReader, OutboxRepo,
    QueueTrackRecord, StoreWriter, WriteCommand,
};
use rusqlite::params;
use std::sync::mpsc;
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

#[test]
fn lru_eviction_respects_pin_refcounts_and_storage_cap() {
    let root = match temp_db_path("evict").parent() {
        Some(parent) => parent.join(format!("evict_{}", std::process::id())),
        None => std::env::temp_dir(),
    };
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp dir");
    let path = temp_db_path("evict");
    let conn = open_write_conn(&path).expect("open write");
    conn.execute(
        "INSERT INTO servers (id, url, username, last_active_at) VALUES ('s1', 'https://example.test', 'u', 1)",
        [],
    )
    .unwrap();
    let files = ["t1", "t2", "t3", "t4"].map(|id| root.join(format!("{id}.flac")));
    for file in &files {
        std::fs::write(file, b"audio").expect("write file");
    }
    for (idx, id) in ["t1", "t2", "t3", "t4"].iter().enumerate() {
        let file = files[idx].to_string_lossy().into_owned();
        conn.execute(
            "INSERT INTO downloads (server_id, track_id, state, part_path, final_path, downloaded_bytes, last_accessed_ms)
             VALUES ('s1', ?1, 'complete', ?2, ?2, 1000, ?3)",
            params![id, file, (idx as i64 + 1) * 10],
        )
        .unwrap();
    }
    let dl = DownloadsRepo::new(&conn);
    dl.add_pin("s1", "t1", PinKind::Album, "a1", 1).unwrap();
    dl.add_pin("s1", "t1", PinKind::Playlist, "p1", 1).unwrap();
    dl.add_pin("s1", "t2", PinKind::Album, "a1", 1).unwrap();
    dl.add_pin("s1", "t2", PinKind::Playlist, "p2", 1).unwrap();
    assert_eq!(dl.pin_count("s1", "t1").unwrap(), 2);
    assert_eq!(dl.remove_pin("s1", "t1", PinKind::Album, "a1").unwrap(), 1);
    assert_eq!(dl.pin_count("s1", "t1").unwrap(), 1);

    let candidates = dl.unpinned_lru_candidates(10).unwrap();
    let candidate_ids: Vec<&str> = candidates.iter().map(|c| c.1.as_str()).collect();
    assert_eq!(candidate_ids, vec!["t3", "t4"]);

    let summary = dl.evict_unpinned_to_cap(2500).unwrap();
    assert_eq!(summary.removed_tracks, 2);
    assert_eq!(summary.freed_bytes, 2000);
    assert!(!files[2].exists() && !files[3].exists());
    assert!(files[0].exists() && files[1].exists());
    assert_eq!(dl.list_for_server("s1").unwrap().len(), 2);

    // Releasing the album pin must not delete tracks still pinned by playlists.
    let removed = dl.release_entity_pins("s1", PinKind::Album, "a1").unwrap();
    assert_eq!(removed, 0);
    assert_eq!(dl.pin_count("s1", "t1").unwrap(), 1);
    assert_eq!(dl.pin_count("s1", "t2").unwrap(), 1);
    assert!(files[0].exists() && files[1].exists());

    // Removing the last pin for t1 deletes only t1; t2 stays pinned by p2.
    let removed = dl.release_entity_pins("s1", PinKind::Playlist, "p1").unwrap();
    assert_eq!(removed, 1);
    assert!(!files[0].exists());
    assert!(files[1].exists());
    assert_eq!(dl.pin_count("s1", "t2").unwrap(), 1);
    drop(conn);

    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn player_queue_state_and_tracks_persist_across_writer_reopen() {
    let path = temp_db_path("queue");
    let mut state = QueueState::default();
    state.set_queue(vec!["t1".into(), "t2".into(), "t3".into()], 1);
    state.toggle_shuffle(0xCAFE_BABE);
    state.cycle_repeat();
    let tracks = vec![
        QueueTrackRecord {
            track_id: "t1".into(),
            title: "One".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            cover_art_id: None,
            duration_ms: 1_000,
            path: "/music/one.flac".into(),
            hint_ext: Some("flac".into()),
            replay_gain_linear: 1.0,
        },
        QueueTrackRecord {
            track_id: "t2".into(),
            title: "Two".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            cover_art_id: Some("cover-2".into()),
            duration_ms: 2_000,
            path: "/music/two.flac".into(),
            hint_ext: Some("flac".into()),
            replay_gain_linear: 0.75,
        },
        QueueTrackRecord {
            track_id: "t3".into(),
            title: "Three".into(),
            artist: "Artist".into(),
            album: "Album".into(),
            cover_art_id: None,
            duration_ms: 3_000,
            path: "/music/three.flac".into(),
            hint_ext: None,
            replay_gain_linear: 1.0,
        },
    ];

    let writer = StoreWriter::spawn(path.clone()).expect("writer");
    let (reply, rx) = mpsc::channel();
    writer
        .send(WriteCommand::SavePlayerQueue {
            state: state.clone(),
            tracks: tracks.clone(),
            reply,
        })
        .expect("save queue");
    rx.recv().expect("reply").expect("saved");
    drop(writer);

    let conn = open_read_conn(&path).expect("read");
    let loaded = load_player_queue(&conn)
        .expect("load queue")
        .expect("queue row present");
    assert_eq!(loaded.state, state);
    let mut loaded_tracks = loaded.tracks;
    loaded_tracks.sort_by(|a, b| a.track_id.cmp(&b.track_id));
    assert_eq!(loaded_tracks, tracks);
    drop(conn);

    state.advance_next();
    state.cycle_repeat();
    let writer = StoreWriter::spawn(path.clone()).expect("writer reopen");
    let (reply, rx) = mpsc::channel();
    writer
        .send(WriteCommand::SavePlayerQueueState {
            state: state.clone(),
            reply,
        })
        .expect("save state");
    rx.recv().expect("reply").expect("saved state");
    drop(writer);

    let conn = open_read_conn(&path).expect("read again");
    let updated = load_player_queue(&conn)
        .expect("load again")
        .expect("queue present");
    assert_eq!(updated.state, state);
    assert_eq!(updated.tracks.len(), 3);
    drop(conn);

    let _ = std::fs::remove_file(path);
}
