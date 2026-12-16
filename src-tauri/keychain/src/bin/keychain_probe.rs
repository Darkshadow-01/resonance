//! The native flow, end to end, with no Tauri in the process.
//!
//! `keychain-probe` is the companion to the core's `probe`: the core's probe
//! proves the domain (connect, sync, query) with credentials from the
//! environment, and this one proves the *whole* native path — log in, keep
//! the credentials in the OS keychain, and pick them up again in a later
//! run, which is what a native shell does and what the Tauri app cannot
//! yet.
//!
//! ```text
//! cargo run -p resonance-keychain --bin keychain-probe -- login
//! cargo run -p resonance-keychain --bin keychain-probe -- servers
//! cargo run -p resonance-keychain --bin keychain-probe -- restore <server-id>
//! cargo run -p resonance-keychain --bin keychain-probe -- logout <server-id>
//! ```
//!
//! It never prints a credential: the token and the salt are the stored
//! secret, and every message that leaves this binary goes through `scrub`.

use std::process::ExitCode;

use resonance_core::core::{Core, CorePaths};
use resonance_core::credentials::CredentialStore;
use resonance_keychain::KeychainStore;

const USAGE: &str = "usage: keychain-probe <login|servers|restore|logout> [server-id]";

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
            eprintln!("keychain-probe: {message}");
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

    let store = KeychainStore::shared();
    let db_path =
        std::env::temp_dir().join(format!("resonance-keychain-probe-{}", std::process::id()));
    let core = Core::open(CorePaths::new(&db_path))
        .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;

    match command.as_str() {
        "login" => {
            let server_url = required_env("RESONANCE_SERVER_URL")?;
            let username = required_env("RESONANCE_USERNAME")?;
            let password = required_env("RESONANCE_PASSWORD")?;
            let allow_insecure = std::env::var("RESONANCE_ALLOW_INSECURE").is_ok();

            let stored = core
                .connect_and_store(&store, &server_url, &username, &password, allow_insecure)
                .await
                .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;

            println!("stored {}", stored.id);
            println!("  server   {}", stored.server_url);
            println!("  username {}", stored.username);
            println!("the password was used to derive the token and was not stored");
            Ok(())
        }
        "servers" => {
            let servers = store
                .list()
                .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;
            if servers.is_empty() {
                println!("no stored servers");
            }
            for server in servers {
                println!("{}  {}  {}", server.id, server.server_url, server.username);
            }
            Ok(())
        }
        "restore" => {
            let id = args
                .next()
                .ok_or_else(|| ProbeError::Usage("restore needs a server id".into()))?;
            let auth = core
                .restore(&store, &id)
                .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;
            println!("restored {}", auth.server_id());
            println!("  server   {}", auth.server_url);
            println!("  username {}", auth.username);
            println!("the token was never printed");
            Ok(())
        }
        "logout" => {
            let id = args
                .next()
                .ok_or_else(|| ProbeError::Usage("logout needs a server id".into()))?;
            store
                .remove(&id)
                .map_err(|e| ProbeError::Failed(scrub(&e.to_string())))?;
            println!("removed {id}");
            Ok(())
        }
        other => Err(ProbeError::Usage(format!("unknown command {other:?}"))),
    }
}

fn required_env(name: &str) -> Result<String, ProbeError> {
    std::env::var(name).map_err(|_| ProbeError::Usage(format!("{name} is not set")))
}

/// Remove anything that could carry a credential.
///
/// The token is a credential, and the salt with it; neither is ever printed.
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
