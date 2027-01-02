//! Which part of Misty a command is for. There is one `misty`, for the person and for every agent: what uses Misty goes
//! to the app, what is about this computer goes to Misty's own program on it, and what works on Misty's code is here.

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

/// Carried out here, wherever it is typed. Git's hooks call `hook`, and `cloud` is a program of its own.
const HERE: [&str; 4] = ["login", "logout", "cloud", "hook"];

/// Work on Misty's code, where `menu` asks what to do. Only who has the code is told of these. `build` and `server` are
/// about the code too, except for what the app has under those names.
const ON_THE_CODE: [&str; 9] = [
    "menu", "setup", "doctor", "env", "check", "desktop", "mobile", "website", "release",
];

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Place {
    Here,
    Computer,
    App,
    Help,
    Version,
}

/// The app's own commands about the server it uses. Every other `misty server …` is about the development one.
const ABOUT_THE_SERVER: [&str; 5] = ["status", "sync", "update", "back-up", "back_up"];

pub(crate) fn words(has_code: bool) -> impl Iterator<Item = &'static str> {
    let on_the_code = ON_THE_CODE.into_iter().filter(move |_| has_code);
    COMPUTER.into_iter().chain(HERE).chain(on_the_code)
}

/// The words without a first one that only says they are about Misty's code. `dev` was needed there once, and scripts
/// may still have it.
pub(crate) fn without_lead(words: &[OsString]) -> &[OsString] {
    match words.first().and_then(|word| word.to_str()) {
        Some("dev" | "menu") => &words[1..],
        _ => words,
    }
}

/// `in_chat` is whether an agent typed it in a chat Misty started, and `has_code` whether Misty's code is on this
/// computer.
pub(crate) fn place_of(words: &[OsString], in_chat: bool, has_code: bool) -> Place {
    let word = |at: usize| words.get(at).and_then(|word| word.to_str());
    let Some(first) = word(0) else {
        return if in_chat || !words.is_empty() {
            Place::App
        } else {
            Place::Help
        };
    };
    match first {
        "dev" => Place::Here,
        "--version" | "-V" => Place::Version,
        // The app knows its own commands best, and says them all in a chat.
        "help" | "--help" | "-h" if in_chat => Place::App,
        "--help" | "-h" => Place::Help,
        "help" if word(1).is_none() => Place::Help,
        // In a chat this is about the agent's own worktrees.
        "worktree" if in_chat => Place::App,
        // `misty build list-threads` is about the Build page.
        "build" | "server" if word(1).is_none_or(|next| next.starts_with('-')) => {
            if has_code {
                Place::Here
            } else {
                Place::App
            }
        }
        "server" if word(1).is_some_and(|next| !ABOUT_THE_SERVER.contains(&next)) => Place::Here,
        first if HERE.contains(&first) || ON_THE_CODE.contains(&first) => Place::Here,
        first if COMPUTER.contains(&first) => Place::Computer,
        _ => Place::App,
    }
}

/// What `misty help` says. Using Misty comes first, and its code is left out where there is none.
pub(crate) fn help(has_code: bool) -> String {
    let code = if has_code { CODE } else { "" };
    format!("{HELP}{code}\n\n{IN_A_CHAT}")
}

const HELP: &str = "\
misty: one command for Misty, for you and for every agent.

Usage: misty <command> [options]

Your Misty, while it is open on this computer:
  misty tasks --team Web             lists tasks
  misty task create \"Fix it\" --team Web
  misty mcp list                     the MCP servers of this computer
  misty commands                     lists every command, and misty commands <words> finds one
  misty help teams                   says what the commands of a part take
  misty batch < steps.txt            runs several, and stops at the first that fails
  misty completion zsh               completes commands in zsh, bash or fish
These work in your own terminal window. What can't be undone asks you first.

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
  misty login, misty logout";

const CODE: &str = "

Misty's own code, which is on this computer:
  misty desktop dev     runs the app
  misty server up       starts the development server; also health, logs, down
  misty menu            asks what you want to do, one step at a time
  misty menu --help     lists the rest, such as misty build, misty check and misty doctor";

const IN_A_CHAT: &str = "In a chat, agents also open pages, run commands and use the rest of Misty: misty help, typed there, lists it all.";

#[cfg(test)]
mod tests {
    use super::*;

    fn place(line: &str, in_chat: bool) -> Place {
        let words: Vec<OsString> = line.split_whitespace().map(OsString::from).collect();
        place_of(&words, in_chat, true)
    }

    #[test]
    fn without_the_code_nothing_is_said_of_it() {
        let place = |line: &str| {
            let words: Vec<OsString> = line.split_whitespace().map(OsString::from).collect();
            place_of(&words, false, false)
        };
        for line in ["build", "server", "server --help", "server status"] {
            assert_eq!(place(line), Place::App, "{line}");
        }
        // Who runs a server of their own may not have the code.
        assert_eq!(place("server reports --ssh my-server"), Place::Here);
        assert!(!help(false).contains("desktop") && help(true).contains("misty desktop dev"));
        assert!(words(true).any(|word| word == "desktop"));
        assert!(!words(false).any(|word| word == "desktop"));
    }

    #[test]
    fn a_command_means_the_same_for_a_person_and_an_agent() {
        for in_chat in [false, true] {
            for (line, expected) in [
                ("desktop dev", Place::Here),
                ("menu", Place::Here),
                ("dev server up", Place::Here),
                ("dev", Place::Here),
                ("hook pre-commit", Place::Here),
                ("login --server x", Place::Here),
                ("host status", Place::Computer),
                ("list --json", Place::Computer),
                ("open example.com", Place::App),
                ("build list-threads", Place::App),
                ("build", Place::Here),
                ("server up", Place::Here),
                ("server health", Place::Here),
                ("server", Place::Here),
                ("server status", Place::App),
                ("server back-up", Place::App),
                ("dev server status", Place::Here),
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
        for word in words(true) {
            assert_ne!(place(word, false), Place::App, "{word}");
        }
    }
}
