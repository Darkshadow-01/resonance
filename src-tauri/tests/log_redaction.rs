//! Rust-side redaction guard (the Day-3 hardening plan: "a Rust-side redaction
//! test … the guard today is a frontend convention").
//!
//! The frontend has `raw-error-audit.test.ts`; the Rust side had nothing, so
//! "no log line may carry a credential" was a habit rather than a gate. This
//! scanner reads every `.rs` file under `src/` and, for each `tracing` macro
//! invocation, inspects the **whole invocation** — not merely the line the
//! macro opens on — for the two ways a credential can leak into a log:
//!
//!   1. a credential identifier (`password`, `passwd`, `token`, `salt`,
//!      `secret`, `api_key`) anywhere in the call; and
//!   2. an inline Subsonic query fragment (`"u=`, `?u=`, `&t=`, `&s=`, `&p=`),
//!      which is how a minted URL's parameters would be formatted into one.
//!
//! Prose is not a leak, and the word `credential` is deliberately **not** a
//! token because of it: `"stripped credential URLs from persisted queue"` names
//! the problem without carrying a value. If this test fails, do not add an
//! allowlist — remove the value from the log call, or log a redacted form.
//!
//! The companion test pins the release logging posture: the code default is
//! `warn` (so `RUST_LOG` must be set *deliberately* to see more), and there is
//! no log file to rotate or mask because output goes to stdout only.

// A test target is all test code: panicking on a broken expectation is the
// point, and the workspace lints (which are about production paths) are not.
#![allow(clippy::panic, clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

/// Identifiers that, inside a log call, mean a credential could be logged.
const CREDENTIAL_IDENTIFIERS: [&str; 6] =
    ["password", "passwd", "token", "salt", "secret", "api_key"];

/// Subsonic query-parameter fragments (`u`/`t`/`s`/`p`), each with the literal
/// prefix a formatted URL or settings line would carry.
const QUERY_FRAGMENTS: [&str; 8] = ["\"u=", "\"t=", "\"s=", "\"p=", "?u=", "&u=", "&t=", "&s="];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// The text of the macro invocation whose `(` is at `open`, tracking
/// double-quoted strings so a `)` inside a message cannot end the span early.
/// `None` only if the parens never balance (then the caller falls back to the
/// line, so a malformed span can never *hide* a leak).
fn invocation_at(src: &str, open: usize) -> Option<&str> {
    let bytes = src.as_bytes();
    let mut depth = 0usize;
    let mut in_string = false;
    let mut i = open;
    while i < bytes.len() {
        let byte = bytes[i];
        if in_string {
            if byte == b'\\' {
                i += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
        } else {
            match byte {
                b'"' => in_string = true,
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return src.get(open..=i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// Every `tracing::<level>!(` opening paren in `src`, with the enclosing span if
/// it can be balanced.
fn log_invocations(src: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut search = 0usize;
    while let Some(found_at) = src[search..].find("tracing::") {
        let start = search + found_at;
        // The macro is `tracing::trace!(` … ; find the `(` after the `!`.
        if let Some(bang) = src[start..].find('!') {
            let after_bang = start + bang + 1;
            if let Some(paren) = src[after_bang..].find('(') {
                let open = after_bang + paren;
                let span = invocation_at(src, open).unwrap_or(&src[start..]);
                found.push((start, span));
            }
        }
        search = start + "tracing::".len();
    }
    found
}

fn offending_token(text: &str) -> Option<String> {
    let lowered = text.to_lowercase();
    for identifier in CREDENTIAL_IDENTIFIERS {
        // Word-ish match: `token` must not merely be a substring of a longer
        // word (`tokens_exhausted` is still a risk, so this is deliberately
        // permissive — a false alarm is a conversation, a leak is not).
        if lowered.contains(identifier) {
            return Some(identifier.to_string());
        }
    }
    for fragment in QUERY_FRAGMENTS {
        if text.contains(fragment) {
            return Some(fragment.to_string());
        }
    }
    // A URL-shaped *binding* is the other way a minted URL leaks: `url = %url`,
    // `{url}`, `error = %stream_url`. Prose is stripped first, so
    // "queue URL migration failed" — a message, not a value — still passes.
    if without_string_literals(text).to_lowercase().contains("url") {
        return Some("url".to_string());
    }
    None
}

/// The text with double-quoted string literals (and their escapes) removed, so a
/// static check can tell a message apart from an interpolated value.
fn without_string_literals(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        if c == '"' {
            in_string = true;
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn no_tracing_call_can_log_a_credential() {
    // Every production crate, not just the Tauri shell: `core/` holds most of
    // the logging (sync, downloads, the engine), and `desktop/` is a shipped
    // binary. A scanner that only saw `src/` would have called this gate green
    // while most of the tree was unread.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in ["src", "core/src", "desktop/src"] {
        rust_files(&root.join(dir), &mut files);
    }
    assert!(!files.is_empty(), "no Rust sources found under src/");

    let mut offenders: Vec<String> = Vec::new();
    let mut invocations = 0usize;

    for path in &files {
        let source = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
        for (start, span) in log_invocations(&source) {
            invocations += 1;
            if let Some(token) = offending_token(span) {
                let line = source[..start].matches('\n').count() + 1;
                offenders.push(format!("{path:?}:{line} carries {token:?}"));
            }
        }
        // Belt and braces: a call whose span could not be balanced still gets
        // its own line checked, so the fallback above can only over-report.
        for (index, line) in source.lines().enumerate() {
            if line.contains("tracing::") {
                if let Some(token) = offending_token(line) {
                    let entry = format!("{path:?}:{} carries {token:?}", index + 1);
                    if !offenders.contains(&entry) {
                        offenders.push(entry);
                    }
                }
            }
        }
    }

    // If a refactor ever removes every tracing call site, this test should say
    // so rather than pass vacuously.
    assert!(
        invocations > 20,
        "expected many tracing call sites, found {invocations}"
    );

    assert!(
        offenders.is_empty(),
        "a log call can emit a credential:\n  {}",
        offenders.join("\n  ")
    );
}

#[test]
fn the_url_rule_flags_a_binding_and_not_prose() {
    assert!(
        offending_token(r#"tracing::warn!(url = %stream_url, "fetch failed")"#).is_some(),
        "a URL binding in a log call must be flagged"
    );
    assert!(
        offending_token(r#"tracing::warn!("queue URL migration failed: {}", e)"#).is_none(),
        "a message that merely mentions URLs is not a leak"
    );
}

#[test]
fn release_logging_defaults_to_warn_and_writes_no_file() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let lib = fs::read_to_string(dir.join("src/lib.rs")).expect("read src/lib.rs");

    // The pin: the code default IS the release posture. Nothing in the release
    // workflow sets `RUST_LOG`, so raising verbosity is always deliberate.
    assert!(
        lib.contains(r#"EnvFilter::new("warn")"#),
        "the default log level must stay `warn`"
    );

    // stdout only: nothing to rotate, nothing to leak from a stale file.
    for forbidden in ["tracing_appender", "rolling::", "log_file"] {
        assert!(
            !lib.contains(forbidden),
            "logs must not be written to a file: found {forbidden:?}"
        );
    }

    let release =
        fs::read_to_string(dir.join("../.github/workflows/release.yml")).expect("read release.yml");
    for verbose in ["RUST_LOG=trace", "RUST_LOG=debug"] {
        assert!(
            !release.contains(verbose),
            "a release build must not default to {verbose}"
        );
    }
}
