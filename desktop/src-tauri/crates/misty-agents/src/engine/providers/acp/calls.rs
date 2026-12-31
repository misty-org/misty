//! What ACP agents say about their tool calls and messages, read the same way for all of them. An update tells only
//! what is new, so a call is kept here whole and its row is drawn from that.

use serde_json::{json, Map, Value};

use crate::engine::items::{
    FileChangeDetail, FileChangeKind, ItemBody, SearchKind, SearchResult, TodoStatus, TodoStep,
    COMMAND_OUTPUT_CAP,
};
use crate::engine::redact::keep_tail;

/// The fields agents put a tool's answer in, the most readable one first.
const ANSWER_FIELDS: [&str; 10] = [
    "output_for_prompt",
    "stdout",
    "stderr",
    "output",
    "combinedOutput",
    "combined_output",
    "content",
    "text",
    "message",
    "error",
];
const COMMAND_FIELDS: [&str; 4] = ["command", "CommandLine", "command_line", "commandLine"];
const FOLDER_FIELDS: [&str; 5] = [
    "cwd",
    "Cwd",
    "WorkingDirectory",
    "working_dir",
    "workingDir",
];
const PATH_FIELDS: [&str; 5] = [
    "path",
    "file_path",
    "filePath",
    "absolute_path",
    "target_file",
];

fn filled<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// One part of a message as words. A picture or a file is told by its kind and address.
pub fn part_text(part: &Value) -> Option<String> {
    if let Some(text) = part.as_str().or_else(|| part["text"].as_str()) {
        return Some(text.to_owned());
    }
    let address = |value: &Value| filled(value, "uri").map(str::to_owned);
    let kind = |value: &Value| filled(value, "mimeType").map(str::to_owned);
    let labelled = |what: &str, value: &Value| {
        let kind = kind(value).map(|kind| format!(" ({kind})"));
        let address = address(value).map(|at| format!(": {at}"));
        format!(
            "[{what}{}{}]",
            kind.unwrap_or_default(),
            address.unwrap_or_default()
        )
    };
    match part["type"].as_str()? {
        "resource_link" => {
            let label = filled(part, "title")
                .or_else(|| filled(part, "name"))
                .unwrap_or("File");
            let mut said = match filled(part, "description") {
                Some(about) => format!("{label}: {about}"),
                None => label.to_owned(),
            };
            if let Some(at) = address(part) {
                said.push('\n');
                said.push_str(&at);
            }
            Some(said)
        }
        "resource" => {
            let resource = &part["resource"];
            Some(match resource["text"].as_str() {
                Some(text) => text.to_owned(),
                None => labelled("File", resource),
            })
        }
        "image" => Some(labelled("Picture", part)),
        "audio" => Some(labelled("Sound", part)),
        _ => None,
    }
}

/// A whole message, which is a list of parts.
pub fn message_text(content: &Value) -> String {
    match content {
        Value::Array(parts) => parts
            .iter()
            .filter_map(part_text)
            .collect::<Vec<_>>()
            .join("\n"),
        part => part_text(part).unwrap_or_default(),
    }
}

/// Output some agents send as a list of bytes.
fn from_bytes(value: &Value) -> Option<String> {
    let bytes = value
        .as_array()
        .filter(|bytes| !bytes.is_empty())?
        .iter()
        .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
        .collect::<Option<Vec<u8>>>()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The words in whatever an agent gave as a tool's answer.
pub fn words_in(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Array(parts) => from_bytes(value).or_else(|| {
            let words: Vec<String> = parts
                .iter()
                .filter_map(words_in)
                .filter(|text| !text.is_empty())
                .collect();
            (!words.is_empty()).then(|| words.join("\n"))
        }),
        Value::Object(fields) => ANSWER_FIELDS
            .iter()
            .filter_map(|key| fields.get(*key))
            .find_map(|field| words_in(field).filter(|text| !text.is_empty()))
            .or_else(|| part_text(value))
            .or_else(|| {
                ["Result", "result"]
                    .iter()
                    .find_map(|key| fields.get(*key).filter(|inner| inner.is_object()))
                    .and_then(words_in)
            }),
        _ => None,
    }
}

fn exit_code(output: &Value) -> Option<i32> {
    let about = &output["metadata"];
    ["exitCode", "exit_code", "code"]
        .iter()
        .find_map(|key| output[*key].as_i64())
        .or_else(|| about["exit"].as_i64())
        .or_else(|| about["exitCode"].as_i64())
        .and_then(|code| i32::try_from(code).ok())
}

/// The words of a command given as one text or as a list.
fn command_words(value: &Value) -> Option<String> {
    let words = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
        _ => return None,
    };
    (!words.is_empty()).then_some(words)
}

#[derive(Clone, Debug, PartialEq)]
pub struct McpCall {
    pub server: String,
    pub tool: String,
    pub input: Option<Value>,
}

impl McpCall {
    fn new(server: &str, tool: &str, input: Option<&Value>) -> Option<Self> {
        let (server, tool) = (server.trim(), tool.trim());
        (!server.is_empty() && !tool.is_empty()).then(|| Self {
            server: server.to_owned(),
            tool: tool.to_owned(),
            input: input.filter(|input| input.is_object()).cloned(),
        })
    }

    pub fn name(&self) -> String {
        format!("mcp__{}__{}", self.server, self.tool)
    }
}

/// `mcp__server__tool`, which is how most agents name another server's tool.
fn qualified(name: &str) -> Option<McpCall> {
    let (server, tool) = name.trim().strip_prefix("mcp__")?.split_once("__")?;
    McpCall::new(server, tool, None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallState {
    Pending,
    Running,
    Waiting,
    Completed,
    Failed,
    Stopped,
}

impl CallState {
    fn of(status: &str) -> Option<Self> {
        Some(match status {
            "pending" => Self::Pending,
            "in_progress" | "inProgress" | "running" => Self::Running,
            "requires_action" => Self::Waiting,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            "cancelled" | "canceled" | "aborted" | "stopped" | "interrupted" => Self::Stopped,
            _ => return None,
        })
    }

    pub fn ended(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Stopped)
    }
}

/// One tool call as it is known so far.
#[derive(Clone, Debug, Default)]
pub struct Call {
    fields: Map<String, Value>,
}

impl Call {
    /// Takes in what an update says. A field it leaves out stays as it was, and one set to null is cleared.
    pub fn learn(&mut self, update: &Value) {
        for key in [
            "name",
            "title",
            "kind",
            "status",
            "rawInput",
            "rawOutput",
            "content",
            "locations",
            "_meta",
            "command_result",
        ] {
            match update.get(key) {
                None => {}
                Some(Value::Null) => {
                    self.fields.remove(key);
                }
                // Agents send an empty input before the real one, and sometimes after it.
                Some(Value::Object(fields)) if key == "rawInput" && fields.is_empty() => {}
                Some(value) => {
                    self.fields.insert(key.to_owned(), value.clone());
                }
            }
        }
    }

    /// Adds a piece of output to what the call already said.
    pub fn add(&mut self, piece: &Value) {
        let content = self
            .fields
            .entry("content")
            .or_insert_with(|| Value::Array(Vec::new()));
        let Some(parts) = content.as_array_mut() else {
            return;
        };
        let more = (piece["type"] == "content")
            .then(|| piece["content"]["text"].as_str())
            .flatten();
        if let (Some(more), Some(last)) = (more, parts.last_mut()) {
            if let Some(Value::String(text)) = last.pointer_mut("/content/text") {
                text.push_str(more);
                return;
            }
        }
        parts.push(piece.clone());
    }

    /// Fills in what an ask about this call leaves out. Files the call named stay part of the ask, even when it names
    /// others itself.
    pub fn fill(&self, ask: &mut Value) {
        let Some(ask) = ask.as_object_mut() else {
            return;
        };
        for key in ["title", "kind", "rawInput", "content"] {
            let missing = match ask.get(key) {
                None => true,
                Some(Value::Object(fields)) => key == "rawInput" && fields.is_empty(),
                Some(_) => false,
            };
            if let (true, Some(known)) = (missing, self.fields.get(key)) {
                ask.insert(key.to_owned(), known.clone());
            }
        }
        let known = self.get("locations").as_array().into_iter().flatten();
        let named = self.diffs().filter(|diff| diff["changes"].is_null());
        let known: Vec<Value> = known
            .chain(named)
            .filter_map(|place| Some(json!({ "path": place["path"].as_str()? })))
            .collect();
        if known.is_empty() {
            return;
        }
        let places = ask
            .entry("locations")
            .and_modify(|places| {
                if places.is_null() {
                    *places = Value::Array(Vec::new());
                }
            })
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(places) = places.as_array_mut() {
            for place in known {
                if places.iter().all(|has| has["path"] != place["path"]) {
                    places.push(place);
                }
            }
        }
    }

    pub fn get(&self, key: &str) -> &Value {
        self.fields.get(key).unwrap_or(&Value::Null)
    }

    pub fn state(&self) -> Option<CallState> {
        let state = self.get("status").as_str().and_then(CallState::of)?;
        // Agents say a command is done whether it worked or not.
        let failed = state == CallState::Completed
            && self.exit_code().is_some_and(|code| code != 0)
            && self.command_row().is_some();
        Some(if failed { CallState::Failed } else { state })
    }

    fn exit_code(&self) -> Option<i32> {
        exit_code(self.get("rawOutput")).or_else(|| exit_code(self.get("command_result")))
    }

    /// The command this call runs, if it is shown as one.
    fn command_row(&self) -> Option<String> {
        let runs = matches!(self.kind(), Some("execute" | "other") | None) && self.mcp().is_none();
        self.command().filter(|_| runs)
    }

    pub fn kind(&self) -> Option<&str> {
        self.get("kind")
            .as_str()
            .map(str::trim)
            .filter(|kind| !kind.is_empty())
    }

    /// What the agent calls it, whether that is the tool or the whole call.
    pub fn title(&self) -> Option<&str> {
        self.get("title")
            .as_str()
            .map(str::trim)
            .filter(|title| !title.is_empty())
    }

    pub fn input(&self) -> &Value {
        self.get("rawInput")
    }

    /// The tool's own name. A title that is a whole sentence ("Write `notes.txt`") or a file names the call and not the
    /// tool, so the kind stands in for it.
    pub fn name(&self) -> String {
        let named = self
            .get("name")
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .or_else(|| self.title());
        let kind = self.kind().filter(|kind| *kind != "other");
        let Some(named) = named else {
            return kind.unwrap_or("tool").to_owned();
        };
        let plain = named
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        match kind {
            Some(kind) if !plain => kind.to_owned(),
            _ => named.to_owned(),
        }
    }

    /// The agent's words for the whole call, once they say more than the tool's name.
    pub fn sentence(&self) -> Option<String> {
        self.title()
            .filter(|title| title.contains(char::is_whitespace))
            .map(str::to_owned)
    }

    fn command(&self) -> Option<String> {
        let (input, output) = (self.input(), self.get("rawOutput"));
        let told = COMMAND_FIELDS
            .iter()
            .find_map(|key| command_words(&input[*key]))
            .or_else(|| {
                let program = filled(input, "executable")?;
                Some(match command_words(&input["args"]) {
                    Some(args) => format!("{program} {args}"),
                    None => program.to_owned(),
                })
            })
            .or_else(|| {
                COMMAND_FIELDS[1..]
                    .iter()
                    .find_map(|key| command_words(&output[*key]))
            });
        if told.is_some() || self.kind() != Some("execute") {
            return told;
        }
        let quoted = self.title()?.split('`').nth(1)?.trim();
        (!quoted.is_empty()).then(|| quoted.to_owned())
    }

    /// Which server's tool this is. ACP has no field for it, so every agent tells it its own way.
    pub fn mcp(&self) -> Option<McpCall> {
        let input = self.input();
        let meta = self.get("_meta");
        if meta["is_mcp_tool_call"] == true {
            if let (Some(server), Some(tool)) = (filled(input, "server"), filled(input, "tool")) {
                return McpCall::new(server, tool, Some(&input["arguments"]));
            }
        }
        if let (Some(server), Some(tool)) = (filled(input, "ServerName"), filled(input, "ToolName"))
        {
            return McpCall::new(server, tool, Some(&input["Arguments"]));
        }
        // Under its own name in the metadata.
        let named = meta
            .as_object()
            .and_then(|meta| meta.values().find_map(|own| filled(own, "serverName")));
        if let Some(server) = named {
            let tool = filled(input, "tool_id").and_then(|id| {
                id.strip_prefix(server)
                    .and_then(|rest| rest.strip_prefix("::"))
            });
            if let Some(tool) = tool {
                return McpCall::new(server, tool, Some(&input["arguments"]));
            }
        }
        if let (Some(server), Some(tool)) = (filled(meta, "serverId"), filled(meta, "toolName")) {
            let bare = [format!("mcp__{server}__"), format!("mcp::{server}::")]
                .iter()
                .find_map(|prefix| tool.strip_prefix(prefix.as_str()))
                .unwrap_or(tool);
            return McpCall::new(server, bare, None);
        }
        [
            self.get("name").as_str(),
            meta["toolName"].as_str(),
            meta["claudeCode"]["toolName"].as_str(),
            meta["goose"]["toolCall"]["toolName"].as_str(),
            self.title(),
        ]
        .into_iter()
        .flatten()
        .find_map(qualified)
    }

    fn diffs(&self) -> impl Iterator<Item = &Value> {
        self.get("content")
            .as_array()
            .into_iter()
            .flatten()
            .filter(|part| part["type"] == "diff")
    }

    fn changes(&self) -> Vec<FileChangeDetail> {
        self.diffs()
            .flat_map(|diff| {
                let patch = &diff["patch"];
                // A patch whose place in the file isn't known would show wrong line numbers.
                let patch = (!matches!(patch["format"].as_str(), Some("omitted" | "snippet")))
                    .then(|| patch["text"].as_str())
                    .flatten()
                    .map(str::to_owned);
                if let Some(changes) = diff["changes"].as_array() {
                    let only = changes.len() == 1;
                    return changes
                        .iter()
                        .filter_map(|change| {
                            let path = filled(change, "path")?.to_owned();
                            let operation = filled(change, "operation")?;
                            let from = filled(change, "oldPath").map(str::to_owned);
                            let (path, move_to) = match (operation, from) {
                                ("move", Some(from)) => (from, Some(path)),
                                _ => (path, None),
                            };
                            Some(FileChangeDetail {
                                path,
                                kind: match operation {
                                    "add" | "copy" => FileChangeKind::Add,
                                    "modify" => FileChangeKind::Update,
                                    "delete" => FileChangeKind::Delete,
                                    "move" => FileChangeKind::Move,
                                    _ => FileChangeKind::Unknown,
                                },
                                move_to,
                                diff: patch.clone().filter(|_| only),
                            })
                        })
                        .collect::<Vec<_>>();
                }
                let (Some(path), Some(new)) = (filled(diff, "path"), diff["newText"].as_str())
                else {
                    return Vec::new();
                };
                let old = diff["oldText"].as_str();
                vec![FileChangeDetail {
                    path: path.to_owned(),
                    kind: match old {
                        None => FileChangeKind::Add,
                        Some(_) if self.kind() == Some("delete") => FileChangeKind::Delete,
                        Some(_) => FileChangeKind::Update,
                    },
                    move_to: None,
                    diff: patch.or_else(|| hunk(old.unwrap_or(""), new)),
                }]
            })
            .collect()
    }

    /// The input with the file and the change filled in from the call's places and diff, for agents that leave them out.
    fn told_input(&self) -> Value {
        let mut input = match self.input() {
            Value::Null => Map::new(),
            Value::Object(fields) => fields.clone(),
            other => return other.clone(),
        };
        let raw = !input.is_empty();
        let diff = self.diffs().next();
        let path = diff
            .and_then(|diff| diff["path"].as_str())
            .or_else(|| self.get("locations")[0]["path"].as_str());
        if !raw && path.is_none() {
            return Value::Null;
        }
        let names_file = PATH_FIELDS.iter().any(|key| input.contains_key(*key));
        if let (false, Some(path)) = (names_file, path) {
            input.insert("path".into(), json!(path));
        }
        if let (true, Some(diff)) = (input.keys().all(|key| key == "path"), diff) {
            for (to, from) in [("old_string", "oldText"), ("new_string", "newText")] {
                input.insert(to.into(), json!(diff[from].as_str().unwrap_or("")));
            }
        }
        Value::Object(input)
    }

    /// The answer in words: what the agent gave as its output, else what it showed.
    pub fn answer(&self) -> Option<String> {
        words_in(self.get("rawOutput"))
            .filter(|text| !text.trim().is_empty())
            .or_else(|| words_in(&self.shown()))
            .filter(|text| !text.trim().is_empty())
    }

    /// What it showed besides changes to files, which have their own place in the row.
    fn shown(&self) -> Value {
        match self.get("content") {
            Value::Array(parts) => parts
                .iter()
                .filter(|part| !matches!(part["type"].as_str(), Some("diff" | "terminal")))
                .cloned()
                .collect(),
            other => other.clone(),
        }
    }

    fn output(&self, state: CallState) -> Option<Value> {
        if matches!(state, CallState::Failed | CallState::Stopped) {
            return Some(json!({ "isError": true, "content": self.answer().unwrap_or_default() }));
        }
        // An app or a link inside an answer is read from its fields, so such an answer stays whole.
        let raw = self.get("rawOutput");
        let structured = ["_meta", "meta", "ui", "appUri", "structuredContent"]
            .iter()
            .any(|key| !raw[*key].is_null() || !raw["result"][*key].is_null());
        if structured {
            let result = raw.get("result").filter(|result| result.is_object());
            return Some(result.unwrap_or(raw).clone());
        }
        self.answer()
            .map(Value::from)
            .or_else(|| Some(raw.clone()).filter(|raw| !raw.is_null()))
    }

    fn web_search(&self) -> Option<ItemBody> {
        if self.kind() != Some("search") {
            return None;
        }
        let input = self.input();
        let action = &self.get("rawOutput")["action"];
        let named = |text: &str| {
            let text = text.trim().to_ascii_lowercase().replace(['-', ' '], "_");
            let text = text
                .strip_prefix("running_")
                .or_else(|| text.strip_prefix("run_"))
                .unwrap_or(&text);
            matches!(
                text,
                "websearch" | "web_search" | "search_web" | "xsearch" | "search_the_web"
            ) || text.starts_with("web_search:")
                || text.starts_with("search_the_web:")
        };
        let web = named(input["variant"].as_str().unwrap_or(""))
            || named(self.title().unwrap_or(""))
            || action["type"] == "search";
        if !web {
            return None;
        }
        let query = filled(action, "query").or_else(|| {
            ["query", "search_query", "q"]
                .iter()
                .find_map(|key| filled(input, key))
        });
        let mut results: Vec<SearchResult> = Vec::new();
        let sources = action["sources"].as_array().into_iter().flatten();
        for source in sources {
            let Some(url) = filled(source, "url") else {
                continue;
            };
            if results.iter().all(|known| known.location != url) {
                results.push(SearchResult {
                    title: filled(source, "title").map(str::to_owned),
                    location: url.to_owned(),
                    snippet: None,
                });
            }
        }
        if results.is_empty() {
            for url in addresses(&self.answer().unwrap_or_default()) {
                if results.iter().all(|known| known.location != url) {
                    results.push(SearchResult {
                        title: None,
                        location: url,
                        snippet: None,
                    });
                }
            }
        }
        Some(ItemBody::Search {
            kind: SearchKind::Web,
            queries: query.map(str::to_owned).into_iter().collect(),
            results,
        })
    }

    /// The row this call is.
    pub fn row(&self) -> ItemBody {
        let state = self.state().unwrap_or(CallState::Running);
        if let Some(mcp) = self.mcp() {
            let given = &self.input()["arguments"];
            return ItemBody::Tool {
                name: mcp.name(),
                server: Some(mcp.server),
                input: mcp.input.unwrap_or_else(|| {
                    if given.is_object() {
                        given.clone()
                    } else {
                        self.input().clone()
                    }
                }),
                output: state.ended().then(|| self.output(state)).flatten(),
                pictures: Vec::new(),
            };
        }
        let changes = self.changes();
        if changes.len() > 1 || self.diffs().any(|diff| diff["changes"].is_array()) {
            if let Some(first) = changes.first() {
                return ItemBody::FileChange {
                    path: first.path.clone(),
                    additions: Some(lines_marked(&changes, '+')),
                    deletions: Some(lines_marked(&changes, '-')),
                    diff: None,
                    changes,
                };
            }
        }
        if let Some(search) = self.web_search() {
            return search;
        }
        if let Some(command) = self.command_row() {
            let output = self.answer();
            let (output, cut) = match output.as_deref() {
                Some(text) => {
                    let (tail, cut) = keep_tail(text, COMMAND_OUTPUT_CAP);
                    (Some(tail.to_owned()), cut)
                }
                None => (None, false),
            };
            // Some agents say 0 while the command still runs.
            let exit_code = state.ended().then(|| self.exit_code()).flatten();
            let folder = [self.input(), self.get("rawOutput")]
                .into_iter()
                .flat_map(|told| {
                    FOLDER_FIELDS
                        .iter()
                        .filter_map(move |key| filled(told, key))
                })
                .next();
            return ItemBody::Command {
                command,
                cwd: folder.map(str::to_owned),
                output,
                output_truncated: cut,
                exit_code,
                failed_output: exit_code.is_some_and(|code| code != 0),
            };
        }
        ItemBody::Tool {
            name: self.name(),
            server: None,
            input: self.told_input(),
            output: state.ended().then(|| self.output(state)).flatten(),
            pictures: Vec::new(),
        }
    }
}

fn lines_marked(changes: &[FileChangeDetail], mark: char) -> u32 {
    let header = [mark; 3].iter().collect::<String>();
    let lines = changes
        .iter()
        .filter_map(|change| change.diff.as_deref())
        .flat_map(str::lines)
        .filter(|line| line.starts_with(mark) && !line.starts_with(&header))
        .count();
    u32::try_from(lines).unwrap_or(u32::MAX)
}

/// The one stretch that differs between two texts, with three lines around it.
fn hunk(old: &str, new: &str) -> Option<String> {
    if old == new {
        return None;
    }
    let (before, after): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let shorter = before.len().min(after.len());
    let same = |pair: &(&&str, &&str)| pair.0 == pair.1;
    let head = before.iter().zip(&after).take_while(same).count();
    let tail = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take(shorter - head)
        .take_while(same)
        .count();
    let start = head.saturating_sub(3);
    let more = tail.min(3);
    let (old_end, new_end) = (before.len() - tail, after.len() - tail);
    let span = |end: usize| {
        let count = end + more - start;
        format!("{},{count}", if count == 0 { start } else { start + 1 })
    };
    let mut out = format!("@@ -{} +{} @@", span(old_end), span(new_end));
    let mut put = |mark: char, lines: &[&str]| {
        for line in lines {
            out.push('\n');
            out.push(mark);
            out.push_str(line);
        }
    };
    put(' ', &before[start..head]);
    put('-', &before[head..old_end]);
    put('+', &after[head..new_end]);
    put(' ', &before[old_end..old_end + more]);
    Some(out)
}

/// The web addresses in a text, without the signs a sentence puts after them.
fn addresses(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("http") {
        rest = &rest[at..];
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .unwrap_or(rest.len());
        let mut url = &rest[..end];
        rest = &rest[end..];
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        loop {
            let trimmed = url.trim_end_matches(['.', ',', ';', ':']);
            let open = match trimmed.chars().last() {
                Some(')') => Some(('(', ')')),
                Some(']') => Some(('[', ']')),
                _ => None,
            };
            let unmatched = open.is_some_and(|(open, close)| {
                trimmed.matches(open).count() < trimmed.matches(close).count()
            });
            let next = if unmatched {
                &trimmed[..trimmed.len() - 1]
            } else {
                trimmed
            };
            if next == url {
                break;
            }
            url = next;
        }
        found.push(url.to_owned());
    }
    found
}

/// The steps of a plan. A cancelled one is no longer to be done, so it leaves the list.
pub fn plan_steps(entries: &Value) -> Vec<TodoStep> {
    entries
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, entry)| entry["status"] != "cancelled")
        .filter_map(|(at, entry)| {
            let text = filled(entry, "content").or_else(|| filled(entry, "title"))?;
            Some(TodoStep {
                id: at.to_string(),
                text: text.to_owned(),
                status: match entry["status"].as_str().unwrap_or("") {
                    "in_progress" | "inProgress" => TodoStatus::Running,
                    "completed" => TodoStatus::Completed,
                    "failed" => TodoStatus::Failed,
                    _ => TodoStatus::Pending,
                },
                note: None,
                depth: 0,
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "calls_tests.rs"]
mod tests;
