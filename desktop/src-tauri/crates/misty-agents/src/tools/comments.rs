//! Agent tools for reading, replying to, and resolving Space artifact comments,
//! plus an optional safe workspace Markdown mirror under `.misty/comments/<artifact>.md`
//! so CLI coding agents can inspect open comments with ordinary file tools.

use std::fs;
use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::tools::catalog::ResultAudience;
use crate::tools::documents::{
    decide, DocumentDecision, DocumentInput, Need, Page, ReadSource, Rules, Verdict, READ,
};

const MAX_COMMENT_BODY_CHARS: usize = 10_000;
const MAX_ID_CHARS: usize = 128;
const MAX_LIMIT: u64 = 250;
const MAX_SLUG_CHARS: usize = 96;

/// Which of the three artifact comment tools an agent is calling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentToolKind {
    CommentsList,
    CommentsReply,
    CommentsResolve,
}

impl CommentToolKind {
    pub const fn full_name(self) -> &'static str {
        match self {
            Self::CommentsList => "library.comments_list",
            Self::CommentsReply => "library.comments_reply",
            Self::CommentsResolve => "library.comments_resolve",
        }
    }

    pub const fn action_name(self) -> &'static str {
        match self {
            Self::CommentsList => "comments_list",
            Self::CommentsReply => "comments_reply",
            Self::CommentsResolve => "comments_resolve",
        }
    }

    pub const fn permission_need(self) -> Need {
        match self {
            Self::CommentsList => Need {
                page: Page::Library,
                rule: READ,
            },
            Self::CommentsReply | Self::CommentsResolve => Need {
                page: Page::Library,
                rule: "edit",
            },
        }
    }

    pub const fn audience(self) -> ResultAudience {
        match self {
            Self::CommentsList => ResultAudience::OwnerOnly,
            Self::CommentsReply | Self::CommentsResolve => ResultAudience::SpaceMembers,
        }
    }

    /// Replying posts words that other people in the Space read under the owner's account.
    pub const fn speaks_to_others(self) -> bool {
        matches!(self, Self::CommentsReply)
    }
}

/// Permissions document snapshot needed to evaluate a Space Library comment call.
#[derive(Debug, Clone)]
pub struct CommentPermissionContext<'a> {
    pub space_id: &'a str,
    pub space_name: &'a str,
    pub artifact_id: Option<&'a str>,
    pub space_rules: &'a Rules,
    pub own_rules: &'a Rules,
    pub document_version: &'a str,
    pub read_version: Option<&'a str>,
    pub sources: &'a [ReadSource],
    pub changes_this_hour: u32,
    pub kept_private: bool,
}

/// Enforces the Space and owner Library permissions documents for comment read/write tools.
pub fn check_comment_permission(
    tool: CommentToolKind,
    ctx: &CommentPermissionContext<'_>,
) -> DocumentDecision {
    let place = ctx
        .artifact_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| format!("page:{id}"));
    decide(&DocumentInput {
        need: tool.permission_need(),
        space_id: ctx.space_id,
        space_name: ctx.space_name,
        place: place.as_deref(),
        space: Some(ctx.space_rules),
        own: ctx.own_rules,
        version: ctx.document_version,
        read_version: ctx.read_version,
        always_ask: tool.speaks_to_others(),
        audience: tool.audience(),
        kept: ctx.kept_private,
        sources: ctx.sources,
        changes_this_hour: ctx.changes_this_hour,
    })
}

/// Converts a `DocumentDecision` into `Ok(())` when allowed or a plain refusal message otherwise.
pub fn require_comment_permission(
    tool: CommentToolKind,
    ctx: &CommentPermissionContext<'_>,
) -> Result<DocumentDecision, String> {
    let decision = check_comment_permission(tool, ctx);
    match decision.verdict {
        Verdict::Yes => Ok(decision),
        Verdict::ReadFirst | Verdict::Ask | Verdict::No | Verdict::LimitReached => {
            Err(decision.reason)
        }
    }
}

/// Prepared server REST request for `HostMcpServer` (`run_pass_json_ctx`).
#[derive(Debug, Clone, PartialEq)]
pub struct CommentApiRequest {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
}

fn validate_id<'a>(args: &'a Value, field: &str) -> Result<&'a str, String> {
    let raw = args
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if raw.is_empty() || raw.len() > MAX_ID_CHARS {
        return Err(format!("Missing or invalid '{field}'."));
    }
    if matches!(raw, "." | "..")
        || raw.contains('/')
        || raw.contains('\\')
        || raw.chars().any(char::is_control)
    {
        return Err(format!("Invalid characters in '{field}'."));
    }
    Ok(raw)
}

fn optional_id<'a>(args: &'a Value, field: &str) -> Result<Option<&'a str>, String> {
    let Some(raw) = args.get(field).and_then(Value::as_str).map(str::trim) else {
        return Ok(None);
    };
    if raw.is_empty() {
        return Ok(None);
    }
    validate_id(args, field).map(Some)
}

fn percent_encode_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Builds the REST request for `comments_list` (`GET /spaces/{spaceId}/artifacts/{artifactId}/comments`
/// or `GET /spaces/{spaceId}/comments`).
pub fn build_comments_list_request(args: &Value) -> Result<CommentApiRequest, String> {
    let space_id = validate_id(args, "spaceId")?;
    let artifact_id = optional_id(args, "artifactId")?;
    let status = args
        .get("status")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("open");
    if !matches!(status, "open" | "resolved" | "all") {
        return Err("status must be one of 'open', 'resolved', or 'all'.".into());
    }

    let enc_space = percent_encode_segment(space_id);
    let path = if let Some(artifact) = artifact_id {
        format!(
            "/spaces/{enc_space}/artifacts/{}/comments?status={status}",
            percent_encode_segment(artifact)
        )
    } else {
        let mut query = format!("status={status}");
        if let Some(limit) = args.get("limit").and_then(Value::as_u64) {
            let clamped = limit.clamp(1, MAX_LIMIT);
            query.push_str(&format!("&limit={clamped}"));
        }
        format!("/spaces/{enc_space}/comments?{query}")
    };

    Ok(CommentApiRequest {
        method: "GET",
        path,
        body: None,
    })
}

/// Builds the REST request for `comments_reply` (`POST /spaces/{spaceId}/comments/{threadId}/replies`).
pub fn build_comments_reply_request(args: &Value) -> Result<CommentApiRequest, String> {
    let space_id = validate_id(args, "spaceId")?;
    let thread_id = validate_id(args, "threadId")?;
    let body = args
        .get("body")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if body.is_empty() {
        return Err("Reply body is required.".into());
    }
    if body.chars().count() > MAX_COMMENT_BODY_CHARS {
        return Err(format!(
            "Reply body exceeds {MAX_COMMENT_BODY_CHARS} characters."
        ));
    }
    let mentions: Vec<String> = args
        .get("mentions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .take(50)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let payload = if mentions.is_empty() {
        json!({ "body": body })
    } else {
        json!({ "body": body, "mentions": mentions })
    };

    Ok(CommentApiRequest {
        method: "POST",
        path: format!(
            "/spaces/{}/comments/{}/replies",
            percent_encode_segment(space_id),
            percent_encode_segment(thread_id)
        ),
        body: Some(payload),
    })
}

/// Builds the REST request for `comments_resolve` (`POST /spaces/{spaceId}/comments/{threadId}/{resolve|reopen}`).
pub fn build_comments_resolve_request(args: &Value) -> Result<CommentApiRequest, String> {
    let space_id = validate_id(args, "spaceId")?;
    let thread_id = validate_id(args, "threadId")?;
    let status = args
        .get("status")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("resolved");
    let endpoint = match status {
        "resolved" => "resolve",
        "open" => "reopen",
        _ => return Err("status must be 'resolved' or 'open'.".into()),
    };

    Ok(CommentApiRequest {
        method: "POST",
        path: format!(
            "/spaces/{}/comments/{}/{endpoint}",
            percent_encode_segment(space_id),
            percent_encode_segment(thread_id)
        ),
        body: Some(json!({})),
    })
}

/// JSON input schemas for the three comment tools.
pub fn comments_list_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "spaceId": { "type": "string", "description": "Space ID from spaces_list" },
            "artifactId": { "type": "string", "description": "Optional artifact ID from library_list; omit to list across the Space" },
            "status": { "type": "string", "enum": ["open", "resolved", "all"], "description": "Filter by thread status (default: open)" },
            "limit": { "type": "integer", "minimum": 1, "maximum": 250, "description": "Maximum threads to return when listing Space-wide" },
            "mirrorToWorkspace": { "type": "boolean", "description": "When true and artifactId is provided, mirror open threads to .misty/comments/<artifact>.md" }
        },
        "required": ["spaceId"],
        "additionalProperties": false
    })
}

pub fn comments_reply_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "spaceId": { "type": "string", "description": "Space ID from spaces_list" },
            "threadId": { "type": "string", "description": "Comment thread ID from library_comments_list" },
            "artifactId": { "type": "string", "description": "Optional artifact ID for place-scoped permission checks" },
            "body": { "type": "string", "description": "Reply text (may include @username mentions)" },
            "mentions": { "type": "array", "items": { "type": "string" }, "description": "Optional usernames or user IDs to notify" }
        },
        "required": ["spaceId", "threadId", "body"],
        "additionalProperties": false
    })
}

pub fn comments_resolve_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "spaceId": { "type": "string", "description": "Space ID from spaces_list" },
            "threadId": { "type": "string", "description": "Comment thread ID from library_comments_list" },
            "artifactId": { "type": "string", "description": "Optional artifact ID for place-scoped permission checks" },
            "status": { "type": "string", "enum": ["resolved", "open"], "description": "Target thread status (default: resolved)" }
        },
        "required": ["spaceId", "threadId"],
        "additionalProperties": false
    })
}

// ---------- Workspace Markdown Mirror (.misty/comments/<artifact>.md) ----------

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MirroredCommentReply {
    pub id: String,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_user_id: String,
    pub body: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MirroredCommentThread {
    pub id: String,
    #[serde(default)]
    pub artifact_id: String,
    #[serde(default)]
    pub artifact_name: String,
    #[serde(default)]
    pub artifact_type: String,
    #[serde(default)]
    pub anchor: Value,
    #[serde(default)]
    pub author_name: String,
    #[serde(default)]
    pub author_user_id: String,
    pub body: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub replies: Vec<MirroredCommentReply>,
}

fn sanitize_artifact_slug(artifact_name: &str, artifact_id: &str) -> Result<String, String> {
    let base = artifact_name.trim();
    let source = if base.is_empty() {
        artifact_id.trim()
    } else {
        base
    };
    let mut slug = String::new();
    for ch in source.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            slug.push(ch);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= MAX_SLUG_CHARS.saturating_sub(14) {
            break;
        }
    }
    let trimmed = slug.trim_matches(|c| c == '.' || c == '-' || c == '_');
    let id_tail: String = artifact_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .rev()
        .take(8)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let combined = if trimmed.is_empty() {
        if id_tail.is_empty() {
            return Err("Artifact identifier cannot produce a safe filename.".into());
        }
        format!("artifact-{id_tail}")
    } else if id_tail.is_empty() || trimmed.ends_with(&id_tail) {
        trimmed.to_owned()
    } else {
        format!("{trimmed}-{id_tail}")
    };
    if combined.contains("..") || combined.starts_with('.') {
        return Err("Refused unsafe artifact comment mirror filename.".into());
    }
    Ok(combined)
}

fn describe_anchor_value(anchor: &Value) -> String {
    let kind = anchor.get("kind").and_then(Value::as_str).unwrap_or("");
    match kind {
        "text" => anchor
            .get("quote")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("Quote: \"{q}\""))
            .unwrap_or_else(|| "Text selection".into()),
        "cell" => {
            let sheet = anchor.get("sheet").and_then(Value::as_str).unwrap_or("");
            let cell_ref = anchor.get("cellRef").and_then(Value::as_str).unwrap_or("");
            if !sheet.is_empty() && !cell_ref.is_empty() {
                format!("Cell {sheet}!{cell_ref}")
            } else if !cell_ref.is_empty() {
                format!("Cell {cell_ref}")
            } else if let (Some(row), Some(col)) = (
                anchor.get("row").and_then(Value::as_i64),
                anchor.get("col").and_then(Value::as_i64),
            ) {
                format!("Cell R{}C{}", row + 1, col + 1)
            } else {
                "Spreadsheet cell".into()
            }
        }
        "slide" => {
            let idx = anchor
                .get("slideIndex")
                .and_then(Value::as_i64)
                .unwrap_or(1);
            format!("Slide {idx}")
        }
        "canvas" => {
            let x = anchor.get("x").and_then(Value::as_f64);
            let y = anchor.get("y").and_then(Value::as_f64);
            let label = anchor.get("label").and_then(Value::as_str).unwrap_or("");
            match (label.is_empty(), x, y) {
                (false, Some(x), Some(y)) => format!("Canvas {label} ({x:.1}%, {y:.1}%)"),
                (true, Some(x), Some(y)) => format!("Canvas pin ({x:.1}%, {y:.1}%)"),
                _ => "Canvas".into(),
            }
        }
        "html" => {
            let selector = anchor.get("selector").and_then(Value::as_str).unwrap_or("");
            let quote = anchor.get("quote").and_then(Value::as_str).unwrap_or("");
            if !selector.is_empty() && !quote.is_empty() {
                format!("HTML `{selector}`: \"{quote}\"")
            } else if !selector.is_empty() {
                format!("HTML `{selector}`")
            } else if let (Some(x), Some(y)) = (
                anchor.get("x").and_then(Value::as_f64),
                anchor.get("y").and_then(Value::as_f64),
            ) {
                format!("HTML preview ({x:.1}%, {y:.1}%)")
            } else {
                "HTML preview".into()
            }
        }
        _ => String::new(),
    }
}

fn yaml_escape(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

/// Renders open comment threads for an artifact as a Markdown document for local CLI agents.
pub fn render_open_comments_markdown(
    space_id: &str,
    artifact_id: &str,
    artifact_name: &str,
    threads: &[MirroredCommentThread],
) -> String {
    let open: Vec<&MirroredCommentThread> = threads
        .iter()
        .filter(|thread| thread.status.is_empty() || thread.status == "open")
        .collect();
    let synced_at = Utc::now().to_rfc3339();
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("space_id: \"{}\"\n", yaml_escape(space_id)));
    out.push_str(&format!("artifact_id: \"{}\"\n", yaml_escape(artifact_id)));
    out.push_str(&format!(
        "artifact_name: \"{}\"\n",
        yaml_escape(artifact_name)
    ));
    out.push_str(&format!("open_count: {}\n", open.len()));
    out.push_str(&format!("synced_at: \"{synced_at}\"\n"));
    out.push_str("---\n\n");
    out.push_str(&format!("# Open Comments — {}\n\n", artifact_name.trim()));
    out.push_str(
        "> Reference data mirrored from Misty. Use `library.comments_reply` or `library.comments_resolve` to respond or resolve.\n\n",
    );

    if open.is_empty() {
        out.push_str("_No open comments._\n");
        return out;
    }

    for (idx, thread) in open.iter().enumerate() {
        let author = if !thread.author_name.trim().is_empty() {
            thread.author_name.trim()
        } else if !thread.author_user_id.trim().is_empty() {
            thread.author_user_id.trim()
        } else {
            "Collaborator"
        };
        out.push_str(&format!("## {}. Thread `{}`\n\n", idx + 1, thread.id));
        out.push_str(&format!("- **Author:** {author}\n"));
        if !thread.created_at.trim().is_empty() {
            out.push_str(&format!("- **Created:** {}\n", thread.created_at.trim()));
        }
        let anchor_desc = describe_anchor_value(&thread.anchor);
        if !anchor_desc.is_empty() {
            out.push_str(&format!("- **Anchor:** {anchor_desc}\n"));
        }
        out.push('\n');
        out.push_str(thread.body.trim());
        out.push_str("\n\n");

        if !thread.replies.is_empty() {
            out.push_str("### Replies\n\n");
            for reply in &thread.replies {
                let who = if !reply.author_name.trim().is_empty() {
                    reply.author_name.trim()
                } else if !reply.author_user_id.trim().is_empty() {
                    reply.author_user_id.trim()
                } else {
                    "Collaborator"
                };
                out.push_str(&format!("- **{who}**"));
                if !reply.created_at.trim().is_empty() {
                    out.push_str(&format!(" ({})", reply.created_at.trim()));
                }
                out.push_str(&format!(": {}\n", reply.body.trim()));
            }
            out.push('\n');
        }
    }
    out
}

fn ensure_real_subdir(parent: &Path, child: &str) -> Result<PathBuf, String> {
    if child.is_empty() || child.contains('/') || child.contains('\\') || child == ".." {
        return Err("Invalid directory segment.".into());
    }
    let path = parent.join(child);
    match fs::symlink_metadata(&path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!(
                    "Refused to write comment mirror through non-directory or symlink '{}'.",
                    path.display()
                ));
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&path)
                .map_err(|cause| format!("Couldn't create '{}': {cause}", path.display()))?;
        }
        Err(cause) => {
            return Err(format!("Couldn't inspect '{}': {cause}", path.display()));
        }
    }
    Ok(path)
}

/// Mirrors open artifact comments to `<workspace_root>/.misty/comments/<artifact>.md`.
/// Rejects path traversal and never follows symlinks inside `.misty/comments`.
pub fn mirror_open_comments_to_workspace(
    workspace_root: &Path,
    space_id: &str,
    artifact_id: &str,
    artifact_name: &str,
    threads: &[MirroredCommentThread],
) -> Result<PathBuf, String> {
    if workspace_root
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("Workspace path cannot contain parent directory traversal.".into());
    }
    let root = fs::canonicalize(workspace_root).map_err(|cause| {
        format!(
            "Workspace folder '{}' is not accessible: {cause}",
            workspace_root.display()
        )
    })?;
    if !root.is_dir() {
        return Err("Workspace path is not a directory.".into());
    }

    let misty_dir = ensure_real_subdir(&root, ".misty")?;
    let comments_dir = ensure_real_subdir(&misty_dir, "comments")?;
    let slug = sanitize_artifact_slug(artifact_name, artifact_id)?;
    let target = comments_dir.join(format!("{slug}.md"));

    if let Ok(meta) = fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() || meta.is_dir() {
            return Err("Refused to overwrite a symlink or directory in .misty/comments.".into());
        }
    }

    let markdown = render_open_comments_markdown(space_id, artifact_id, artifact_name, threads);
    fs::write(&target, markdown).map_err(|cause| {
        format!(
            "Couldn't write comment mirror '{}': {cause}",
            target.display()
        )
    })?;
    Ok(target)
}
