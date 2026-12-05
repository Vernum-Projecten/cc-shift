// SPDX-FileCopyrightText: 2026 Vernum Projecten B.V.
// SPDX-License-Identifier: Apache-2.0

//! `cc-shift log`: the history of switches, refreshes and full accounts.

use std::io::{IsTerminal, Write};

use jiff::tz::TimeZone;

use crate::command::unix_now;
use crate::error::Error;
use crate::render::{Paint, log};
use crate::store::history::History;
use crate::store::profile::ProfilesRoot;

/// The period and form of `cc-shift log`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// How far back, in seconds; `None` for the whole history.
    pub since: Option<i64>,
    /// How the period reads ("24 hours", "7 days", "all time").
    pub label: String,
    /// Whether to show the diagnostic events too.
    pub verbose: bool,
    /// Whether to print JSON lines instead of the screen.
    pub json: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            since: Some(24 * 3600),
            label: "24 hours".to_owned(),
            verbose: false,
            json: false,
        }
    }
}

/// Prints the history for the chosen period.
///
/// # Errors
///
/// Returns the error of a missing `HOME` or a history file that cannot be
/// read.
pub fn run(options: &Options) -> Result<(), Error> {
    let root = ProfilesRoot::from_env()?;
    let now = unix_now();
    let entries: Vec<_> = History::in_root(&root)
        .read(options.since.map(|back| now - back))?
        .into_iter()
        .filter(|entry| options.verbose || !entry.event.is_diagnostic())
        .collect();
    let mut out = std::io::stdout().lock();
    if options.json {
        for entry in &entries {
            if let Ok(line) = serde_json::to_string(entry) {
                // NOTE: no specification governs this: our own design. A
                // closed pipe ends the output without an error.
                if writeln!(out, "{line}").is_err() {
                    break;
                }
            }
        }
        return Ok(());
    }
    let paint = Paint::unless_no_color(std::io::stdout().is_terminal());
    let text = log::log(&entries, &options.label, now, &TimeZone::system(), paint);
    let _ignored: std::io::Result<()> = out.write_all(text.as_bytes());
    Ok(())
}
