//! Command-line arguments.

use crate::error::{Error, Result};
use crate::vault::Confirm;

pub const HELP: &str = "\
Stenogram: your own Telegram for Claude Code, one allowed chat at a time.

For the person, in a terminal:
  stenogram login                        log in with a QR code
  stenogram logout                       log out and delete local data
  stenogram allow <chat> [--send]        let Claude read a chat, or also write to it
  stenogram deny <chat>                  close a chat again
  stenogram chats --all                  list every chat, to find names and ids
  stenogram confirm window|claude-code   who approves outgoing messages

For Claude:
  stenogram status                       login, mode and number of allowed chats
  stenogram chats                        allowed chats with unread counts
  stenogram read <chat> [--last N] [--before ID]
  stenogram search <words> [--chat <chat>] [--last N]
  stenogram send <chat> <text> [--reply-to ID]

<chat> is an exact name, part of a name, an id, or the @username the chat was allowed by.
`send` takes no partial names.
Add --json to status, chats, read, search or send for machine-readable output.
Use -- before a text that starts with a dash.

Exit codes: 0 done, 1 failed, 2 wrong usage, 3 not allowed or declined,
4 not logged in, 5 it is unknown whether the message was delivered.
";

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Version,
    Login,
    Logout,
    Status,
    Allow { chat: String, send: bool },
    Deny { chat: String },
    Confirm(Confirm),
    Chats { all: bool },
    Read { chat: String, last: usize, before: Option<i64> },
    Search { query: String, chat: Option<String>, last: usize },
    Send { chat: String, text: String, reply_to: Option<i64> },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Args {
    pub command: Command,
    pub json: bool,
}

/// Every flag with whether it takes a value.
const FLAGS: &[(&str, bool)] = &[
    ("--json", false),
    ("--send", false),
    ("--all", false),
    ("--last", true),
    ("--before", true),
    ("--chat", true),
    ("--reply-to", true),
];

#[derive(Default)]
struct Raw {
    words: Vec<String>,
    flags: Vec<(String, String)>,
}

impl Raw {
    fn read(args: impl Iterator<Item = String>) -> Result<Self> {
        let mut raw = Self::default();
        let mut args = args;
        while let Some(arg) = args.next() {
            if arg == "--" {
                raw.words.extend(args.by_ref());
            } else if arg.starts_with('-') && arg.parse::<i64>().is_err() {
                let (name, inline) = match arg.split_once('=') {
                    Some((name, value)) => (name, Some(value.to_owned())),
                    None => (arg.as_str(), None),
                };
                let Some((_, takes_value)) = FLAGS.iter().find(|(flag, _)| *flag == name) else {
                    return Err(Error::usage(format!("unknown option {name}")));
                };
                let value = match (takes_value, inline) {
                    (false, None) => String::new(),
                    (false, Some(_)) => return Err(Error::usage(format!("{name} takes no value"))),
                    (true, Some(value)) => value,
                    (true, None) => {
                        args.next().ok_or_else(|| Error::usage(format!("{name} needs a value")))?
                    }
                };
                raw.flags.push((name.to_owned(), value));
            } else {
                raw.words.push(arg);
            }
        }
        Ok(raw)
    }

    fn take(&mut self, name: &str) -> Option<String> {
        let at = self.flags.iter().position(|(flag, _)| flag == name)?;
        Some(self.flags.remove(at).1)
    }

    fn number(&mut self, name: &str) -> Result<Option<i64>> {
        self.take(name)
            .map(|v| v.parse().map_err(|_| Error::usage(format!("{name} needs a number"))))
            .transpose()
    }

    fn last(&mut self, default: usize) -> Result<usize> {
        match self.number("--last")? {
            None => Ok(default),
            Some(n @ 1..=1000) => Ok(n as usize),
            Some(_) => Err(Error::usage("--last must be between 1 and 1000")),
        }
    }
}

pub fn parse(args: impl Iterator<Item = String>) -> Result<Args> {
    let mut args = args.peekable();
    match args.peek().map(String::as_str) {
        None | Some("help" | "--help" | "-h") => {
            return Ok(Args { command: Command::Help, json: false });
        }
        Some("--version" | "-V") => return Ok(Args { command: Command::Version, json: false }),
        _ => {}
    }
    // The command comes first: `stenogram --json send …` would slip past a permission
    // rule for `stenogram send *`.
    let name = args.next().unwrap_or_default();
    if name.starts_with('-') {
        return Err(Error::usage("the command comes before its options. Try `stenogram help`"));
    }
    let mut raw = Raw::read(args)?;
    let count = raw.words.len();
    let expect = |n: usize, usage: &str| {
        if count == n { Ok(()) } else { Err(Error::usage(format!("usage: stenogram {usage}"))) }
    };
    let mut words = std::mem::take(&mut raw.words).into_iter();
    let mut word = || words.next().unwrap_or_default();

    let command = match name.as_str() {
        "login" => {
            expect(0, "login")?;
            Command::Login
        }
        "logout" => {
            expect(0, "logout")?;
            Command::Logout
        }
        "status" => {
            expect(0, "status [--json]")?;
            Command::Status
        }
        "allow" => {
            expect(1, "allow <chat> [--send]")?;
            Command::Allow { chat: word(), send: raw.take("--send").is_some() }
        }
        "deny" => {
            expect(1, "deny <chat>")?;
            Command::Deny { chat: word() }
        }
        "confirm" => {
            expect(1, "confirm window|claude-code")?;
            Command::Confirm(
                Confirm::parse(&word())
                    .ok_or_else(|| Error::usage("usage: stenogram confirm window|claude-code"))?,
            )
        }
        "chats" => {
            expect(0, "chats [--all] [--json]")?;
            Command::Chats { all: raw.take("--all").is_some() }
        }
        "read" => {
            expect(1, "read <chat> [--last N] [--before ID] [--json]")?;
            Command::Read { chat: word(), last: raw.last(50)?, before: raw.number("--before")? }
        }
        "search" => {
            expect(1, "search <words> [--chat <chat>] [--last N] [--json]")?;
            Command::Search { query: word(), chat: raw.take("--chat"), last: raw.last(20)? }
        }
        "send" => {
            expect(2, "send <chat> <text> [--reply-to ID] [--json]")?;
            Command::Send { chat: word(), text: word(), reply_to: raw.number("--reply-to")? }
        }
        other => {
            return Err(Error::usage(format!("unknown command {other}. Try `stenogram help`")));
        }
    };
    let has_json = matches!(name.as_str(), "status" | "chats" | "read" | "search" | "send");
    let json = has_json && raw.take("--json").is_some();
    match raw.flags.first() {
        Some((flag, _)) => {
            Err(Error::usage(format!("`stenogram {name}` does not take {flag} here")))
        }
        None => Ok(Args { command, json }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &[&str]) -> Result<Args> {
        parse(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn commands_and_options_in_any_order() {
        let expected = Args {
            command: Command::Read { chat: "Мама".into(), last: 5, before: Some(42) },
            json: true,
        };
        assert_eq!(
            run(&["read", "Мама", "--last", "5", "--before=42", "--json"]).unwrap(),
            expected
        );
        assert_eq!(
            run(&["read", "--json", "--before", "42", "--last=5", "Мама"]).unwrap(),
            expected
        );
    }

    #[test]
    fn negative_ids_are_chats_and_not_options() {
        let args = run(&["read", "-1001234"]).unwrap();
        assert_eq!(args.command, Command::Read { chat: "-1001234".into(), last: 50, before: None });
    }

    #[test]
    fn everything_after_two_dashes_is_text() {
        let args = run(&["send", "--reply-to", "7", "--", "Мама", "--json"]).unwrap();
        assert_eq!(
            args.command,
            Command::Send { chat: "Мама".into(), text: "--json".into(), reply_to: Some(7) }
        );
        assert!(!args.json);
    }

    #[test]
    fn mistakes_are_refused_instead_of_guessed() {
        for args in [
            &["send", "Мама"][..],
            &["send", "Мама", "Буду", "в 7"],
            &["read", "Мама", "--lst", "5"],
            &["read", "Мама", "--last"],
            &["read", "Мама", "--last", "0"],
            &["chats", "--send"],
            &["read", "Мама", "--last", "5", "--last", "6"],
            &["login", "--json"],
            &["confirm", "never"],
            &["--json"],
            &["--json", "send", "Мама", "hi"],
            &["--", "send", "Мама", "hi"],
            &["fly"],
            &["chats", "--json=yes"],
        ] {
            assert_eq!(run(args).unwrap_err().kind, crate::error::Kind::Usage, "{args:?}");
        }
    }

    #[test]
    fn help_without_arguments() {
        assert_eq!(run(&[]).unwrap().command, Command::Help);
        assert_eq!(run(&["--version"]).unwrap().command, Command::Version);
    }
}
