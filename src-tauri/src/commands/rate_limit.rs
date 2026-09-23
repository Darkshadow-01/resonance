use crate::error::AppResult;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct RateLimitState {
    pub(crate) inner: Mutex<(u32, Option<Instant>)>,
}

#[allow(clippy::new_without_default)]
impl RateLimitState {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new((0, None)),
        }
    }

    pub fn check(&self) -> AppResult<()> {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(until) = state.1 {
            if Instant::now() < until {
                return Err(crate::error::AppError::Authentication(
                    "Too many failed attempts. Try again later.".into(),
                ));
            }
            state.0 = 0;
            state.1 = None;
        }
        Ok(())
    }

    pub fn record_failure(&self) {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        state.0 += 1;
        if state.0 >= 3 {
            state.1 = Some(Instant::now() + Duration::from_secs(30));
        }
    }

    pub fn record_success(&self) {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        state.0 = 0;
        state.1 = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn fresh_state_allows_access() {
        let rl = RateLimitState::new();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn two_failures_still_allow_access() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn three_failures_triggers_lockout() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        rl.record_failure();
        let result = rl.check();
        assert!(result.is_err());
        match result.unwrap_err() {
            crate::error::AppError::Authentication(msg) => {
                assert!(msg.contains("Too many failed attempts"));
            }
            other => panic!("Expected Authentication error, got {:?}", other),
        }
    }

    #[test]
    fn fourth_failure_still_lockout() {
        let rl = RateLimitState::new();
        for _ in 0..4 {
            rl.record_failure();
        }
        assert!(rl.check().is_err());
    }

    #[test]
    fn success_resets_counter() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        rl.record_success();
        // Counter reset to 0, two more failures allowed
        rl.record_failure();
        rl.record_failure();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn success_during_lockout_clears_lockout() {
        let rl = RateLimitState::new();
        rl.record_failure();
        rl.record_failure();
        rl.record_failure();
        assert!(rl.check().is_err());
        rl.record_success();
        assert!(rl.check().is_ok());
    }

    #[test]
    fn reset_after_lockout_expires() {
        let rl = RateLimitState::new();
        // Trigger lockout
        for _ in 0..3 {
            rl.record_failure();
        }
        assert!(rl.check().is_err());
        // Manually expire the lockout by setting it to the past
        {
            let mut state = rl.inner.lock().unwrap();
            state.1 = Some(Instant::now() - Duration::from_secs(1));
        }
        assert!(rl.check().is_ok());
        // Attempts should be reset
        let state = rl.inner.lock().unwrap();
        assert_eq!(state.0, 0);
    }

    #[test]
    fn concurrent_access_does_not_panic() {
        use std::sync::Arc;
        use std::thread;

        let rl = Arc::new(RateLimitState::new());
        let mut handles = vec![];

        for _ in 0..10 {
            let rl = Arc::clone(&rl);
            handles.push(thread::spawn(move || {
                for _ in 0..5 {
                    let _ = rl.check();
                    rl.record_failure();
                    rl.record_success();
                }
            }));
        }

        for h in handles {
            h.join().unwrap();
        }
        // After all threads, success was last so state should be clean
        assert!(rl.check().is_ok());
    }
}
