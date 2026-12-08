//! Making a URL safe to print.
//!
//! [`crate::subsonic_client::mint_stream_url`] puts the Subsonic bearer
//! credential (`u`/`t`/`s`) in the query string, so *printing* a minted URL
//! prints a working credential. That is not hypothetical: an external probe
//! once echoed one into a terminal, and the same thing happens the moment a
//! `reqwest::Error` (whose `Display` embeds the request URL) is formatted into a
//! log line.
//!
//! The rule is a boundary, not a habit: a URL is redacted on its way *out* —
//! to a log, an error message, a diagnostic — and never on its way to the
//! network. Redaction is by key, not position: the path, `id` and `format` stay
//! because they are what makes a line worth reading; every secret-named
//! parameter goes, and URL userinfo is dropped.

/// Query parameters that carry a credential for a Subsonic server.
const SECRET_KEYS: [&str; 8] = ["u", "t", "s", "p", "password", "token", "salt", "auth"];

/// A copy of `url` that is safe to log, show, or write to a file.
///
/// Everything else is preserved, so the output is still useful for diagnosis:
/// `http://host/rest/stream?u=[redacted]&t=[redacted]&s=[redacted]&id=42&format=raw`.
///
/// Never apply this to a URL that is about to be fetched.
pub fn redact_url_for_log(url: &str) -> String {
    let (rest, query) = match url.split_once('?') {
        Some((rest, query)) => (rest, Some(query)),
        None => (url, None),
    };

    let head = redact_userinfo(rest);
    match query {
        None => head,
        Some(query) => {
            let params: Vec<String> = query
                .split('&')
                .map(|pair| match pair.split_once('=') {
                    Some((key, _)) if SECRET_KEYS.contains(&key) => format!("{key}=[redacted]"),
                    _ => pair.to_string(),
                })
                .collect();
            format!("{head}?{}", params.join("&"))
        }
    }
}

/// Drop `user:pass@` from the authority, and nothing else — an `@` in the path
/// is left alone, so a URL that merely contains an email address is not mangled.
fn redact_userinfo(scheme_and_authority: &str) -> String {
    let Some((scheme, authority_and_path)) = scheme_and_authority.split_once("://") else {
        return scheme_and_authority.to_string();
    };
    let (authority, path) = match authority_and_path.split_once('/') {
        Some((authority, path)) => (authority, Some(path)),
        None => (authority_and_path, None),
    };
    let Some((_userinfo, host)) = authority.split_once('@') else {
        return scheme_and_authority.to_string();
    };
    match path {
        Some(path) => format!("{scheme}://[redacted]@{host}/{path}"),
        None => format!("{scheme}://[redacted]@{host}"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use crate::subsonic_client::{mint_stream_url, AuthConfig};

    fn auth() -> AuthConfig {
        AuthConfig {
            server_url: "http://music.example.com".into(),
            username: "listener".into(),
            token: "0123456789abcdef0123456789abcdef".into(),
            salt: "c0ffee1234567890".into(),
        }
    }

    #[test]
    fn a_minted_stream_url_keeps_its_identity_and_loses_its_credential() {
        let url = mint_stream_url(&auth(), "track-42", 0);
        // Precondition: the thing we are about to redact really is credentialed.
        assert!(url.contains("t=0123456789abcdef0123456789abcdef"));
        assert!(url.contains("s=c0ffee1234567890"));

        let safe = redact_url_for_log(&url);
        assert!(!safe.contains("0123456789abcdef0123456789abcdef"), "{safe}");
        assert!(!safe.contains("c0ffee1234567890"), "{safe}");
        assert!(!safe.contains("listener"), "{safe}");
        // Kept: the parts that make the line useful.
        assert!(safe.contains("id=track-42"), "{safe}");
        assert!(safe.contains("format=raw"), "{safe}");
        assert!(safe.contains("music.example.com/rest/stream"), "{safe}");
        assert!(safe.contains("t=[redacted]"), "{safe}");
    }

    #[test]
    fn userinfo_is_dropped_but_an_at_sign_in_the_path_is_not() {
        assert_eq!(
            redact_url_for_log("https://user:pass@host.example/rest/stream?id=1"),
            "https://[redacted]@host.example/rest/stream?id=1"
        );
        // No userinfo: the `@` belongs to the path and survives.
        assert_eq!(
            redact_url_for_log("https://host.example/u/me@example.com/track"),
            "https://host.example/u/me@example.com/track"
        );
    }

    #[test]
    fn a_url_without_a_credential_is_returned_unchanged() {
        for url in [
            "http://localhost:4533/rest/ping.view",
            "http://localhost:4533/rest/stream?id=42&format=raw",
            // A value that merely contains a secret-looking key is not a key.
            "http://host/rest/stream?q=u%3Dme%26t%3Dabc&id=42",
        ] {
            assert_eq!(redact_url_for_log(url), url);
        }
    }

    #[test]
    fn a_reqwest_error_cannot_carry_the_credential_into_an_error_message() {
        // Loopback port 9 (discard) with nothing bound: the connection is
        // refused locally, so this never touches a network — and `Display` still
        // embeds the full request URL, which is exactly the leak being closed.
        let mut auth = auth();
        auth.server_url = "http://127.0.0.1:9".into();
        let url = mint_stream_url(&auth, "track-42", 0);

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let err = runtime.block_on(async {
            reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(1))
                .build()
                .unwrap()
                .get(&url)
                .send()
                .await
                .unwrap_err()
        });

        // Premise: the raw error really does carry the credential. If a reqwest
        // upgrade stops embedding the URL this fails loudly, and the redaction
        // below becomes belt-and-braces rather than the guarantee.
        let raw = err.to_string();
        assert!(
            raw.contains("0123456789abcdef0123456789abcdef"),
            "premise changed: reqwest no longer embeds the URL: {raw}"
        );

        let safe = AppError::from(err).to_string();
        assert!(!safe.contains("0123456789abcdef0123456789abcdef"), "{safe}");
        assert!(!safe.contains("c0ffee1234567890"), "{safe}");
        assert!(!safe.contains("listener"), "{safe}");
    }
}
