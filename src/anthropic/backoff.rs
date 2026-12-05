// SPDX-FileCopyrightText: 2026 Vernum Projecten B.V.
// SPDX-License-Identifier: Apache-2.0

//! Waiting after a failed refresh or usage read, so an account whose
//! requests fail is not asked again and again.
//!
//! Anthropic asks a client that gets a 429 to wait at least the seconds of
//! its `retry-after` header (<https://platform.claude.com/docs/en/api/rate-limits>).

use crate::error::Error;
use crate::store::state::{Failing, StateFile};

/// How long an account waits after its first failure in a row, in seconds;
/// each further failure doubles it, up to [`MAX_BACKOFF_SECONDS`].
pub const FIRST_BACKOFF_SECONDS: i64 = 5 * 60;

/// The longest an account waits after failures in a row, in seconds.
pub const MAX_BACKOFF_SECONDS: i64 = 6 * 60 * 60;

/// How long the active account waits after its first failed usage read, in
/// seconds; each further failure doubles it, up to
/// [`ACTIVE_MAX_BACKOFF_SECONDS`].
pub const ACTIVE_FIRST_BACKOFF_SECONDS: i64 = 60;

/// The longest the active account waits between usage reads after failures,
/// in seconds: its read is the only way `cc-shift` sees it fill up while the
/// main session waits on subagents.
pub const ACTIVE_MAX_BACKOFF_SECONDS: i64 = 5 * 60;

/// Records a failed refresh or read of `name` and returns when it may be
/// asked again.
///
/// The active account waits by [`active_backoff`], every other account by
/// [`backoff`]; a longer `retry-after` wins in both cases.
///
/// # Errors
///
/// Returns the error of the state file.
pub fn note_failure(file: &StateFile, name: &str, error: &Error, now: i64) -> Result<i64, Error> {
    let (status, retry_after) = match error {
        Error::Status {
            status,
            retry_after,
            ..
        } => (Some(*status), *retry_after),
        _ => (None, None),
    };
    file.update(|s| {
        let last = s.failing.get(name).copied();
        let attempts = last.map_or(1, |f| f.attempts.saturating_add(1));
        let wait = if s.active.as_deref() == Some(name) {
            active_backoff(attempts)
        } else {
            backoff(attempts)
        };
        let retry_at = now.saturating_add(wait.max(retry_after.unwrap_or(0)));
        s.failing.insert(
            name.to_owned(),
            Failing {
                since: last.map_or(now, |f| f.since),
                attempts,
                status,
                retry_at,
            },
        );
        retry_at
    })
}

/// Returns how long to wait after `attempts` failures in a row:
/// [`FIRST_BACKOFF_SECONDS`], doubled per further failure, at most
/// [`MAX_BACKOFF_SECONDS`].
#[must_use]
pub fn backoff(attempts: u32) -> i64 {
    doubling(attempts, FIRST_BACKOFF_SECONDS, MAX_BACKOFF_SECONDS)
}

/// Returns how long the active account waits after `attempts` failed usage
/// reads in a row: [`ACTIVE_FIRST_BACKOFF_SECONDS`], doubled per further
/// failure, at most [`ACTIVE_MAX_BACKOFF_SECONDS`].
#[must_use]
pub fn active_backoff(attempts: u32) -> i64 {
    doubling(
        attempts,
        ACTIVE_FIRST_BACKOFF_SECONDS,
        ACTIVE_MAX_BACKOFF_SECONDS,
    )
}

/// Returns `first`, doubled per failure after the first, at most `max`.
fn doubling(attempts: u32, first: i64, max: i64) -> i64 {
    let doublings = attempts.saturating_sub(1).min(16);
    first.saturating_mul(1_i64 << doublings).min(max)
}

#[cfg(test)]
mod tests {
    use super::{
        ACTIVE_FIRST_BACKOFF_SECONDS, ACTIVE_MAX_BACKOFF_SECONDS, FIRST_BACKOFF_SECONDS,
        MAX_BACKOFF_SECONDS, active_backoff, backoff, note_failure,
    };
    use crate::error::Error;
    use crate::store::profile::ProfilesRoot;
    use crate::store::state::StateFile;
    use tempfile::TempDir;

    const NOW: i64 = 1_800_000_000;

    fn rate_limited(retry_after: Option<i64>) -> Error {
        Error::Status {
            what: "the usage of 'a'".to_owned(),
            status: 429,
            retry_after,
        }
    }

    #[test]
    fn the_wait_doubles_up_to_its_limit() {
        assert_eq!(backoff(1), FIRST_BACKOFF_SECONDS);
        assert_eq!(backoff(2), 2 * FIRST_BACKOFF_SECONDS);
        assert_eq!(backoff(3), 4 * FIRST_BACKOFF_SECONDS);
        assert_eq!(backoff(8), MAX_BACKOFF_SECONDS);
        assert_eq!(backoff(u32::MAX), MAX_BACKOFF_SECONDS);
    }

    #[test]
    fn the_active_wait_doubles_up_to_five_minutes() {
        assert_eq!(active_backoff(1), ACTIVE_FIRST_BACKOFF_SECONDS);
        assert_eq!(active_backoff(2), 2 * ACTIVE_FIRST_BACKOFF_SECONDS);
        assert_eq!(active_backoff(4), ACTIVE_MAX_BACKOFF_SECONDS);
        assert_eq!(active_backoff(u32::MAX), ACTIVE_MAX_BACKOFF_SECONDS);
    }

    #[test]
    #[expect(clippy::panic_in_result_fn, reason = "test assertions")]
    fn the_active_account_waits_briefly_and_a_parked_one_longer()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = TempDir::new()?;
        let root = ProfilesRoot::from_home(Some(home.path().into()))?;
        let file = StateFile::in_root(&root);
        file.update(|s| s.active = Some("a".to_owned()))?;
        let mut active = 0;
        let mut parked = 0;
        for _ in 0..10 {
            active = note_failure(&file, "a", &rate_limited(None), NOW)?;
            parked = note_failure(&file, "b", &rate_limited(None), NOW)?;
        }
        assert_eq!(active, NOW + ACTIVE_MAX_BACKOFF_SECONDS);
        assert_eq!(parked, NOW + MAX_BACKOFF_SECONDS);
        Ok(())
    }

    #[test]
    #[expect(clippy::panic_in_result_fn, reason = "test assertions")]
    fn a_longer_retry_after_holds_for_the_active_account_too()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = TempDir::new()?;
        let root = ProfilesRoot::from_home(Some(home.path().into()))?;
        let file = StateFile::in_root(&root);
        file.update(|s| s.active = Some("a".to_owned()))?;
        let at = note_failure(&file, "a", &rate_limited(Some(900)), NOW)?;
        assert_eq!(at, NOW + 900);
        Ok(())
    }
}
