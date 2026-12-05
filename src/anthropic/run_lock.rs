// SPDX-FileCopyrightText: 2026 Vernum Projecten B.V.
// SPDX-License-Identifier: Apache-2.0

//! The lock that keeps refresh runs from overlapping,
//! `~/.claude-profiles/.refresh-lock`.

use std::fs::File;

use crate::error::Error;
use crate::store::profile::ProfilesRoot;

/// Waits until no other run holds the lock that keeps runs from
/// overlapping, so the numbers it reads are recorded.
///
/// # Errors
///
/// Returns the error of the profiles root or the lock file.
pub fn wait(root: &ProfilesRoot) -> Result<(), Error> {
    let (lock, path) = run_lock(root)?;
    lock.lock().map_err(|e| state_error(&path, e))?;
    drop(lock);
    Ok(())
}

/// Takes the lock that keeps runs from overlapping, held until the returned
/// file is dropped; `None` when another run holds it.
///
/// # Errors
///
/// Returns the error of the profiles root or the lock file.
pub fn take(root: &ProfilesRoot) -> Result<Option<File>, Error> {
    let (lock, path) = run_lock(root)?;
    match lock.try_lock() {
        Ok(()) => Ok(Some(lock)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(state_error(&path, e)),
    }
}

/// Opens the lock file that keeps refreshes from overlapping, and returns it
/// with its path.
fn run_lock(root: &ProfilesRoot) -> Result<(File, std::path::PathBuf), Error> {
    let path = root.path().join(".refresh-lock");
    std::fs::create_dir_all(root.path()).map_err(|e| state_error(root.path(), e))?;
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(|e| state_error(&path, e))?;
    Ok((lock, path))
}

fn state_error(path: &std::path::Path, source: std::io::Error) -> Error {
    Error::State {
        path: path.to_path_buf(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::{take, wait};
    use crate::store::profile::ProfilesRoot;
    use tempfile::TempDir;

    #[test]
    #[expect(clippy::panic_in_result_fn, reason = "test assertions")]
    fn waiting_ends_when_the_other_run_does() -> Result<(), Box<dyn std::error::Error>> {
        let home = TempDir::new()?;
        let root = ProfilesRoot::from_home(Some(home.path().into()))?;
        let held = take(&root)?.ok_or("the other run gets the lock")?;
        let pause = std::time::Duration::from_millis(200);
        let started = std::time::Instant::now();
        let other = std::thread::spawn(move || {
            std::thread::sleep(pause);
            drop(held);
        });
        wait(&root)?;
        assert!(started.elapsed() >= pause, "{:?}", started.elapsed());
        assert!(other.join().is_ok(), "the other run ended");
        assert!(take(&root)?.is_some(), "the lock is free again");
        Ok(())
    }
}
