// SPDX-FileCopyrightText: 2026 Vernum Projecten B.V.
// SPDX-License-Identifier: Apache-2.0

//! Parsing of the `cc-shift` command line.

use std::ffi::OsString;

use crate::stats::{Options, Period};

/// The usage text printed by `cc-shift help` and after a command line `cc-shift` does
/// not understand.
pub const USAGE: &str = "\
Usage: cc-shift <command>

Commands:
  login <name>  Log in an account: create its profile when it is new and
                run /login in Claude Code; also logs a logged-out account
                in again (add <name> does the same)
  setup         Install cc-shift in Claude Code once, so switching is automatic
  status [--now] [--json]
                Show every account with its usage and reset times; --now
                waits for new numbers, --json prints JSON for scripts
  use <name>    Make an account active in every Claude Code window now
  log [--since 30m|2h|7d | --all] [--verbose] [--json]
                Show what cc-shift did: switches, refreshes, full accounts
  stats [--since 2h|7d|30d | --all] [--project <name>] [--cost]
        [--per-account] [--json]
                Show the tokens of all accounts per project and model, today
                unless a period is given
  doctor        Check the setup and say what to fix
  remove <name> Delete a profile and its stored login
  uninstall [--all]
                Undo setup; --all also removes every profile and its login
  completion zsh|powershell
                Print the zsh or PowerShell completion script
  version       Print the version (also --version, -V)
  help          Print this help

Run by Claude Code, cc-shift itself and scripts:
  statusline    Record usage and print the status line
  hook rate-limit
                Switch after a usage limit
  refresh       Refresh parked logins and read usage now
  list          Print the profile names, one per line
";

/// A parsed `cc-shift` command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Print the usage text.
    Help,
    /// Print the version.
    Version,
    /// Create a profile when it is new and start Claude Code in it for
    /// `/login`.
    Login(OsString),
    /// Print the profiles.
    List,
    /// Install the status line and the hook in `~/.claude/settings.json`.
    Setup,
    /// Make an account the active account of `~/.claude`.
    Use(OsString),
    /// Print every account with its usage.
    Status {
        /// Whether to wait for a refresh another process is running.
        now: bool,
        /// Whether to print JSON instead of the table.
        json: bool,
    },
    /// Print token statistics across all accounts.
    Stats(Options),
    /// Refresh parked logins and read parked accounts' usage.
    Refresh,
    /// Check the setup and say what to fix.
    Doctor,
    /// Show the history.
    Log(crate::command::log::Options),
    /// Delete a profile and its stored login.
    Remove(OsString),
    /// Print the completion script for a shell.
    Completion(String),
    /// Undo setup; with `all`, also remove every profile.
    Uninstall {
        /// Whether to remove the profiles and their logins too.
        all: bool,
    },
    /// A turn ended on a usage limit; run by Claude Code's `StopFailure`
    /// hook.
    HookRateLimit,
    /// Record usage from the status line input; run by Claude Code.
    Statusline,
    /// A command line `cc-shift` does not understand, with the reason.
    Misuse(String),
}

/// Parses the arguments that follow the program name.
///
/// No argument, `help`, `-h` and `--help` all ask for help.
#[must_use]
pub fn parse<I>(args: I) -> Command
where
    I: IntoIterator<Item = OsString>,
{
    let mut args = args.into_iter();
    let Some(first) = args.next() else {
        return Command::Help;
    };
    let rest: Vec<OsString> = args.collect();
    let flags: Vec<&str> = rest.iter().map(|a| a.to_str().unwrap_or("")).collect();
    match first.to_str().unwrap_or("") {
        "help" | "-h" | "--help" => Command::Help,
        "version" | "-V" | "--version" => bare("version", &rest, Command::Version),
        word @ ("login" | "add") => {
            one_name(word, rest).map_or_else(|misuse| misuse, Command::Login)
        }
        "use" => one_name("use", rest).map_or_else(|misuse| misuse, Command::Use),
        "remove" => one_name("remove", rest).map_or_else(|misuse| misuse, Command::Remove),
        "setup" => bare("setup", &rest, Command::Setup),
        "doctor" => bare("doctor", &rest, Command::Doctor),
        "refresh" => bare("refresh", &rest, Command::Refresh),
        "statusline" => bare("statusline", &rest, Command::Statusline),
        "list" => bare("list", &rest, Command::List),
        "status" => status(&flags),
        "stats" => stats(&flags),
        "uninstall" => match flags.as_slice() {
            [] => Command::Uninstall { all: false },
            ["--all"] => Command::Uninstall { all: true },
            _ => Command::Misuse("uninstall takes only --all".to_owned()),
        },
        "completion" => match flags.as_slice() {
            [shell] => Command::Completion((*shell).to_owned()),
            _ => Command::Misuse("completion takes one shell: zsh or powershell".to_owned()),
        },
        "log" => log(&flags),
        "hook" => match flags.as_slice() {
            ["rate-limit"] => Command::HookRateLimit,
            _ => Command::Misuse("hook takes one event: rate-limit".to_owned()),
        },
        _ => {
            let kind = if first.as_encoded_bytes().starts_with(b"-") {
                "option"
            } else {
                "command"
            };
            Command::Misuse(format!("unknown {kind} '{}'", first.to_string_lossy()))
        }
    }
}

/// Returns the one profile name a command takes, or the misuse.
fn one_name(command: &str, rest: Vec<OsString>) -> Result<OsString, Command> {
    let mut rest = rest.into_iter();
    match (rest.next(), rest.next()) {
        (Some(name), None) => Ok(name),
        (None, _) => Err(Command::Misuse(format!("{command} needs a profile name"))),
        (Some(_), Some(extra)) => Err(Command::Misuse(format!(
            "{command} takes one profile name, not '{}'",
            extra.to_string_lossy()
        ))),
    }
}

/// Returns `cc-shift status` with its flags, each at most once and in any
/// order, or the misuse.
fn status(flags: &[&str]) -> Command {
    let (mut now, mut json) = (false, false);
    for flag in flags {
        match *flag {
            "--now" if !now => now = true,
            "--json" if !json => json = true,
            _ => return Command::Misuse("status takes --now and --json".to_owned()),
        }
    }
    Command::Status { now, json }
}

/// The unit of a `--since` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    /// `m`.
    Minutes,
    /// `h`.
    Hours,
    /// `d`.
    Days,
}

/// The period flags `log` and `stats` share: `--since <count><unit>` or
/// `--all`, at most one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Span {
    /// `--since`, with its count and unit.
    Since(u32, Unit),
    /// `--all`.
    All,
}

/// Reads one period flag at `flag`, taking its value from `rest`, into
/// `span`. Returns `Ok(false)` when `flag` is not a period flag.
fn period_flag<'a>(
    command: &str,
    flag: &str,
    rest: &mut impl Iterator<Item = &'a &'a str>,
    span: &mut Option<Span>,
) -> Result<bool, String> {
    let next = match flag {
        "--all" => Span::All,
        "--since" => {
            let (count, unit) = rest
                .next()
                .and_then(|value| since(value))
                .ok_or("--since takes a count of minutes, hours or days, like 30m, 2h or 7d")?;
            Span::Since(count, unit)
        }
        _ => return Ok(false),
    };
    if span.replace(next).is_some() {
        return Err(format!("{command} takes one of --since and --all"));
    }
    Ok(true)
}

/// Parses a `--since` value: a whole number, at least one, of minutes
/// (`30m`), hours (`2h`) or days (`7d`).
fn since(value: &str) -> Option<(u32, Unit)> {
    let last = value.chars().last()?;
    let unit = match last {
        'm' => Unit::Minutes,
        'h' => Unit::Hours,
        'd' => Unit::Days,
        _ => return None,
    };
    let count: u32 = value.strip_suffix(last)?.parse().ok().filter(|n| *n > 0)?;
    Some((count, unit))
}

/// Returns the options of `cc-shift log`, or the misuse.
fn log(flags: &[&str]) -> Command {
    let mut options = crate::command::log::Options::default();
    let mut span = None;
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        match period_flag("log", flag, &mut rest, &mut span) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(reason) => return Command::Misuse(reason),
        }
        match *flag {
            "--verbose" => options.verbose = true,
            "--json" => options.json = true,
            other => return Command::Misuse(format!("log does not take '{other}'")),
        }
    }
    match span {
        None => {}
        Some(Span::All) => {
            options.since = None;
            "all time".clone_into(&mut options.label);
        }
        Some(Span::Since(count, unit)) => {
            let (seconds, word) = match unit {
                Unit::Minutes => (60, "minute"),
                Unit::Hours => (3600, "hour"),
                Unit::Days => (86_400, "day"),
            };
            options.since = Some(i64::from(count) * seconds);
            let plural = if count == 1 { "" } else { "s" };
            options.label = format!("{count} {word}{plural}");
        }
    }
    Command::Log(options)
}

/// Returns the options of `cc-shift stats`, or the misuse.
fn stats(flags: &[&str]) -> Command {
    let mut options = Options::default();
    let mut span = None;
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        match period_flag("stats", flag, &mut rest, &mut span) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(reason) => return Command::Misuse(reason),
        }
        match *flag {
            "--cost" => options.cost = true,
            "--json" => options.json = true,
            "--per-account" => options.per_account = true,
            "--project" => match rest.next() {
                Some(name) if !name.is_empty() && options.project.is_none() => {
                    options.project = Some((*name).to_owned());
                }
                _ => return Command::Misuse("--project takes one project name".to_owned()),
            },
            other => return Command::Misuse(format!("stats does not take '{other}'")),
        }
    }
    options.period = match span {
        None => Period::Today,
        Some(Span::All) => Period::All,
        Some(Span::Since(count, Unit::Hours)) => Period::Hours(count),
        Some(Span::Since(count, Unit::Days)) => Period::Days(count),
        Some(Span::Since(_, Unit::Minutes)) => {
            return Command::Misuse("stats counts whole hours or days, like 2h or 7d".to_owned());
        }
    };
    Command::Stats(options)
}

/// Returns `command` when no argument follows it, or the misuse.
fn bare(name: &str, rest: &[OsString], command: Command) -> Command {
    match rest.first() {
        None => command,
        Some(extra) => Command::Misuse(format!(
            "{name} takes no arguments, not '{}'",
            extra.to_string_lossy()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, parse};
    use crate::stats::{Options, Period};
    use std::ffi::OsString;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn no_argument_asks_for_help() {
        assert_eq!(parse(args(&[])), Command::Help);
    }

    #[test]
    fn help_spellings_ask_for_help() {
        for word in ["help", "-h", "--help"] {
            assert_eq!(parse(args(&[word])), Command::Help, "{word}");
        }
    }

    #[test]
    fn add_takes_one_name() {
        assert_eq!(
            parse(args(&["add", "member1"])),
            Command::Login(OsString::from("member1"))
        );
    }

    #[test]
    fn add_without_name_is_misuse() {
        assert!(matches!(parse(args(&["add"])), Command::Misuse(_)));
    }

    #[test]
    fn add_with_two_names_is_misuse() {
        assert!(matches!(
            parse(args(&["add", "a", "b"])),
            Command::Misuse(_)
        ));
    }

    #[test]
    fn use_takes_one_name() {
        assert_eq!(
            parse(args(&["use", "member1"])),
            Command::Use(OsString::from("member1"))
        );
        assert!(matches!(parse(args(&["use"])), Command::Misuse(_)));
        assert!(matches!(
            parse(args(&["use", "a", "b"])),
            Command::Misuse(_)
        ));
    }

    #[test]
    fn completion_takes_one_shell() {
        for shell in ["zsh", "powershell"] {
            assert_eq!(
                parse(args(&["completion", shell])),
                Command::Completion(shell.to_owned()),
                "{shell}"
            );
        }
        assert_eq!(
            parse(args(&["completion"])),
            Command::Misuse("completion takes one shell: zsh or powershell".to_owned())
        );
    }

    #[test]
    fn usage_names_both_completion_shells() {
        assert!(
            super::USAGE.contains("completion zsh|powershell"),
            "{}",
            super::USAGE
        );
    }

    #[test]
    fn status_takes_an_optional_json_flag() {
        assert_eq!(
            parse(args(&["status"])),
            Command::Status {
                now: false,
                json: false
            }
        );
        assert_eq!(
            parse(args(&["status", "--json"])),
            Command::Status {
                now: false,
                json: true
            }
        );
        assert!(matches!(
            parse(args(&["status", "--yaml"])),
            Command::Misuse(_)
        ));
    }

    #[test]
    fn uninstall_takes_an_optional_all_flag() {
        assert_eq!(
            parse(args(&["uninstall"])),
            Command::Uninstall { all: false }
        );
        assert_eq!(
            parse(args(&["uninstall", "--all"])),
            Command::Uninstall { all: true }
        );
        assert!(matches!(
            parse(args(&["uninstall", "--force"])),
            Command::Misuse(_)
        ));
    }

    #[test]
    fn stats_counts_today_by_default() {
        assert_eq!(parse(args(&["stats"])), Command::Stats(Options::default()));
    }

    #[test]
    fn stats_options_combine_freely() {
        assert_eq!(
            parse(args(&[
                "stats",
                "--json",
                "--since",
                "30d",
                "--cost",
                "--project",
                "shop"
            ])),
            Command::Stats(Options {
                period: Period::Days(30),
                project: Some("shop".to_owned()),
                cost: true,
                json: true,
                per_account: false,
            })
        );
        assert_eq!(
            parse(args(&["stats", "--since", "2h"])),
            Command::Stats(Options {
                period: Period::Hours(2),
                ..Options::default()
            })
        );
        assert_eq!(
            parse(args(&["stats", "--all"])),
            Command::Stats(Options {
                period: Period::All,
                ..Options::default()
            })
        );
        assert_eq!(
            parse(args(&["stats", "--per-account"])),
            Command::Stats(Options {
                per_account: true,
                ..Options::default()
            })
        );
    }

    #[test]
    fn stats_refuses_bad_options() {
        for words in [
            &["stats", "--since"][..],
            &["stats", "--since", "7"],
            &["stats", "--since", "0d"],
            &["stats", "--since", "7w"],
            &["stats", "--since", "d"],
            &["stats", "--since", "7d", "--all"],
            &["stats", "--all", "--all"],
            &["stats", "--project"],
            &["stats", "--project", "a", "--project", "b"],
            &["stats", "--per-day"],
        ] {
            assert!(
                matches!(parse(args(words)), Command::Misuse(_)),
                "{words:?}"
            );
        }
    }

    #[test]
    fn early_is_an_unknown_command() {
        for words in [&["early"][..], &["early", "on"], &["early", "run"]] {
            assert!(
                matches!(parse(args(words)), Command::Misuse(_)),
                "{words:?}"
            );
        }
    }

    #[test]
    fn list_takes_no_arguments() {
        assert_eq!(parse(args(&["list"])), Command::List);
        assert!(matches!(parse(args(&["list", "x"])), Command::Misuse(_)));
    }

    #[test]
    fn other_word_is_unknown_command() {
        assert_eq!(
            parse(args(&["member1"])),
            Command::Misuse("unknown command 'member1'".to_owned())
        );
    }

    #[test]
    fn leading_dash_is_misuse() {
        assert!(matches!(parse(args(&["--frobnicate"])), Command::Misuse(_)));
    }

    fn log_options(words: &[&str]) -> Result<crate::command::log::Options, String> {
        let mut line = vec!["log"];
        line.extend_from_slice(words);
        match parse(args(&line)) {
            Command::Log(options) => Ok(options),
            Command::Misuse(reason) => Err(reason),
            other => Err(format!("{other:?}")),
        }
    }

    #[test]
    fn log_shows_the_last_24_hours_by_default() {
        assert_eq!(
            log_options(&[]),
            Ok(crate::command::log::Options::default())
        );
    }

    #[test]
    fn log_since_takes_minutes_hours_and_days() {
        let week = log_options(&["--since", "7d"]);
        assert_eq!(
            week.map(|o| (o.since, o.label)),
            Ok((Some(604_800), "7 days".to_owned()))
        );
        let hour = log_options(&["--since", "1h", "--verbose", "--json"]);
        assert_eq!(
            hour.map(|o| (o.since, o.label, o.verbose, o.json)),
            Ok((Some(3600), "1 hour".to_owned(), true, true))
        );
        let minutes = log_options(&["--since", "90m"]);
        assert_eq!(
            minutes.map(|o| (o.since, o.label)),
            Ok((Some(5400), "90 minutes".to_owned()))
        );
    }

    #[test]
    fn log_all_reads_the_whole_history() {
        assert_eq!(log_options(&["--all"]).map(|o| o.since), Ok(None));
    }

    #[test]
    fn log_refuses_a_bad_duration_or_flag() {
        assert!(log_options(&["--since", "7w"]).is_err(), "unknown unit");
        assert!(log_options(&["--since"]).is_err(), "missing value");
        assert!(log_options(&["--yesterday"]).is_err(), "unknown flag");
        assert!(
            log_options(&["--since", "2h", "--all"]).is_err(),
            "one period"
        );
    }

    #[test]
    fn log_and_stats_refuse_a_period_the_same_way() {
        for command in ["log", "stats"] {
            assert_eq!(
                parse(args(&[command, "--since", "7w"])),
                Command::Misuse(
                    "--since takes a count of minutes, hours or days, like 30m, 2h or 7d"
                        .to_owned()
                ),
                "{command}"
            );
            assert_eq!(
                parse(args(&[command, "--all", "--since", "2h"])),
                Command::Misuse(format!("{command} takes one of --since and --all")),
                "{command}"
            );
        }
    }

    #[test]
    fn stats_counts_hours_or_days_not_minutes() {
        assert_eq!(
            parse(args(&["stats", "--since", "30m"])),
            Command::Misuse("stats counts whole hours or days, like 2h or 7d".to_owned())
        );
    }

    #[test]
    fn login_and_add_take_one_name() {
        for word in ["login", "add"] {
            assert_eq!(
                parse(args(&[word, "member1"])),
                Command::Login(OsString::from("member1")),
                "{word}"
            );
            assert_eq!(
                parse(args(&[word])),
                Command::Misuse(format!("{word} needs a profile name"))
            );
        }
    }

    #[test]
    fn status_takes_now_and_json_in_any_order() {
        assert_eq!(
            parse(args(&["status", "--now"])),
            Command::Status {
                now: true,
                json: false
            }
        );
        assert_eq!(
            parse(args(&["status", "--json", "--now"])),
            Command::Status {
                now: true,
                json: true
            }
        );
        for words in [
            &["status", "--now", "--now"][..],
            &["status", "--json", "--json"],
        ] {
            assert!(
                matches!(parse(args(words)), Command::Misuse(_)),
                "{words:?}"
            );
        }
    }

    #[test]
    fn help_lists_the_internal_commands_apart() {
        let (people, internal) = super::USAGE
            .split_once("Run by Claude Code, cc-shift itself and scripts:")
            .expect("the usage has an internal section");
        for word in ["statusline", "hook rate-limit", "refresh", "list"] {
            assert!(internal.contains(&format!("  {word}")), "{word}");
            assert!(!people.contains(&format!("\n  {word}")), "{word}");
        }
        assert!(people.contains("\n  login <name>"));
    }
}
