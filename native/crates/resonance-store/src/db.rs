use resonance_domain::{AppError, AppResult, ErrorCode};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};

const MIGRATION_0001: &str = include_str!("../migrations/0001_initial.sql");
const MIGRATION_0002: &str = include_str!("../migrations/0002_player_queue.sql");
const MIGRATION_0003: &str = include_str!("../migrations/0003_outbox_state.sql");
const MIGRATION_0004: &str = include_str!("../migrations/0004_security_and_settings.sql");
const MIGRATION_0005: &str = include_str!("../migrations/0005_remote_queue.sql");
const MIGRATION_0006: &str = include_str!("../migrations/0006_track_checksum.sql");

#[derive(Debug, Clone)]
pub struct StorePaths {
    pub db_path: PathBuf,
    pub downloads_dir: PathBuf,
    pub covers_dir: PathBuf,
}

pub fn open_write_conn(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(path).map_err(map_db_err)?;
    apply_pragmas(&conn, true)?;
    run_migrations(&conn)?;
    Ok(conn)
}

pub fn open_read_conn(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(map_db_err)?;
    apply_pragmas(&conn, false)?;
    Ok(conn)
}

fn apply_pragmas(conn: &Connection, writable: bool) -> AppResult<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA mmap_size = 67108864;
         PRAGMA cache_size = -16000;
         PRAGMA temp_store = MEMORY;
         PRAGMA busy_timeout = 3000;",
    )
    .map_err(map_db_err)?;
    if writable {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )
        .map_err(map_db_err)?;
    }
    Ok(())
}

fn run_migrations(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(MIGRATION_0001).map_err(map_db_err)?;
    conn.execute_batch(MIGRATION_0002).map_err(map_db_err)?;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    conn.execute(
        "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (1, ?1)",
        [now_ms],
    )
    .map_err(map_db_err)?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (2, ?1)",
        [now_ms],
    )
    .map_err(map_db_err)?;
    for (version, migration) in [
        (3_i64, MIGRATION_0003),
        (4_i64, MIGRATION_0004),
        (5_i64, MIGRATION_0005),
        (6_i64, MIGRATION_0006),
    ] {
        let applied: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM schema_migrations WHERE version = ?1)",
                [version],
                |row| row.get(0),
            )
            .map_err(map_db_err)?;
        if !applied {
            conn.execute_batch(migration).map_err(map_db_err)?;
            conn.execute(
                "INSERT OR IGNORE INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                [version, now_ms],
            )
            .map_err(map_db_err)?;
        }
    }
    Ok(())
}

pub fn map_db_err(err: rusqlite::Error) -> AppError {
    AppError::new(ErrorCode::Storage, format!("sqlite error: {err}"), true)
}
