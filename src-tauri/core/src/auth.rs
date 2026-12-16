use crate::error::AppResult;
use crate::subsonic_client::AuthConfig;
use std::sync::Mutex;

pub struct AuthState {
    inner: Mutex<Option<AuthConfig>>,
}

#[allow(clippy::new_without_default)]
impl AuthState {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    pub fn get(&self) -> AppResult<AuthConfig> {
        self.inner
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?
            .clone()
            .ok_or_else(|| crate::error::AppError::Authentication("Not authenticated".into()))
    }

    pub fn set(&self, auth: AuthConfig) -> AppResult<()> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        *inner = Some(auth);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn test_auth() -> AuthConfig {
        AuthConfig {
            server_url: "http://localhost:4533".into(),
            username: "user".into(),
            token: "tok".into(),
            salt: "slt".into(),
        }
    }

    #[test]
    fn new_state_is_unauthenticated() {
        let state = AuthState::new();
        let result = state.get();
        assert!(result.is_err());
        match result.unwrap_err() {
            crate::error::AppError::Authentication(msg) => {
                assert!(msg.contains("Not authenticated"));
            }
            other => panic!("Expected Authentication error, got {:?}", other),
        }
    }

    #[test]
    fn set_then_get_round_trip() {
        let state = AuthState::new();
        let auth = test_auth();
        state.set(auth.clone()).unwrap();
        let got = state.get().unwrap();
        assert_eq!(got.server_url, auth.server_url);
        assert_eq!(got.username, auth.username);
        assert_eq!(got.token, auth.token);
        assert_eq!(got.salt, auth.salt);
    }

    #[test]
    fn set_overwrites_previous_auth() {
        let state = AuthState::new();
        state.set(test_auth()).unwrap();
        let mut new_auth = test_auth();
        new_auth.username = "other".into();
        state.set(new_auth).unwrap();
        let got = state.get().unwrap();
        assert_eq!(got.username, "other");
    }
}
