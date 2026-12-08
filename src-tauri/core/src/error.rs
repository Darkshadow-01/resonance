use serde::Serialize;
use std::fmt;

#[derive(Debug, Serialize)]
#[serde(tag = "type", content = "message")]
pub enum AppError {
    Database(String),
    Network(String),
    Authentication(String),
    Storage(String),
    /// The audio engine could not play what it was asked to: a format this build
    /// cannot decode, or two formats it cannot join. Distinct from `Network`
    /// because the frontend treats the two differently — a fetch failure is
    /// retryable and the queue holds, a format failure is terminal for that track
    /// (the same split slice 14 introduced for the webview path).
    Playback(String),
    System(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::Database(msg) => write!(f, "Database error: {}", msg),
            AppError::Network(msg) => write!(f, "Network error: {}", msg),
            AppError::Authentication(msg) => write!(f, "Authentication error: {}", msg),
            AppError::Storage(msg) => write!(f, "Storage error: {}", msg),
            AppError::Playback(msg) => write!(f, "Playback error: {}", msg),
            AppError::System(msg) => write!(f, "System error: {}", msg),
        }
    }
}

impl std::error::Error for AppError {}

// Provide From implementations for common crates so we can use `?` syntax

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        AppError::Database(err.to_string())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(err: reqwest::Error) -> Self {
        // Strip URL from error message to avoid leaking auth tokens (u=, t=, s= params).
        // reqwest error messages include the full request URL which contains credentials.
        // Extract the error kind description for better diagnostics.
        let kind = if let Some(status) = err.status() {
            format!("HTTP {}", status)
        } else if err.is_timeout() {
            "Request timed out".into()
        } else if err.is_connect() {
            // Never include Display of err here — it embeds the full request URL
            // (auth query params u/t/s live in that URL).
            "Connection failed".into()
        } else if err.is_decode() {
            "Failed to decode server response".into()
        } else {
            // Even the fallback keeps detail — but through the redactor, because
            // `Display` embeds the request URL, and a minted URL carries
            // `u`/`t`/`s`. String surgery on a wording we do not control (the
            // old `find(" for url ")`) is not a guarantee; key-based redaction
            // is.
            crate::redact::redact_url_for_log(&err.to_string())
        };
        AppError::Network(kind)
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::Storage(err.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn display_database_error() {
        let err = AppError::Database("table locked".into());
        assert_eq!(err.to_string(), "Database error: table locked");
    }

    #[test]
    fn display_network_error() {
        let err = AppError::Network("timeout".into());
        assert_eq!(err.to_string(), "Network error: timeout");
    }

    #[test]
    fn display_authentication_error() {
        let err = AppError::Authentication("bad token".into());
        assert_eq!(err.to_string(), "Authentication error: bad token");
    }

    #[test]
    fn display_storage_error() {
        let err = AppError::Storage("disk full".into());
        assert_eq!(err.to_string(), "Storage error: disk full");
    }

    #[test]
    fn display_system_error() {
        let err = AppError::System("mutex poisoned".into());
        assert_eq!(err.to_string(), "System error: mutex poisoned");
    }

    #[test]
    fn from_rusqlite_error() {
        let sqlite_err = rusqlite::Error::InvalidQuery;
        let app_err: AppError = sqlite_err.into();
        match app_err {
            AppError::Database(msg) => assert!(!msg.is_empty()),
            other => panic!("Expected Database error, got {:?}", other),
        }
    }

    #[test]
    fn from_io_error() {
        let io_err = std::io::Error::new(std::io::ErrorKind::NotFound, "file missing");
        let app_err: AppError = io_err.into();
        match app_err {
            AppError::Storage(msg) => assert!(msg.contains("file missing")),
            other => panic!("Expected Storage error, got {:?}", other),
        }
    }

    #[test]
    fn from_reqwest_timeout() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(1))
            .build()
            .unwrap();
        let result = runtime.block_on(async {
            client
                .get("http://192.0.2.1:12345/nonexistent")
                .send()
                .await
        });
        assert!(result.is_err());
        let app_err: AppError = result.unwrap_err().into();
        match app_err {
            AppError::Network(msg) => {
                assert!(
                    msg.contains("timed out")
                        || msg.contains("Connection failed")
                        || msg.contains("Network error")
                );
            }
            other => panic!("Expected Network error, got {:?}", other),
        }
    }

    #[test]
    fn app_error_is_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<AppError>();
    }
}
