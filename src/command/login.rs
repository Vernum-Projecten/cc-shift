// SPDX-FileCopyrightText: 2026 Vernum Projecten B.V.
// SPDX-License-Identifier: Apache-2.0

//! `cc-shift login <name>` (also `add`): creates the profile when it is new
//! and starts Claude Code in it for `/login`.

use std::convert::Infallible;
use std::ffi::OsStr;

use crate::claude_code::launch;
use crate::command::report;
use crate::error::Error;
use crate::store::profile::{ProfileName, ProfilesRoot};
use crate::store::state::StateFile;

/// Creates the profile when missing and replaces `cc-shift` with Claude Code in it.
///
/// It first clears the wait after failed refreshes of this account, so the
/// next run tries the new login at once.
///
/// # Errors
///
/// Returns the error of an invalid name, a missing `HOME`, a name that
/// differs from an existing profile only in case, a folder that cannot be
/// created, a state file that cannot be used, or a `claude` that cannot be
/// started.
pub fn run(raw: &OsStr) -> Result<Infallible, Error> {
    let name = ProfileName::parse(raw)?;
    let root = ProfilesRoot::from_env()?;
    root.check_case(&name)?;
    let dir = root.create(&name)?;
    StateFile::in_root(&root).update(|s| s.failing.remove(name.as_str()))?;
    report(&format!(
        "profile '{}' is at {}\nRun /login in Claude Code and sign in with the account for this profile, then quit.",
        name.as_str(),
        dir.display()
    ));
    launch::exec_claude(&dir)
}
