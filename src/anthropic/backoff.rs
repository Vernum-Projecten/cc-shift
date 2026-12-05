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

/// Records a failed refresh or read of `name` and returns when it may be
/// asked again.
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
        let retry_at = now.saturating_add(backoff(attempts).max(retry_after.unwrap_or(0)));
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
    let doublings = attempts.saturating_sub(1).min(16);
    FIRST_BACKOFF_SECONDS
        .saturating_mul(1_i64 << doublings)
        .min(MAX_BACKOFF_SECONDS)
}

#[cfg(test)]
mod tests {
    use super::{FIRST_BACKOFF_SECONDS, MAX_BACKOFF_SECONDS, backoff};

    #[test]
    fn the_wait_doubles_up_to_its_limit() {
        assert_eq!(backoff(1), FIRST_BACKOFF_SECONDS);
        assert_eq!(backoff(2), 2 * FIRST_BACKOFF_SECONDS);
        assert_eq!(backoff(3), 4 * FIRST_BACKOFF_SECONDS);
        assert_eq!(backoff(8), MAX_BACKOFF_SECONDS);
        assert_eq!(backoff(u32::MAX), MAX_BACKOFF_SECONDS);
    }
}
