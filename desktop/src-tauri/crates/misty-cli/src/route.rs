//! Which part of Misty a command is for. There is one `misty`, for the person and for every agent: what uses Misty goes
//! to the app, what is about this computer goes to Misty's own program on it, and what works on Misty's code is here,
//! under `misty dev`.

use std::ffi::OsString;

/// About this computer and the person's own chats on it.
const COMPUTER: [&str; 12] = [
    "start",
    "list",
    "resume",
    "follow",
    "hand-over",
    "host",
    "link-phone",
    "data",
    "accounts",
    "profiles",
    "comments",
    "worktree",
];

/// Run here without `dev` in front. Git's hooks call `hook`, and `cloud` is a program of its own.
const HERE: [&str; 4] = ["login", "logout", "cloud", "hook"];

/// Work on Misty's code, which is under `misty dev`.
const ON_THE_CODE: [&str; 9] = [
    "setup", "doctor", "env", "check", "desktop", "mobile", "website", "server", "release",
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// `misty dev …`, with the words after `dev`.
    Dev,
    Here,
    Computer,
    App,
    Help,
    Version,
    /// A command that is under `misty dev`, typed without it.
    NeedsDev,
}

/// The app's own commands about the server it uses. The one for work on Misty is always under `dev`.
const ABOUT_THE_SERVER: [&str; 5] = ["status", "sync", "update", "back-up", "back_up"];

pub(crate) fn words() -> impl Iterator<Item = &'static str> {
    COMPUTER.into_iter().chain(HERE).chain(["dev"])
}

/// `in_chat` is whether an agent typed it in a chat Misty started.
pub(crate) fn place_of(words: &[OsString], in_chat: bool) -> Place {
    let word = |at: usize| words.get(at).and_then(|word| word.to_str());
    let Some(first) = word(0) else {
        return if in_chat || !words.is_empty() {
            Place::App
        } else {
            Place::Help
        };
    };
    match first {
        "dev" => Place::Dev,
        "--version" | "-V" => Place::Version,
        // The app knows its own commands best, and says them all in a chat.
        "help" | "--help" | "-h" if in_chat => Place::App,
        "--help" | "-h" => Place::Help,
        "help" if word(1).is_none() => Place::Help,
        // In a chat this is about the agent's own worktrees.
        "worktree" if in_chat => Place::App,
        // `misty build list-threads` is about the Build page.
        "build" if word(1).is_none_or(|next| next.starts_with('-')) => Place::NeedsDev,
        "server" if word(1).is_some_and(|next| ABOUT_THE_SERVER.contains(&next)) => Place::App,
        first if HERE.contains(&first) => Place::Here,
        first if COMPUTER.contains(&first) => Place::Computer,
        first if ON_THE_CODE.contains(&first) => Place::NeedsDev,
        _ => Place::App,
    }
}

pub(crate) const HELP: &str = "\
misty: one command for Misty, for you and for every agent.

Your chats, from a terminal:
  misty start \"Fix the login\" --folder .   starts a chat
  misty list                               lists your chats
  misty resume <chat> \"And the tests\"      goes on with one
  misty follow <chat>                      shows what it does
  misty hand-over                          moves a session of an agent's own program into Misty

This computer:
  misty host …          signs this computer in, and says what agents may do on it
  misty link-phone      links your phone
  misty worktree, comments, accounts, profiles, data

Your account:
  misty login, misty logout

Misty's own code:
  misty dev             asks what you want to do, one step at a time
  misty dev --help      lists every command, such as misty dev server up and misty dev doctor

Your Misty, while it is open on this computer:
  misty tasks --team Web             lists tasks
  misty task create \"Fix it\" --team Web
  misty mcp list                     the MCP servers of this computer
  misty commands                     lists every command, and misty commands <words> finds one
  misty help teams                   says what the commands of a part take
  misty batch < steps.txt            runs several, and stops at the first that fails
  misty completion zsh               completes commands in zsh, bash or fish
These work in your own terminal window. What can't be undone asks you first.

In a chat, agents also open pages, run commands and use the rest of Misty: misty help, typed there, lists it all.";

#[cfg(test)]
mod tests {
    use super::*;

    fn place(line: &str, in_chat: bool) -> Place {
        let words: Vec<OsString> = line.split_whitespace().map(OsString::from).collect();
        place_of(&words, in_chat)
    }

    #[test]
    fn a_command_means_the_same_for_a_person_and_an_agent() {
        for in_chat in [false, true] {
            for (line, expected) in [
                ("dev server up", Place::Dev),
                ("dev", Place::Dev),
                ("hook pre-commit", Place::Here),
                ("login --server x", Place::Here),
                ("host status", Place::Computer),
                ("list --json", Place::Computer),
                ("open example.com", Place::App),
                ("build list-threads", Place::App),
                ("build", Place::NeedsDev),
                ("server up", Place::NeedsDev),
                ("server", Place::NeedsDev),
                ("server status", Place::App),
                ("server back-up", Place::App),
                ("dev server status", Place::Dev),
                ("tables list", Place::App),
                ("engines list", Place::App),
                ("batch", Place::App),
                ("completion zsh", Place::App),
                ("--version", Place::Version),
            ] {
                assert_eq!(place(line, in_chat), expected, "{line}");
            }
        }
    }

    #[test]
    fn help_in_a_chat_comes_from_the_app() {
        for line in ["", "help", "--help"] {
            assert_eq!(place(line, true), Place::App, "{line}");
            assert_eq!(place(line, false), Place::Help, "{line}");
        }
        // What it is about is only known to the app's own list.
        for line in ["help teams", "help --all", "teams --help"] {
            assert_eq!(place(line, false), Place::App, "{line}");
        }
        for word in words() {
            assert_ne!(place(word, false), Place::App, "{word}");
        }
    }
}
