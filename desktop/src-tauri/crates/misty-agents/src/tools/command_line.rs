//! The words of a `misty` command: which action they name, and how a typed line falls into words. An agent types them in
//! its shell or gives them to the one tool called `misty`, and both mean the same.

use crate::tools::{catalog, lookup, ActionSpec};

pub(crate) const SHORT: &[(&str, &str, &str)] = &[
    ("open", "browser", "open"),
    ("search", "browser", "search"),
    ("read", "browser", "read"),
    ("look", "browser", "snapshot"),
    ("find", "browser", "find"),
    ("click", "browser", "click"),
    ("type", "browser", "type"),
    ("scroll", "browser", "scroll"),
    ("screenshot", "browser", "visual"),
    ("close", "browser", "close"),
    ("go", "app", "navigate"),
    ("notify", "app", "notify"),
    ("tasks", "teams", "task_list"),
    ("spaces", "spaces", "list"),
    ("recall", "memory", "recall"),
    ("remember", "memory", "remember"),
];

/// Commands that say nothing of anyone's.
const PLAIN: [&str; 20] = [
    // What it waited for was read before.
    "wait",
    "help",
    "commands",
    "completion",
    "guide",
    "dev",
    "login",
    "logout",
    "hook",
    "cloud",
    // Work on Misty's own code.
    "menu",
    "setup",
    "doctor",
    "env",
    "check",
    "desktop",
    "mobile",
    "website",
    "release",
    "--help",
];

pub(crate) fn plain(word: &str) -> String {
    word.chars()
        .filter(|c| *c != '-' && *c != '_')
        .flat_map(char::to_lowercase)
        .collect()
}

fn in_domain(domain: &str, action: &str) -> Option<&'static ActionSpec> {
    let action = plain(action);
    catalog()
        .iter()
        .find(|spec| spec.domain == domain && plain(spec.action) == action)
}

pub(crate) fn is_domain(word: &str) -> bool {
    catalog().iter().any(|spec| spec.domain == word)
}

/// How many letters are to be changed to make one word the other.
fn apart(one: &str, other: &str) -> usize {
    let other: Vec<char> = other.chars().collect();
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (at, letter) in one.chars().enumerate() {
        let mut before = row[0];
        row[0] = at + 1;
        for (next, same) in other.iter().enumerate() {
            let changed = before + usize::from(*same != letter);
            before = row[next + 1];
            row[next + 1] = changed.min(before + 1).min(row[next] + 1);
        }
    }
    row[other.len()]
}

/// What someone most likely meant by a word there is no command for.
fn meant<'a>(word: &str, known: impl Iterator<Item = &'a str>) -> Option<String> {
    let word = plain(word);
    let near = 1 + word.len() / 4;
    known
        .map(|one| (apart(&word, &plain(one)), one))
        .filter(|(apart, one)| *apart <= near || (word.len() > 3 && plain(one).contains(&word)))
        .min_by_key(|(apart, _)| *apart)
        .map(|(_, one)| one.replace('_', "-"))
}

/// The action the first words name, and how many of them did.
pub(crate) fn action_of(words: &[String]) -> Result<(&'static ActionSpec, usize), String> {
    let first = words.first().map(String::as_str).unwrap_or_default();
    if let Some(next) = words.get(1) {
        if let Some(spec) = in_domain(first, next) {
            return Ok((spec, 2));
        }
        if first == "task" {
            if let Some(spec) = in_domain("teams", &format!("task{next}")) {
                return Ok((spec, 2));
            }
        }
    }
    if let Some(spec) = first
        .split_once(['.', '_'])
        .and_then(|(domain, action)| in_domain(domain, action))
    {
        return Ok((spec, 1));
    }
    let short = SHORT
        .iter()
        .find(|(word, _, _)| *word == first)
        .and_then(|(_, domain, action)| lookup(domain, action));
    // `misty spaces` lists them, but `misty spaces mesages-read` is a mistake.
    // A search takes words of its own, so those are never one.
    let mistyped = is_domain(first)
        && words.get(1).is_some_and(|next| !next.starts_with('-'))
        && short.is_none_or(|spec| spec.required_fields.is_empty());
    match short {
        Some(spec) if !mistyped => Ok((spec, 1)),
        _ if is_domain(first) => Err(match words.get(1) {
            Some(next) => {
                let all = catalog().iter().filter(|spec| spec.domain == first);
                let hint = meant(next, all.map(|spec| spec.action))
                    .map(|action| format!(" Did you mean `misty {first} {action}`?"));
                format!(
                    "{first} has no command \"{next}\".{} Run `misty help {first}`.",
                    hint.unwrap_or_default()
                )
            }
            None => format!("Say what to do with {first}. Run `misty help {first}`."),
        }),
        _ => {
            let short = SHORT.iter().map(|(word, _, _)| *word);
            let known = catalog().iter().map(|spec| spec.domain).chain(short);
            let hint = meant(first, known).map(|word| format!(" Did you mean `misty {word}`?"));
            Err(format!(
                "There is no command \"{first}\".{} Run `misty help` to see them all, or `misty commands <words>` to find one.",
                hint.unwrap_or_default()
            ))
        }
    }
}

/// The commands in a line, each as its words without `misty` in front. Quotes work as in a shell, and `&&` or a new line
/// starts the next command. Nothing else of a shell does.
pub(crate) fn split(line: &str) -> Result<Vec<Vec<String>>, String> {
    let mut commands = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        match (quote, letter) {
            (Some('"'), '\\') if matches!(letters.peek(), Some('"' | '\\')) => {
                word.get_or_insert_default().extend(letters.next());
            }
            (Some(open), letter) if open == letter => quote = None,
            (Some(_), letter) => word.get_or_insert_default().push(letter),
            (None, '"' | '\'') => {
                quote = Some(letter);
                word.get_or_insert_default();
            }
            // Before anything else it is part of a path on Windows.
            (None, '\\') if matches!(letters.peek(), Some('"' | '\'' | ' ')) => {
                word.get_or_insert_default().extend(letters.next());
            }
            (None, '\\') if letters.peek() == Some(&'\n') => {
                letters.next();
            }
            (None, '\n') => {
                words.extend(word.take());
                commands.push(std::mem::take(&mut words));
            }
            (None, letter) if letter.is_whitespace() => words.extend(word.take()),
            // In the middle of a word it belongs to it, as in an address.
            (None, '&') if word.is_none() && letters.peek() == Some(&'&') => {
                letters.next();
                commands.push(std::mem::take(&mut words));
            }
            (None, letter) => word.get_or_insert_default().push(letter),
        }
    }
    if quote.is_some() {
        return Err("A quote isn't closed.".to_owned());
    }
    words.extend(word);
    commands.push(words);
    for words in &mut commands {
        if words.first().is_some_and(|first| first == "misty") {
            words.remove(0);
        }
    }
    let several = commands.len() > 1;
    commands.retain(|words| !(several && words.is_empty()));
    Ok(commands)
}

/// What the `misty` commands in a shell line could have read, as the parts of Misty they use. None stands for one that
/// can't be told, which could have read anything.
pub(crate) fn areas_in(line: &str) -> Vec<Option<&'static str>> {
    let divides = |c: char| c.is_whitespace() || "\"'`;|&()".contains(c);
    let mut areas = Vec::new();
    let mut starts = true;
    let mut rest = line;
    while !rest.is_empty() {
        let end = rest.find(divides).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        if !word.is_empty() {
            let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
            if matches!(name, "misty" | "misty.exe") {
                let next = after.trim_start_matches(|c: char| " \"'".contains(c));
                let next = &next[..next.find(divides).unwrap_or(next.len())];
                match area_of(next) {
                    Some(area) => areas.push(Some(area)),
                    // Elsewhere in a line it is most likely only the name.
                    None if starts && !next.is_empty() && !PLAIN.contains(&next) => {
                        areas.push(None);
                    }
                    None => {}
                }
            }
            starts = false;
        }
        let Some(gap) = after.chars().next() else {
            break;
        };
        starts = starts || (!gap.is_whitespace() || gap == '\n');
        rest = &after[gap.len_utf8()..];
    }
    areas
}

/// What commands given to the tool `misty` could have read, in the same way.
pub(crate) fn areas_typed(line: &str) -> Vec<Option<&'static str>> {
    // A line that can't be read runs nothing.
    let Ok(commands) = split(line) else {
        return Vec::new();
    };
    commands
        .iter()
        .filter_map(|words| words.first())
        .filter(|first| !PLAIN.contains(&first.as_str()))
        .map(|first| area_of(first))
        .collect()
}

/// The whole name of the first action a line names, such as `browser.open`.
pub fn first_action(line: &str) -> Option<String> {
    let commands = split(line).ok()?;
    let (spec, _) = action_of(commands.first()?).ok()?;
    Some(spec.full_name())
}

/// The part of Misty a command's first word names.
pub(crate) fn area_of(first: &str) -> Option<&'static str> {
    match first {
        "task" => return Some("teams"),
        // It ends with what the page says.
        "sign-in" => return Some("browser"),
        _ => {}
    }
    if let Some((_, domain, _)) = SHORT.iter().find(|(word, _, _)| *word == first) {
        return Some(domain);
    }
    let named = first.split(['.', '_']).next().unwrap_or(first);
    catalog()
        .iter()
        .map(|spec| spec.domain)
        .find(|domain| *domain == named)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_line_falls_into_commands_as_in_a_shell() {
        let split = |line: &str| split(line).unwrap();
        assert_eq!(
            split(r#"misty open "https://a.b/?x=1&&y=2" && find 'two words'"#),
            [
                vec!["open", "https://a.b/?x=1&&y=2"],
                vec!["find", "two words"]
            ]
        );
        assert_eq!(split("tasks\nmisty spaces\n"), [["tasks"], ["spaces"]]);
        assert_eq!(
            split(r#"type "say \"hi\"" --args '{"a":"b c"}'"#),
            [["type", "say \"hi\"", "--args", r#"{"a":"b c"}"#]]
        );
        assert_eq!(split(r"read C:\Users\me"), [["read", r"C:\Users\me"]]);
        assert_eq!(split("close \"\""), [["close", ""]]);
        assert_eq!(split(""), [Vec::<String>::new()]);
        assert!(super::split("open \"a").is_err());
    }

    #[test]
    fn a_wrong_word_says_what_was_meant() {
        let why = |line: &str| action_of(&split(line).unwrap()[0]).unwrap_err();
        let (spec, _) = action_of(&split("search \"best ramen\"").unwrap()[0]).unwrap();
        assert_eq!(spec.full_name(), "browser.search");
        assert!(why("taems list").contains("`misty teams`"));
        assert!(why("teams task-crate").contains("`misty teams task-create`"));
        assert!(!why("zzzzzzzzzz").contains("Did you mean"));
        assert_eq!(apart("kitten", "sitting"), 3);
        assert_eq!(apart("", "ab"), 2);
    }

    #[test]
    fn what_the_tool_was_given_is_known_too() {
        for (line, areas) in [
            (
                "open example.com && tasks",
                vec![Some("browser"), Some("teams")],
            ),
            ("misty spaces messages-read general", vec![Some("spaces")]),
            ("sign-in \"to read it\"", vec![Some("browser")]),
            ("help teams", vec![]),
            ("commands move a task", vec![]),
            // What is in it came from somewhere else.
            ("batch", vec![None]),
            ("something", vec![None]),
            ("open \"a", vec![]),
        ] {
            assert_eq!(areas_typed(line), areas, "{line}");
        }
        assert_eq!(first_action("go tasks").as_deref(), Some("app.navigate"));
        assert_eq!(first_action("nothing like it"), None);
    }

    #[test]
    fn what_a_shell_line_could_have_read_is_known() {
        for (line, areas) in [
            ("misty open example.com", vec![Some("browser")]),
            (
                "cd a && misty spaces messages-read x | head",
                vec![Some("spaces")],
            ),
            (
                "/bin/zsh -lc 'misty task create \"a\"'",
                vec![Some("teams")],
            ),
            ("A=1 /x/bin/misty library.list", vec![Some("library")]),
            (
                "misty tasks; misty recall x",
                vec![Some("teams"), Some("memory")],
            ),
            ("misty \"$what\"", vec![None]),
            ("misty nothing-like-it", vec![None]),
            ("misty wait", vec![]),
            ("misty desktop dev", vec![]),
            ("misty dev server up", vec![]),
            ("cd misty && ls", vec![]),
            ("ls misty src", vec![]),
        ] {
            assert_eq!(areas_in(line), areas, "{line}");
        }
    }
}
