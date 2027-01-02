//! What `misty` says about itself: the guide, every command, what one takes, a search by words, and the words a shell
//! can complete. All of it comes from the catalog, so a new command is in it by itself.

use crate::tools::command_line::SHORT;
use crate::tools::{catalog, ActionSpec};

use super::words::{self, flag_for, usage};
use super::{Said, GUIDE, MISTAKE};

/// A search that finds more shows the best of it.
const MOST_FOUND: usize = 25;

/// For whom the help is written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum For {
    AgentInAShell,
    /// Who has the tool read what it says before the first call.
    AgentWithTheTool,
    Person,
}

fn typed(spec: &ActionSpec) -> String {
    format!("{} {}", spec.domain, spec.action.replace('_', "-"))
}

fn names(all: &[&ActionSpec]) -> String {
    let mut text = String::from("Every command:");
    let mut domain = "";
    for spec in all {
        if spec.domain != domain {
            domain = spec.domain;
            text.push_str(&format!("\n  misty {domain}:"));
        }
        text.push_str(&format!(" {}", spec.action.replace('_', "-")));
    }
    text
}

const PERSON: &str = "\
These use the Misty that is open on this computer, as you:
  misty tasks --team Web            lists tasks
  misty task create \"Fix it\" --team Web
  misty spaces messages-read general
  misty mcp list                    the MCP servers on this computer
Names work wherever an ID does. Each also takes --json, --dry-run and --fresh. What can't be undone asks you first.";

const MORE: &str = "\
`misty help teams` or `misty teams --help` says what its commands take, `misty help <words>` finds one, and `misty help --all` says what each does.";

/// Every command with what it does, one line each.
fn everything(all: &[&ActionSpec]) -> String {
    let mut text = String::new();
    let mut domain = "";
    for spec in all {
        if spec.domain != domain {
            domain = spec.domain;
            text.push_str(&format!("misty {domain}\n"));
        }
        let action = spec.action.replace('_', "-");
        text.push_str(&format!("  {action}  {}\n", spec.title));
    }
    text
}

/// The commands all of these words are about, the best first.
fn found<'a>(all: &[&'a ActionSpec], about: &[String]) -> Vec<&'a ActionSpec> {
    let about: Vec<String> = about
        .iter()
        .flat_map(|words| words.split_whitespace())
        .map(|word| word.trim_matches(['"', '\'', '?', '.', ',']).to_lowercase())
        // `tasks` also finds `task`.
        .map(|word| match word.strip_suffix('s') {
            Some(one) if one.len() > 2 => one.to_owned(),
            _ => word,
        })
        .filter(|word| !word.is_empty())
        .collect();
    if about.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(usize, &ActionSpec)> = all
        .iter()
        .filter_map(|spec| {
            let name = typed(spec);
            let title = spec.title.to_lowercase();
            let rest = spec.summary.to_lowercase();
            let mut far = 0;
            for word in &about {
                far += if name.contains(word.as_str()) {
                    0
                } else if title.contains(word.as_str()) {
                    1
                } else if rest.contains(word.as_str()) {
                    3
                } else {
                    return None;
                };
            }
            Some((far, *spec))
        })
        .collect();
    ranked.sort_by_key(|(far, _)| *far);
    ranked.into_iter().map(|(_, spec)| spec).collect()
}

fn search(all: &[&ActionSpec], about: &[String]) -> Option<String> {
    let found = found(all, about);
    let lines: Vec<String> = found
        .iter()
        .take(MOST_FOUND)
        .map(|spec| format!("{}\n    {}", usage(spec), spec.title))
        .collect();
    if lines.is_empty() {
        return None;
    }
    let more = found.len().saturating_sub(MOST_FOUND);
    let more = if more > 0 {
        format!("\n{more} more. Add a word to find fewer.")
    } else {
        String::new()
    };
    Some(format!("{}{more}", lines.join("\n")))
}

/// What was asked: `help …`, `commands …`, `completion …`, or a command with `--help`.
pub(super) fn about(words: &[String], all: &[&ActionSpec], reader: For) -> Said {
    let first = words.first().map(String::as_str);
    let named = matches!(first, Some("help" | "guide" | "commands" | "completion"));
    let rest: Vec<String> = words[usize::from(named)..]
        .iter()
        .filter(|word| !matches!(word.as_str(), "--help" | "-h" | "--json"))
        .cloned()
        .collect();
    // What belongs together is together, wherever in the catalog it is.
    let mut all = all.to_vec();
    all.sort_by_key(|spec| spec.domain);
    let all = all.as_slice();
    match first {
        Some("commands") => commands(all, &rest),
        Some("completion") => completion(rest.first().map(String::as_str), all),
        _ => help(all, &rest, reader),
    }
}

fn help(all: &[&ActionSpec], about: &[String], reader: For) -> Said {
    let (flags, about): (Vec<&String>, Vec<&String>) =
        about.iter().partition(|word| word.starts_with("--"));
    let about: Vec<String> = about.into_iter().cloned().collect();
    if flags.iter().any(|flag| *flag == "--all") {
        return Said::ok(format!("{}\n{MORE}", everything(all)));
    }
    let Some(first) = about.first() else {
        let start = match reader {
            For::AgentInAShell => format!("{}\n\n", GUIDE.trim_end()),
            For::AgentWithTheTool => String::new(),
            For::Person => format!("{PERSON}\n\n"),
        };
        let code = if reader == For::Person || !misty_cli::has_code() {
            ""
        } else {
            "\n\nTo work on Misty's own code, `misty menu --help` in a shell lists the commands that set it up, run it and check it."
        };
        return Said::ok(format!("{start}{}\n\n{MORE}{code}", names(all)));
    };
    if about.len() == 1 && words::is_domain(first) {
        let lines: Vec<String> = all
            .iter()
            .filter(|spec| spec.domain == first)
            .map(|spec| format!("{}\n    {}", usage(spec), spec.summary))
            .collect();
        if lines.is_empty() {
            return Said::no(MISTAKE, format!("{first} can't be used here."));
        }
        return Said::ok(lines.join("\n"));
    }
    match words::action_of(&about) {
        Ok((spec, used)) if used == about.len() => Said::ok(words::help_for(spec)),
        other => match (search(all, &about), other) {
            (Some(text), _) => Said::ok(text),
            (None, Ok((spec, _))) => Said::ok(words::help_for(spec)),
            (None, Err(why)) => Said::no(MISTAKE, why),
        },
    }
}

/// `misty commands <words>`: a search and nothing else. Without words it is the whole list.
fn commands(all: &[&ActionSpec], about: &[String]) -> Said {
    let about: Vec<String> = about
        .iter()
        .filter(|word| !word.starts_with("--"))
        .cloned()
        .collect();
    if about.is_empty() {
        return Said::ok(everything(all));
    }
    match search(all, &about) {
        Some(text) => Said::ok(text),
        None => Said::ok(format!("No command is about \"{}\".", about.join(" "))),
    }
}

/// Flags every command takes.
const ALWAYS: [&str; 5] = ["--json", "--dry-run", "--fresh", "--args", "--help"];

fn flags(spec: &ActionSpec) -> Vec<String> {
    let own = spec.allowed_fields.iter().map(|field| flag_for(field));
    own.chain(ALWAYS.iter().map(|flag| (*flag).to_owned()))
        .collect()
}

/// What a shell needs to complete the words of `misty`, for `zsh`, `bash` or `fish`.
fn completion(shell: Option<&str>, all: &[&ActionSpec]) -> Said {
    let mut domains: Vec<&str> = all.iter().map(|spec| spec.domain).collect();
    domains.dedup();
    let mut first: Vec<&str> = domains.clone();
    let here = |(_, domain, action): &(&str, &str, &str)| {
        all.iter()
            .any(|spec| spec.domain == *domain && spec.action == *action)
    };
    first.extend(
        SHORT
            .iter()
            .filter(|short| here(short))
            .map(|short| short.0),
    );
    first.extend(misty_cli::words());
    first.extend(["help", "commands", "completion", "batch"]);
    first.sort_unstable();
    first.dedup();
    let actions = |domain: &str| -> String {
        let of = all.iter().filter(|spec| spec.domain == domain);
        of.map(|spec| spec.action.replace('_', "-"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let first = first.join(" ");
    let mut out = String::new();
    match shell {
        Some("zsh") => {
            out.push_str("#compdef misty\n_misty() {\n  case $CURRENT in\n");
            out.push_str(&format!(
                "    2) compadd -- {first} ;;\n    3) case $words[2] in\n"
            ));
            for domain in &domains {
                out.push_str(&format!(
                    "      {domain}) compadd -- {} ;;\n",
                    actions(domain)
                ));
            }
            out.push_str("    esac ;;\n    *) case \"$words[2] $words[3]\" in\n");
            for spec in all {
                let (name, flags) = (typed(spec), flags(spec).join(" "));
                out.push_str(&format!("      \"{name}\") compadd -- {flags} ;;\n"));
            }
            out.push_str("    esac\n    _files ;;\n  esac\n}\nif [[ $funcstack[1] == _misty ]]; then _misty \"$@\"; else compdef _misty misty; fi\n");
        }
        Some("bash") => {
            out.push_str("_misty() {\n  local cur=\"${COMP_WORDS[COMP_CWORD]}\" all=\"\"\n  case $COMP_CWORD in\n");
            out.push_str(&format!(
                "    1) all=\"{first}\" ;;\n    2) case \"${{COMP_WORDS[1]}}\" in\n"
            ));
            for domain in &domains {
                out.push_str(&format!("      {domain}) all=\"{}\" ;;\n", actions(domain)));
            }
            out.push_str("    esac ;;\n    *) case \"${COMP_WORDS[1]} ${COMP_WORDS[2]}\" in\n");
            for spec in all {
                let (name, flags) = (typed(spec), flags(spec).join(" "));
                out.push_str(&format!("      \"{name}\") all=\"{flags}\" ;;\n"));
            }
            out.push_str("    esac ;;\n  esac\n  COMPREPLY=($(compgen -W \"$all\" -- \"$cur\"))\n}\ncomplete -o default -F _misty misty\n");
        }
        Some("fish") => {
            out.push_str("function __misty_at\n  set -l words (commandline -opc)\n  test (count $words) -ge (math (count $argv) + 1); or return 1\n  for at in (seq (count $argv))\n    test \"$words[(math $at + 1)]\" = \"$argv[$at]\"; or return 1\n  end\nend\n");
            out.push_str(&format!(
                "complete -c misty -n 'test (count (commandline -opc)) -eq 1' -f -a '{first}'\n"
            ));
            for domain in &domains {
                out.push_str(&format!(
                    "complete -c misty -n '__misty_at {domain}; and test (count (commandline -opc)) -eq 2' -f -a '{}'\n",
                    actions(domain)
                ));
            }
            for spec in all {
                for flag in flags(spec) {
                    out.push_str(&format!(
                        "complete -c misty -n '__misty_at {}' -l {}\n",
                        typed(spec),
                        flag.trim_start_matches('-')
                    ));
                }
            }
        }
        _ => {
            return Said::no(
                MISTAKE,
                "Name your shell: misty completion zsh, bash or fish.\n  zsh   misty completion zsh > \"${fpath[1]}/_misty\"\n  bash  add to ~/.bashrc: source <(misty completion bash)\n  fish  misty completion fish > ~/.config/fish/completions/misty.fish",
            );
        }
    }
    Said::ok(out)
}

/// What the person can use from a terminal of their own.
pub(super) fn for_person() -> Vec<&'static ActionSpec> {
    catalog()
        .iter()
        .filter(|spec| crate::host::mcp::mcp_server::person::serves(spec))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(about: &[&str]) -> Said {
        let about: Vec<String> = about.iter().map(|word| (*word).to_owned()).collect();
        help(&for_person(), &about, For::Person)
    }

    #[test]
    fn words_find_a_command_and_a_wrong_name_says_what_was_meant() {
        let text = said(&["move", "task"]).text;
        assert!(text.starts_with("misty teams task-move"), "{text}");
        assert!(said(&["teams"]).text.contains("misty teams task-create"));
        assert!(said(&["teams", "task-create"]).text.contains("--title"));
        let wrong = said(&["taems"]);
        assert_eq!(wrong.code, MISTAKE);
        assert!(wrong.text.contains("misty teams"), "{}", wrong.text);
    }

    #[test]
    fn all_of_it_stays_short_enough_to_read() {
        let all: Vec<&ActionSpec> = catalog().iter().collect();
        let text = help(&all, &["--all".to_owned()], For::AgentInAShell).text;
        assert!(text.len() < 40_000, "{}", text.len());
        for spec in all {
            assert!(text.contains(&spec.action.replace('_', "-")));
        }
    }

    #[test]
    fn every_shell_gets_every_command() {
        for shell in ["zsh", "bash", "fish"] {
            let text = completion(Some(shell), &for_person()).text;
            assert!(
                text.contains("teams task-create") && text.contains("resume"),
                "{shell}"
            );
            assert!(text.contains("due"), "{shell}");
        }
        assert_eq!(completion(Some("tcsh"), &for_person()).code, MISTAKE);
    }
}
