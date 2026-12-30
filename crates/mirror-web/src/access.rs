//! The code that proves the sender can see this computer's screen.

use std::io;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Without letters and digits that look alike, since people may type it.
const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const LENGTH: usize = 6;
/// Wrong codes accepted before the code changes. With 2^30 possible codes,
/// guessing one is hopeless.
const MAX_FAILURES: u8 = 10;

#[derive(Debug)]
pub struct Access(Mutex<State>);

#[derive(Debug)]
struct State {
    code: String,
    failures: u8,
}

impl Access {
    pub fn new() -> io::Result<Self> {
        Ok(Self(Mutex::new(State {
            code: generate()?,
            failures: 0,
        })))
    }

    pub fn code(&self) -> String {
        self.state().code.clone()
    }

    /// Replaces the code, so the previous one stops working.
    pub fn renew(&self) -> io::Result<()> {
        let code = generate()?;
        *self.state() = State { code, failures: 0 };
        Ok(())
    }

    pub(crate) fn accepts(&self, candidate: &str) -> bool {
        let mut state = self.state();
        if state.failures < MAX_FAILURES && candidate.trim().eq_ignore_ascii_case(&state.code) {
            state.failures = 0;
            return true;
        }
        state.failures = state.failures.saturating_add(1);
        // If no new code can be made, the old one stays locked.
        if state.failures >= MAX_FAILURES
            && let Ok(code) = generate()
        {
            *state = State { code, failures: 0 };
        }
        false
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Every update is a single assignment, so the state is always valid.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn generate() -> io::Result<String> {
    let mut random = [0; LENGTH];
    getrandom::fill(&mut random).map_err(io::Error::other)?;
    // 256 is a multiple of 32, so every character is equally likely.
    Ok(random
        .iter()
        .map(|byte| char::from(ALPHABET[usize::from(byte % 32)]))
        .collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn accepts_only_the_current_code() {
        let access = Access::new().unwrap();
        let code = access.code();
        assert_eq!(code.len(), LENGTH);
        assert!(access.accepts(&code));
        assert!(access.accepts(&format!(" {} ", code.to_lowercase())));
        assert!(!access.accepts(""));
        access.renew().unwrap();
        assert!(!access.accepts(&code));
    }

    #[test]
    fn repeated_failures_change_the_code() {
        let access = Access::new().unwrap();
        let code = access.code();
        for _ in 0..MAX_FAILURES {
            assert!(!access.accepts("wrong"));
        }
        assert_ne!(access.code(), code);
        assert!(!access.accepts(&code));
        assert!(access.accepts(&access.code()));
    }
}
