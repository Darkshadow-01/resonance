//! The probe: the core, headless, answering one question.
//!
//! This is the live counterpart of `core/tests/sync_then_list.rs`. It opens
//! the core, connects to a real Subsonic server, syncs, and prints what the
//! server has — in a process that has never heard of Tauri.
//!
//! ```text
//! cargo run -p resonance-core --bin probe -- albums [--limit N] [--offset N] [--json]
//! ```
//!
//! | | |
//! |---|---|
//! | input  | `RESONANCE_SERVER_URL`, `RESONANCE_USERNAME`, `RESONANCE_PASSWORD`, `RESONANCE_DB` (optional) |
//! | output | one line per album, or `--json` for one JSON object per album |
//! | exit   | `0` success · `1` error, on stderr · `2` usage error |
//!
//! **It never prints a credential.** The password, the derived token, the
//! salt and the credentialed URL are all secrets, and an error message that
//! happened to carry one would put it in a terminal, a CI log and a bug
//! report. Every message that leaves this binary goes through `scrub`.

use std::process::ExitCode;

use resonance_core::core::{Core, CorePaths};

const USAGE: &str = "usage: probe albums [--limit N] [--offset N] [--json]";

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(ProbeError::Usage(message)) => {
            eprintln!("{message}");
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
        Err(ProbeError::Failed(message)) => {
            eprintln!("probe: {message}");
            ExitCode::FAILURE
        }
    }
}

enum ProbeError {
    Usage(String),
    Failed(String),
}

async fn run() -> Result<(), ProbeError> {
    let mut args = std::env::args().skip(1);
    let Some(command) = args.next() else {
        return Err(ProbeError::Usage("no command given".into()));
    };
    if command != "albums" {
        return Err(ProbeError::Usage(format!("unknown command {command:?}")));
    }

    let mut limit: Option<u64> = None;
    let mut offset: Option<u64> = None;
    let mut as_json = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => as_json = true,
            "--limit" => {
                limit = Some(parse_number(args.next())?);
            }
            "--offset" => {
                offset = Some(parse_number(args.next())?);
            }
            other => return Err(ProbeError::Usage(format!("unknown argument {other:?}"))),
        }
    }

    let server_url = required_env("RESONANCE_SERVER_URL")?;
    let username = required_env("RESONANCE_USERNAME")?;
    let password = required_env("RESONANCE_PASSWORD")?;

    // The database: a temp directory unless one is named. A probe run must
    // not scribble on the user's real library.
    let db_path = match std::env::var("RESONANCE_DB") {
        Ok(path) => std::path::PathBuf::from(path),
        Err(_) => std::env::temp_dir().join(format!("resonance-probe-{}", std::process::id())),
    };

    let core = Core::open(CorePaths::new(&db_path))
        .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;

    core.connect(&server_url, &username, &password)
        .await
        .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;

    core.sync_all()
        .await
        .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;

    let albums = core
        .albums(limit, offset)
        .await
        .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;

    for album in &albums {
        if as_json {
            let line = serde_json::json!({
                "id": album.id,
                "title": album.name,
                "artist": album.artist,
                "year": album.year,
                "trackCount": album.song_count,
            });
            println!("{line}");
        } else {
            let year = album.year.map(|y| y.to_string()).unwrap_or_default();
            let tracks = album
                .song_count
                .map(|c| format!("{c} tracks"))
                .unwrap_or_default();
            println!(
                "{:<8} {:<40} {:<24} {:<6} {}",
                album.id, album.name, album.artist, year, tracks
            );
        }
    }

    eprintln!("probe: {} albums", albums.len());
    Ok(())
}

fn required_env(name: &str) -> Result<String, ProbeError> {
    std::env::var(name).map_err(|_| ProbeError::Usage(format!("{name} is not set")))
}

fn parse_number(value: Option<String>) -> Result<u64, ProbeError> {
    value
        .ok_or_else(|| ProbeError::Usage("a number was expected".into()))?
        .parse::<u64>()
        .map_err(|_| ProbeError::Usage("a number was expected".into()))
}

/// Remove anything that could carry a credential.
///
/// The Subsonic API signs every request in the query string (`u`, `t`, `s`),
/// so a URL in an error message is a credential. The password is never in a
/// message at all, but the token is.
fn scrub(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for part in message.split_whitespace() {
        if part.contains("/rest/") || part.contains("u=") || part.contains("t=") {
            out.push_str("<redacted-url>");
        } else {
            out.push_str(part);
            out.push(' ');
        }
    }
    out.trim().to_string()
}
