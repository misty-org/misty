//! `misty …` typed by the person in a terminal of their own, outside any chat. It asks the Misty that runs for them on
//! this computer, which makes sure it is them (`person`), and shows what it says. What can't be brought back is only done
//! after they said yes here. Help and completions need nobody to answer, so they work while Misty is closed too.

use std::io::{BufRead as _, IsTerminal as _, Write as _};
use std::path::PathBuf;

use misty_cli::from_app;
use serde_json::{json, Value};

use super::{help, wants_json, Said, FAILED, MISTAKE, REFUSED};
use crate::host::cli_tools::chats;

const IN_A_RUN: &str = "This works only in a terminal of the person's own, not in an agent's run.";

fn no(code: i32, why: impl Into<String>) -> Box<Said> {
    Box::new(Said::no(code, why))
}

fn show(said: Said, words: &[String]) -> i32 {
    let said = if wants_json(words) {
        said.for_programs()
    } else {
        said
    };
    from_app::print(&said.wire())
}

/// Where the Misty that runs for the person listens.
fn running(account: Option<&str>) -> Result<PathBuf, String> {
    let mut running = chats::running()?;
    if let Some(wanted) = account {
        running.retain(|paths| paths.session == wanted);
    }
    match running.as_slice() {
        [only] => Ok(only.api_socket.clone()),
        [] => Err("Misty isn't running for you on this computer. Open it and sign in.".to_owned()),
        several => {
            let names: Vec<&str> = several.iter().map(|paths| paths.session.as_str()).collect();
            Err(format!(
                "Misty runs for more than one account here. Put one first: misty --account {}",
                names.join(" | ")
            ))
        }
    }
}

fn says_yes(question: &str) -> bool {
    let input = std::io::stdin();
    let mut screen = std::io::stderr();
    if !input.is_terminal() || !screen.is_terminal() {
        eprintln!("{question}\nmisty: nothing was done. Run it by itself in a terminal, where you can say yes.");
        return false;
    }
    let _ = write!(screen, "{question}\nGo on? [y/N] ").and_then(|()| screen.flush());
    let mut answer = String::new();
    input.lock().read_line(&mut answer).is_ok()
        && matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

/// Runs one command and gives its exit code.
fn one(socket: &std::path::Path, words: &[String], input: Option<&str>) -> Result<i32, Box<Said>> {
    let folder = std::env::current_dir().unwrap_or_default();
    let mut yes: Option<String> = None;
    loop {
        let said = from_app::ask(
            socket,
            &json!({
                "id": 1,
                "method": "person",
                "params": { "words": words, "input": input, "folder": folder, "yes": yes },
            }),
        )
        .map_err(|trouble| {
            let code = if trouble.is_refused { REFUSED } else { FAILED };
            no(code, trouble.why)
        })?;
        // The same question twice means the yes didn't count.
        let question = said["ask"].as_str().map(str::to_owned);
        let Some(question) = question.filter(|question| yes.as_ref() != Some(question)) else {
            return Ok(from_app::print(&said));
        };
        if wants_json(words) && !std::io::stdin().is_terminal() {
            return Ok(from_app::print(&said));
        }
        if !says_yes(&question) {
            return Ok(REFUSED);
        }
        yes = Some(question);
    }
}

fn typed(words: &[String]) -> Result<i32, Box<Said>> {
    let failed = |why: String| no(FAILED, why);
    let (account, words) = match words {
        [flag, account, rest @ ..] if flag == "--account" => (Some(account.as_str()), rest),
        words => (None, words),
    };
    let first = words.first().map(String::as_str);
    let asks_help = |word: &String| matches!(word.as_str(), "--help" | "-h");
    if matches!(
        first,
        None | Some("help" | "guide" | "commands" | "completion")
    ) || words.iter().any(asks_help)
    {
        let all = help::for_person();
        return Ok(show(help::about(words, &all, help::For::Person), words));
    }
    let set = |name: &str| std::env::var_os(name).is_some();
    if set(crate::host::api::SOCKET_ENV) || set(crate::host::api::TOKEN_ENV) {
        return Err(no(REFUSED, IN_A_RUN));
    }
    let input = from_app::typed_in(words).map_err(failed)?;
    let socket = running(account).map_err(failed)?;
    if first != Some("batch") {
        return one(&socket, words, input.as_deref());
    }
    // Each is asked for by itself, so that a yes is only ever for one of them.
    let commands = crate::tools::command_line::split(input.as_deref().unwrap_or_default())
        .map_err(|why| no(MISTAKE, why))?;
    for mut command in commands.into_iter().filter(|words| !words.is_empty()) {
        if command[0] == "batch" {
            return Err(no(MISTAKE, "A batch can't hold another one."));
        }
        if wants_json(words) && !wants_json(&command) {
            command.push("--json".to_owned());
        }
        let code = one(&socket, &command, None)?;
        if code != 0 {
            eprintln!("misty: stopped at `misty {}`.", command.join(" "));
            return Ok(code);
        }
    }
    Ok(0)
}

pub(crate) fn run(words: &[String]) -> i32 {
    typed(words).unwrap_or_else(|said| show(*said, words))
}

/// What the person typed, as it came over the socket.
pub(crate) fn read(params: &Value) -> super::Typed {
    super::Typed {
        words: params["words"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|word| word.as_str().map(str::to_owned))
            .collect(),
        input: params["input"].as_str().map(str::to_owned),
        folder: params["folder"].as_str().unwrap_or_default().to_owned(),
        as_tool: false,
        yes: params["yes"].as_str().map(str::to_owned),
    }
}
