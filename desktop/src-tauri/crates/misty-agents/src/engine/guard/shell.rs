//! Reads a command the way a shell does: quotes, variables, pipes, chains, redirects and here-documents. It keeps
//! what it can't know, such as a variable nobody set here, as unknown instead of guessing.

/// Stands for text nobody can know before the command runs.
pub const UNKNOWN: char = '\u{E000}';
/// An unquoted `*`, `?`, `{`, `,` and `}`. A quoted one is an ordinary character.
pub const STAR: char = '\u{E001}';
pub const ANY: char = '\u{E002}';
const OPEN: char = '\u{E003}';
const COMMA: char = '\u{E004}';
const CLOSE: char = '\u{E005}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Text(String),
    Quoted(String),
    /// What is inside `${...}`, and whether it is quoted.
    Var(String, bool),
    /// What is inside `$(...)` or backticks, and whether it is quoted.
    Run(String, bool),
}

pub type Word = Vec<Part>;

/// How a command is joined to the one before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    Next,
    And,
    Or,
    Pipe,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redirect {
    pub op: &'static str,
    pub to: Word,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub join: Join,
    pub words: Vec<Word>,
    pub redirects: Vec<Redirect>,
    /// What a here-document or here-string gives the command to read.
    pub typed: Option<Word>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Run(Command),
    /// A subshell starts or ends: a `cd` in it doesn't last.
    Enter,
    Leave,
}

struct Reader<'a> {
    text: &'a [char],
    at: usize,
}

impl Reader<'_> {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.text.get(self.at + ahead).copied()
    }

    fn next(&mut self) -> Option<char> {
        let next = self.peek(0);
        self.at += usize::from(next.is_some());
        next
    }

    fn takes(&mut self, wanted: &str) -> bool {
        let found = wanted
            .chars()
            .enumerate()
            .all(|(ahead, one)| self.peek(ahead) == Some(one));
        if found {
            self.at += wanted.chars().count();
        }
        found
    }

    fn until(&mut self, end: char) -> String {
        let mut text = String::new();
        while let Some(one) = self.next().filter(|one| *one != end) {
            text.push(one);
        }
        text
    }

    /// The text up to the closing bracket that belongs to an opening one already read.
    fn nested(&mut self, open: char, close: char) -> String {
        let mut text = String::new();
        let mut depth = 1;
        while let Some(one) = self.next() {
            match one {
                '\\' => {
                    text.push(one);
                    text.extend(self.next());
                    continue;
                }
                '\'' | '"' => {
                    text.push(one);
                    while let Some(inner) = self.next() {
                        text.push(inner);
                        if inner == '\\' && one == '"' {
                            text.extend(self.next());
                        } else if inner == one {
                            break;
                        }
                    }
                    continue;
                }
                one if one == open => depth += 1,
                one if one == close => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            text.push(one);
        }
        text
    }

    /// What follows a `$`.
    fn dollar(&mut self, quoted: bool) -> Part {
        match self.peek(0) {
            Some('(') if self.peek(1) == Some('(') => {
                self.at += 1;
                self.at += 1;
                self.nested('(', ')');
                self.takes(")");
                Part::Quoted("0".into())
            }
            Some('(') => {
                self.at += 1;
                Part::Run(self.nested('(', ')'), quoted)
            }
            Some('{') => {
                self.at += 1;
                Part::Var(self.nested('{', '}'), quoted)
            }
            Some('\'') if !quoted => {
                self.at += 1;
                Part::Quoted(self.escaped())
            }
            Some('"') if !quoted => Part::Text(String::new()),
            Some(one) if one.is_ascii_alphabetic() || one == '_' => {
                let mut name = String::new();
                while let Some(one) = self
                    .peek(0)
                    .filter(|one| one.is_ascii_alphanumeric() || *one == '_')
                {
                    name.push(one);
                    self.at += 1;
                }
                Part::Var(name, quoted)
            }
            Some(one) if one.is_ascii_digit() || "@*#?$!-".contains(one) => {
                self.at += 1;
                Part::Var(one.to_string(), quoted)
            }
            _ => Part::Quoted("$".into()),
        }
    }

    /// `$'...'`, where `\n` and the like mean what they mean in C.
    fn escaped(&mut self) -> String {
        let mut text = String::new();
        while let Some(one) = self.next() {
            match one {
                '\'' => break,
                '\\' => match self.next() {
                    Some('n') => text.push('\n'),
                    Some('t') => text.push('\t'),
                    Some('x') => {
                        let digits: String = (0..2)
                            .map_while(|_| {
                                let digit = self.peek(0).filter(char::is_ascii_hexdigit)?;
                                self.at += 1;
                                Some(digit)
                            })
                            .collect();
                        let code = u32::from_str_radix(&digits, 16).ok();
                        text.push(code.and_then(char::from_u32).unwrap_or(UNKNOWN));
                    }
                    Some(digit @ '0'..='7') => {
                        let mut code = digit.to_digit(8).unwrap_or(0);
                        while let Some(more) = self.peek(0).and_then(|one| one.to_digit(8)) {
                            code = (code * 8 + more) % 512;
                            self.at += 1;
                        }
                        text.push(char::from_u32(code).unwrap_or(UNKNOWN));
                    }
                    Some(other) => text.push(other),
                    None => {}
                },
                other => text.push(other),
            }
        }
        text
    }

    fn double_quoted(&mut self, parts: &mut Word, ends: bool) {
        let mut text = String::new();
        while let Some(one) = self.next() {
            match one {
                '"' if ends => break,
                '\\' => match self.next() {
                    Some('\n') => {}
                    Some(kept @ ('$' | '`' | '"' | '\\')) => text.push(kept),
                    Some(other) => {
                        text.push('\\');
                        text.push(other);
                    }
                    None => {}
                },
                '$' => {
                    parts.push(Part::Quoted(std::mem::take(&mut text)));
                    parts.push(self.dollar(true));
                }
                '`' => {
                    parts.push(Part::Quoted(std::mem::take(&mut text)));
                    parts.push(Part::Run(self.until('`'), true));
                }
                other => text.push(other),
            }
        }
        parts.push(Part::Quoted(text));
    }

    fn word(&mut self) -> Word {
        let mut parts = Word::new();
        let mut text = String::new();
        let keep = |text: &mut String, parts: &mut Word| {
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(text)));
            }
        };
        while let Some(one) = self.peek(0) {
            if one.is_whitespace() || ";|&<>()".contains(one) {
                break;
            }
            self.at += 1;
            match one {
                '\\' => match self.next() {
                    Some('\n') | None => {}
                    Some(other) => {
                        keep(&mut text, &mut parts);
                        parts.push(Part::Quoted(other.to_string()));
                    }
                },
                '\'' => {
                    keep(&mut text, &mut parts);
                    parts.push(Part::Quoted(self.until('\'')));
                }
                '"' => {
                    keep(&mut text, &mut parts);
                    self.double_quoted(&mut parts, true);
                }
                '$' => {
                    keep(&mut text, &mut parts);
                    parts.push(self.dollar(false));
                }
                '`' => {
                    keep(&mut text, &mut parts);
                    parts.push(Part::Run(self.until('`'), false));
                }
                '*' => text.push(STAR),
                '?' | '[' => text.push(ANY),
                '{' => text.push(OPEN),
                ',' => text.push(COMMA),
                '}' => text.push(CLOSE),
                other => text.push(other),
            }
        }
        keep(&mut text, &mut parts);
        parts
    }
}

/// A word as it was written, where nothing in it changes when it runs.
fn plain(word: &[Part]) -> Option<String> {
    word.iter()
        .map(|part| match part {
            Part::Text(text) | Part::Quoted(text) => Some(shown(text)),
            _ => None,
        })
        .collect()
}

/// Text with the marks for unquoted characters turned back into the characters.
pub fn shown(text: &str) -> String {
    text.chars()
        .map(|one| match one {
            STAR => '*',
            ANY => '?',
            OPEN => '{',
            COMMA => ',',
            CLOSE => '}',
            UNKNOWN => '…',
            other => other,
        })
        .collect()
}

/// Every word `a{b,c}d` stands for.
pub fn braces(text: &str) -> Vec<String> {
    let whole = || {
        vec![text
            .replace(OPEN, "{")
            .replace(COMMA, ",")
            .replace(CLOSE, "}")]
    };
    let Some(close) = text.find(CLOSE) else {
        return whole();
    };
    let Some(open) = text[..close].rfind(OPEN) else {
        return whole();
    };
    let inside = &text[open + OPEN.len_utf8()..close];
    if !inside.contains(COMMA) {
        return whole();
    }
    let after = &text[close + CLOSE.len_utf8()..];
    inside
        .split(COMMA)
        .take(50)
        .flat_map(|one| braces(&format!("{}{one}{after}", &text[..open])))
        .take(200)
        .collect()
}

/// Text of a here-document, in which variables still count.
fn typed(body: &str, expands: bool) -> Word {
    if !expands {
        return vec![Part::Quoted(body.to_owned())];
    }
    let text: Vec<char> = body.chars().collect();
    let mut parts = Word::new();
    Reader { text: &text, at: 0 }.double_quoted(&mut parts, false);
    parts
}

fn keyword(word: &[Part]) -> Option<&str> {
    match word {
        [Part::Text(text)] => Some(text.as_str()),
        _ => None,
    }
}

/// Splits a command into the steps a shell would take.
pub fn read(text: &str) -> Vec<Step> {
    let chars: Vec<char> = text.chars().collect();
    let mut reader = Reader {
        text: &chars,
        at: 0,
    };
    let empty = |join| Command {
        join,
        words: Vec::new(),
        redirects: Vec::new(),
        typed: None,
    };
    let mut steps = Vec::new();
    let mut now = empty(Join::Next);
    // Here-documents whose text starts on the next line: the step, the end mark, whether tabs go, whether it expands.
    let mut waiting: Vec<(usize, String, bool, bool)> = Vec::new();
    let end = |steps: &mut Vec<Step>, now: &mut Command, join| {
        let done = std::mem::replace(now, empty(join));
        if !done.words.is_empty() || !done.redirects.is_empty() || done.typed.is_some() {
            steps.push(Step::Run(done));
        }
    };
    while let Some(one) = reader.peek(0) {
        match one {
            '\n' => {
                reader.at += 1;
                end(&mut steps, &mut now, Join::Next);
                for (step, mark, tabs, expands) in waiting.drain(..) {
                    let mut body = String::new();
                    while reader.peek(0).is_some() {
                        let line = reader.until('\n');
                        let line = if tabs {
                            line.trim_start_matches('\t')
                        } else {
                            &line
                        };
                        if line == mark {
                            break;
                        }
                        body.push_str(line);
                        body.push('\n');
                    }
                    if let Some(Step::Run(command)) = steps.get_mut(step) {
                        command.typed = Some(typed(&body, expands));
                    }
                }
            }
            one if one.is_whitespace() => reader.at += 1,
            '#' => {
                while reader.peek(0).is_some_and(|one| one != '\n') {
                    reader.at += 1;
                }
            }
            ';' => {
                reader.at += 1;
                end(&mut steps, &mut now, Join::Next);
            }
            '&' if reader.takes("&&") => end(&mut steps, &mut now, Join::And),
            '&' if matches!(reader.peek(1), Some('>')) => {
                reader.at += 1;
                let op = if reader.takes(">>") { ">>" } else { ">" };
                if op == ">" {
                    reader.at += 1;
                }
                skip_blank(&mut reader);
                let to = reader.word();
                now.redirects.push(Redirect { op, to });
            }
            '&' => {
                reader.at += 1;
                end(&mut steps, &mut now, Join::Next);
            }
            '|' if reader.takes("||") => end(&mut steps, &mut now, Join::Or),
            '|' => {
                reader.at += 1;
                reader.takes("&");
                end(&mut steps, &mut now, Join::Pipe);
            }
            '(' => {
                reader.at += 1;
                end(&mut steps, &mut now, Join::Next);
                steps.push(Step::Enter);
            }
            ')' => {
                reader.at += 1;
                end(&mut steps, &mut now, Join::Next);
                steps.push(Step::Leave);
            }
            '<' | '>' => redirect(&mut reader, &mut now, steps.len(), &mut waiting),
            _ => {
                let start = reader.at;
                let word = reader.word();
                if reader.at == start {
                    reader.at += 1;
                    continue;
                }
                // `2>file`: the number belongs to the redirect.
                let number = matches!(reader.peek(0), Some('<' | '>'))
                    && keyword(&word)
                        .is_some_and(|text| text.chars().all(|one| one.is_ascii_digit()));
                if number {
                    continue;
                }
                if now.words.is_empty() {
                    const SKIPPED: &[&str] = &[
                        "if", "then", "else", "elif", "fi", "do", "done", "while", "until", "esac",
                        "!", "time", "\u{E003}", "\u{E005}", "function", "coproc",
                    ];
                    if keyword(&word).is_some_and(|text| SKIPPED.contains(&text)) {
                        continue;
                    }
                }
                now.words.push(word);
            }
        }
    }
    end(&mut steps, &mut now, Join::Next);
    steps
}

fn skip_blank(reader: &mut Reader<'_>) {
    while matches!(reader.peek(0), Some(' ' | '\t')) {
        reader.at += 1;
    }
}

fn redirect(
    reader: &mut Reader<'_>,
    now: &mut Command,
    step: usize,
    waiting: &mut Vec<(usize, String, bool, bool)>,
) {
    if reader.takes("<<<") {
        skip_blank(reader);
        now.typed = Some(reader.word());
        return;
    }
    if reader.takes("<<") {
        let tabs = reader.takes("-");
        skip_blank(reader);
        let mark = reader.word();
        let expands = !mark.iter().any(|part| matches!(part, Part::Quoted(_)));
        waiting.push((step, plain(&mark).unwrap_or_default(), tabs, expands));
        // Keeps the step in place when nothing but the here-document is there.
        now.typed = Some(Word::new());
        return;
    }
    // `<(...)` and `>(...)` run a command beside this one.
    if matches!(reader.peek(1), Some('(')) {
        reader.at += 2;
        let inner = reader.nested('(', ')');
        now.words.push(vec![Part::Run(inner, true)]);
        return;
    }
    let op = [">>", ">|", "<>", ">&", "<&", ">", "<"]
        .into_iter()
        .find(|op| reader.takes(op))
        .unwrap_or(">");
    skip_blank(reader);
    let to = reader.word();
    let op = if op == ">|" { ">" } else { op };
    now.redirects.push(Redirect { op, to });
}
