//! Adaptive MCP tool exposure (`full`, `deferred`, `deferred-proxy`) for `HostMcpServer`.
//!
//! Clients with native tool search keep full compacted real tools (`Full`), clients that
//! reload on `notifications/tools/list_changed` load matching tools lazily (`Deferred`),
//! and clients without native deferral or with frozen per-turn toolboxes (ACP engines,
//! Codex, and locked-down Bots) use a small fixed core set plus `tool_search` and `tool_call`
//! (`DeferredProxy`).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use crate::tools::{advertised_input_schema, ActionSafety, ActionSpec};
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde_json::{json, Value};

pub(crate) const TOOL_EXPOSURE_HEADER: &str = "misty-tool-exposure";
pub(crate) const TOOL_SEARCH_NAME: &str = "tool_search";
pub(crate) const TOOL_CALL_NAME: &str = "tool_call";

/// When a run's offered tool set is already small (e.g. a read-only Bot ask or signed
/// automation script), list every offered tool directly instead of adding a search hop.
pub(crate) const DIRECT_LIST_THRESHOLD: usize = 12;

const MAX_SEARCH_RESULTS: usize = 10;
const MAX_SEARCH_SCHEMA_BYTES: usize = 8_000;
const MAX_QUERY_CHARS: usize = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ToolExposureMode {
    #[default]
    Full,
    Deferred,
    DeferredProxy,
}

impl ToolExposureMode {
    pub(crate) fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some(v) if v.eq_ignore_ascii_case("deferred-proxy") => Self::DeferredProxy,
            Some(v) if v.eq_ignore_ascii_case("deferred") => Self::Deferred,
            _ => Self::Full,
        }
    }
}

/// Core tools kept directly visible in `Deferred` and `DeferredProxy` modes whenever offered.
pub(crate) fn is_core_direct(wire_name: &str) -> bool {
    matches!(
        wire_name,
        "permissions_read"
            | "projects_list"
            | "build_list_folders"
            | "memory_recall"
            | "app_navigate"
            | "bots_checklist"
            | "browser_open"
            | "browser_search"
            | "browser_read"
            | "browser_snapshot"
            | "browser_find"
            | "browser_visual"
            | "browser_click"
            | "browser_type"
            | "browser_wait"
            | "browser_close"
    )
}

/// What an agent CLI that keeps tools behind a search of its own reads to have one of them at hand from the start.
/// Without it, opening a page costs another round trip to the model.
pub(crate) fn at_hand() -> rmcp::model::MetaObject {
    let mut meta = JsonObject::new();
    meta.insert("anthropic/alwaysLoad".to_owned(), json!(true));
    rmcp::model::MetaObject(meta)
}

pub(crate) fn tool_search_definition(mode: ToolExposureMode) -> Tool {
    let description = match mode {
        ToolExposureMode::DeferredProxy => {
            "Find Misty tools not declared directly and get their input schemas. \
             Pass query \"*\" to list all available domains and action names, or search by keyword, \
             domain, or exact name (e.g. \"build\", \"teams\", \"spaces\", \"calendar\", \"docs\", \
             \"bots\", \"automations\", \"browser\", \"screen\", \"worktree\", \"forge\"). \
             Then invoke any matched tool with tool_call({ name, arguments })."
        }
        ToolExposureMode::Deferred | ToolExposureMode::Full => {
            "Find and load Misty tools not declared directly. Pass query \"*\" to list available \
             domains, or search by keyword, domain, or exact name; matching tools are loaded so \
             you can call them directly."
        }
    };
    let input_obj: JsonObject = json!({
        "type": "object",
        "properties": {
            "query": {
                "type": "string",
                "description": "Keyword, domain, exact tool name, or \"*\" to list all available domains"
            },
            "domain": {
                "type": "string",
                "description": "Optional domain filter such as build, teams, spaces, library, docs, calendar, bots, automations, browser, screen, files, forge, worktree"
            }
        },
        "required": ["query"],
        "additionalProperties": false
    })
    .as_object()
    .cloned()
    .unwrap_or_default();
    let output_obj: JsonObject = json!({ "type": "object" })
        .as_object()
        .cloned()
        .unwrap_or_default();
    let annotations = ToolAnnotations::with_title("Search Misty tools")
        .read_only(true)
        .destructive(false)
        .idempotent(true)
        .open_world(false);
    let mut tool = Tool::new(
        TOOL_SEARCH_NAME.to_owned(),
        Cow::Borrowed(description),
        Arc::new(input_obj),
    );
    tool.title = Some("Search Misty tools".to_owned());
    tool.output_schema = Some(Arc::new(output_obj));
    tool.annotations = Some(annotations);
    tool
}

pub(crate) fn tool_call_definition(planning: bool) -> Tool {
    let description = if planning {
        "Invoke a read-only Misty tool by exact name (find names and schemas with tool_search first). \
         Plan mode is read-only; write actions are rejected."
    } else {
        "Invoke any Misty tool by exact name (find names and schemas with tool_search first). \
         All Misty permissions, page rules, and owner approvals still apply."
    };
    let input_obj: JsonObject = json!({
        "type": "object",
        "properties": {
            "name": {
                "type": "string",
                "description": "Exact Misty tool name from tool_search (e.g. build_create_thread or teams_task_list)"
            },
            "arguments": {
                "type": "object",
                "description": "JSON arguments object for that tool"
            }
        },
        "required": ["name"],
        "additionalProperties": false
    })
    .as_object()
    .cloned()
    .unwrap_or_default();
    let output_obj: JsonObject = json!({ "type": "object" })
        .as_object()
        .cloned()
        .unwrap_or_default();
    let annotations = ToolAnnotations::with_title("Invoke Misty tool")
        .read_only(planning)
        .destructive(false)
        .idempotent(false)
        .open_world(true);
    let mut tool = Tool::new(
        TOOL_CALL_NAME.to_owned(),
        Cow::Borrowed(description),
        Arc::new(input_obj),
    );
    tool.title = Some("Invoke Misty tool".to_owned());
    tool.output_schema = Some(Arc::new(output_obj));
    tool.annotations = Some(annotations);
    tool
}

/// The words of a search, and the kinds of tools they only hint at.
fn expand_terms(raw_query: &str) -> (Vec<String>, Vec<&'static str>) {
    let terms: Vec<String> = raw_query
        .chars()
        .take(MAX_QUERY_CHARS)
        .collect::<String>()
        .to_ascii_lowercase()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.'))
        .filter(|tok| !tok.is_empty())
        .map(str::to_owned)
        .collect();
    let mut extra: Vec<&'static str> = Vec::new();
    for term in &terms {
        match term.as_str() {
            "workspace" | "workspaces" | "work" | "folder" | "folders" | "repo" | "repository" => {
                extra.extend(["build", "projects", "workspaces"]);
            }
            "thread" | "threads" => {
                extra.extend(["build", "chats", "spaces"]);
            }
            "remind" | "reminder" | "reminders" | "schedule" | "cron" => {
                extra.push("automations");
            }
            "ticket" | "tickets" | "sprint" | "cycle" | "board" => {
                extra.push("teams");
            }
            "pr" | "mr" | "pull" | "branch" | "issue" | "issues" | "github" | "gitlab" => {
                extra.extend(["forge", "worktree"]);
            }
            "message" | "messages" | "channel" | "channels" | "dm" | "social" => {
                extra.push("spaces");
            }
            "doc" | "docx" | "word" | "document" => {
                extra.extend(["docs", "library"]);
            }
            "sheet" | "sheets" | "spreadsheet" | "excel" | "xlsx" | "csv" => {
                extra.extend(["sheets", "library"]);
            }
            "slide" | "slides" | "deck" | "pptx" | "presentation" => {
                extra.extend(["slides", "library"]);
            }
            "note" | "notes" | "markdown" => {
                extra.extend(["notebook", "pages"]);
            }
            "ui" | "theme" | "dark" | "light" | "settings" | "navigate" | "tab" | "tabs" => {
                extra.extend(["app", "theme"]);
            }
            "simulator" | "emulator" | "ios" | "android" => {
                extra.push("device");
            }
            "test" | "check" | "checks" | "verify" | "evidence" => {
                extra.push("proof");
            }
            "later" | "timer" | "background" | "poll" => {
                extra.push("wake");
            }
            "screen" | "desktop" | "click" | "screenshot" => {
                extra.extend(["computer", "browser"]);
            }
            _ => {}
        }
    }
    extra.retain(|hint| !terms.iter().any(|term| names_domain(term, hint)));
    (terms, extra)
}

/// An agent asks for an "agent" or a "file" where the tools are named after many.
fn names_domain(term: &str, domain: &str) -> bool {
    let one = |word: &str| word.strip_suffix('s').unwrap_or(word).to_owned();
    one(term) == one(domain)
}

fn score_spec(spec: &ActionSpec, raw_query: &str, terms: &[String], hints: &[&str]) -> u32 {
    let wire = format!("{}_{}", spec.domain, spec.action);
    let full = spec.full_name();
    let needle = raw_query.trim().to_ascii_lowercase();
    let title = spec.title.to_ascii_lowercase();
    let summary = spec.summary.to_ascii_lowercase();
    let mut score: u32 = 0;

    if needle == wire || needle == full {
        score += 200;
    }
    if needle == spec.domain {
        score += 40;
    }

    for term in terms {
        if term == &wire || term == &full {
            score += 100;
        } else if term == spec.domain {
            score += 25;
        } else if names_domain(term, spec.domain) {
            score += 9;
        } else if term.len() < 3 {
            // "a", "on" and "me" are part of many names.
        } else if wire.contains(term.as_str()) {
            score += 6;
        } else if title.contains(term.as_str()) {
            score += 3;
        } else if summary.contains(term.as_str())
            || spec
                .allowed_fields
                .iter()
                .any(|f| f.eq_ignore_ascii_case(term))
        {
            score += 1;
        }
    }
    // A hint finds tools that no word names, and never pushes out those that one does.
    if hints.contains(&spec.domain) {
        score += 9;
    }
    score
}

fn page_meta(spec: &ActionSpec) -> (Option<&'static str>, bool) {
    match spec.permission.static_rule() {
        Some((page, _)) => (Some(page.as_str()), page.is_space()),
        None => (None, false),
    }
}

fn domain_manifest(specs: &[&'static ActionSpec]) -> Value {
    let mut by_domain: BTreeMap<&'static str, (Option<&'static str>, bool, Vec<String>)> =
        BTreeMap::new();
    for spec in specs {
        let wire = format!("{}_{}", spec.domain, spec.action);
        let (page, needs_space) = page_meta(spec);
        let entry = by_domain
            .entry(spec.domain)
            .or_insert_with(|| (page, needs_space, Vec::new()));
        if entry.0.is_none() && page.is_some() {
            entry.0 = page;
            entry.1 = needs_space;
        }
        entry.2.push(wire);
    }
    let domains: Vec<Value> = by_domain
        .into_iter()
        .map(|(domain, (page, needs_space, actions))| {
            let mut obj = json!({
                "domain": domain,
                "actions": actions,
            });
            if let Some(page) = page {
                obj["page"] = json!(page);
                if needs_space {
                    obj["needsSpaceId"] = json!(true);
                }
            }
            obj
        })
        .collect();
    json!({
        "domains": domains,
        "hint": "Call tool_search with a domain or keyword to get exact input schemas, then invoke via tool_call({ name, arguments }). Misty checks the permissions on every call, so there is no need to read them first."
    })
}

/// Searches offered specs and returns `(result_json, matched_wire_names)`.
pub(crate) fn search_tools(
    specs: &[&'static ActionSpec],
    raw_query: &str,
    domain_filter: Option<&str>,
    mode: ToolExposureMode,
) -> (Value, Vec<String>) {
    let trimmed = raw_query.trim();
    let domain_norm = domain_filter
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_ascii_lowercase);

    if domain_norm.is_none()
        && (trimmed.is_empty() || trimmed == "*" || trimmed.eq_ignore_ascii_case("list"))
    {
        return (domain_manifest(specs), Vec::new());
    }

    let (terms, hints) = expand_terms(trimmed);
    let mut scored: Vec<(u32, &'static ActionSpec)> = specs
        .iter()
        .copied()
        .filter(|spec| {
            domain_norm
                .as_deref()
                .is_none_or(|d| spec.domain.eq_ignore_ascii_case(d))
        })
        .map(|spec| {
            let mut s = score_spec(spec, trimmed, &terms, &hints);
            if s == 0 && domain_norm.is_some() && (trimmed.is_empty() || trimmed == "*") {
                s = 10;
            }
            (s, spec)
        })
        .filter(|(s, _)| *s > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.domain.cmp(b.1.domain)));
    scored.truncate(MAX_SEARCH_RESULTS);

    let matched_names: Vec<String> = scored
        .iter()
        .map(|(_, spec)| format!("{}_{}", spec.domain, spec.action))
        .collect();

    let mut results: Vec<Value> = Vec::with_capacity(scored.len());
    let include_schemas = mode != ToolExposureMode::Deferred;

    for (_, spec) in scored {
        let wire = format!("{}_{}", spec.domain, spec.action);
        let (page, needs_space) = page_meta(spec);
        let mut base = json!({
            "name": wire,
            "title": spec.title,
            "description": spec.summary,
            "readOnly": spec.safety == ActionSafety::Read,
        });
        if let Some(page) = page {
            base["page"] = json!(page);
            if needs_space {
                base["needsSpaceId"] = json!(true);
            }
        }
        if include_schemas {
            let mut with_schema = base.clone();
            with_schema["inputSchema"] = advertised_input_schema(spec);
            let mut candidate = results.clone();
            candidate.push(with_schema.clone());
            let size = serde_json::to_string(&json!({ "tools": candidate }))
                .map(|s| s.len())
                .unwrap_or(usize::MAX);
            if size <= MAX_SEARCH_SCHEMA_BYTES {
                results.push(with_schema);
                continue;
            }
        }
        let mut candidate = results.clone();
        candidate.push(base.clone());
        let size = serde_json::to_string(&json!({ "tools": candidate }))
            .map(|s| s.len())
            .unwrap_or(usize::MAX);
        if size <= MAX_SEARCH_SCHEMA_BYTES || results.is_empty() {
            results.push(base);
        } else {
            break;
        }
    }

    let payload = if results.is_empty() {
        let available: HashSet<&'static str> = specs.iter().map(|s| s.domain).collect();
        let mut domains: Vec<&'static str> = available.into_iter().collect();
        domains.sort_unstable();
        json!({
            "tools": [],
            "availableDomains": domains,
            "hint": "No matching Misty tools found. Try tool_search({ query: \"*\" }) to inspect all domains."
        })
    } else {
        json!({ "tools": results })
    };

    (payload, matched_names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(query: &str) -> Vec<String> {
        let all: Vec<&'static ActionSpec> = crate::tools::catalog::catalog().iter().collect();
        search_tools(&all, query, None, ToolExposureMode::Deferred).1
    }

    #[test]
    fn a_search_for_an_agent_finds_the_tools_for_agents() {
        let names = found("agent send message wait build thread");
        assert!(
            names.contains(&"agents_send_message".to_owned()),
            "{names:?}"
        );
        assert!(names.contains(&"agents_wait".to_owned()), "{names:?}");
    }

    #[test]
    fn a_hint_still_finds_what_no_word_names() {
        assert!(found("remind me later").contains(&"wake_at".to_owned()));
        assert!(found("github issue").contains(&"forge_issue_list".to_owned()));
    }
}
