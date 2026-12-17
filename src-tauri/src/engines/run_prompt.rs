use std::path::PathBuf;

use serde_json::Value;

const HISTORY_SEED_LIMIT: usize = 60_000;

pub(super) fn is_command(typed: &str) -> bool {
    typed.trim_start().starts_with('/')
}

pub(super) fn history_note(history: &Value) -> Option<String> {
    let turns = history.as_array().filter(|turns| !turns.is_empty())?;
    let mut kept: Vec<String> = Vec::new();
    let mut size = 0;
    for turn in turns.iter().rev() {
        let asked = turn["prompt"].as_str().unwrap_or("").trim();
        if asked.is_empty() {
            continue;
        }
        let reply = turn["reply"].as_str().unwrap_or("").trim();
        let text = if reply.is_empty() {
            format!("The person: {asked}")
        } else {
            format!("The person: {asked}\n\nYou: {reply}")
        };
        size += text.len();
        if size > HISTORY_SEED_LIMIT && !kept.is_empty() {
            break;
        }
        kept.push(text);
    }
    if kept.is_empty() {
        return None;
    }
    kept.reverse();
    Some(format!(
        "# Earlier in this chat\nThis chat continues an earlier conversation with the person. Here it is, oldest first:\n\n{}",
        kept.join("\n\n")
    ))
}

pub(super) fn work_note(in_space: bool, linked_thread: bool) -> String {
    let mut note = if linked_thread {
        String::from(
            "# Where you work\nThe person selected this linked working folder. Treat its contents as \
their own local files. Misty keeps thread outputs in a separate thread folder. Never treat a project \
outputs/ directory as a place for chat deliverables or automatically copy project files into the thread.",
        )
    } else {
        String::from(
        "# Where you work\nThis folder is your own working folder for this chat, kept by Misty on this \
computer. Put what you make for the person (documents, pictures, video, audio, designs, data, reports, a \
script they asked for) in outputs/ at the top of your folder, and do any other work anywhere else in your \
folder. The person sees what is in outputs/. A folder the person gives you is theirs: what you write there \
is their own files, never an output and never shared.",
        )
    };
    if in_space {
        note.push_str(
            "\n\nNothing you make is shared with anyone unless you upload it to the Space's artifacts with \
artifacts_save, which you do only when the person asks or the Space's memory says to (read it with \
memory_read and scope \"space\"). \
Uploading the same output again makes a new version of its artifact. Never overwrite a newer version of an \
artifact: when an upload is refused because the artifact changed since you took it in, take in the newer \
version first with artifacts_open, make your changes on it, then upload again.",
        );
    } else {
        note.push_str(" Nothing you make is shared with anyone.");
    }
    note.push_str(
        "\n\nSending, posting, deleting and paying through a connected app always ask the person first. \
When these rules, the Space's memory and the person's own notes disagree, these rules win, then the \
Space's memory, then the person's notes; when the Space's memory and a person's note disagree, ask the \
person in front of you.",
    );
    note
}

pub(super) fn agent_note(agent: &Value) -> Option<String> {
    let name = agent["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        return None;
    }
    let who = format!(
        "# Who you are\nIn this chat you are {name}, an agent the person made in Misty. Your name is \
{name}: never call yourself Misty, the app, or the engine you run on, and don't sign your replies with your name."
    );
    match agent["instructions"].as_str().map(str::trim) {
        Some(instructions) if !instructions.is_empty() => {
            Some(format!("{who}\n\n# Your instructions\n{instructions}"))
        }
        _ => Some(who),
    }
}

pub(super) fn kit_note(kit: &Value) -> Option<String> {
    let kinds = [("mcp_servers", "MCP servers"), ("connectors", "connectors")];
    let named: Vec<String> = kinds
        .iter()
        .filter_map(|(key, label)| {
            let items: Vec<&str> = kit[*key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .take(100)
                .collect();
            (!items.is_empty()).then(|| format!("{label}: {}", items.join(", ")))
        })
        .collect();
    if named.is_empty() {
        return None;
    }
    Some(format!(
        "# Your kit\nThese MCP servers and connectors are part of how you work, so reach \
for them when they fit: {}.",
        named.join("; ")
    ))
}

pub(super) const BROWSER_NOTE: &str = "# Misty's browser\nWhen Misty's browser tools are available \
to you through the misty MCP server, use Misty's browser for web work: open a tab with screen_open, read \
it with browser_snapshot and act with browser_steps, or do several page steps in one browser_run program. \
Save what a program collects with its saveAs option rather than copying it into files yourself. The person \
can watch it and take over.";

pub(super) fn system_text(notes: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let notes: Vec<String> = notes
        .into_iter()
        .flatten()
        .map(|note| note.trim().to_string())
        .filter(|note| !note.is_empty())
        .collect();
    (!notes.is_empty()).then(|| notes.join("\n\n"))
}

pub(super) fn turn_text(typed: &str, files: &[PathBuf], teammates: &Value) -> String {
    if is_command(typed) {
        return typed.to_string();
    }
    let prompt = with_attached_files(typed.to_string(), files);
    with_teammates(prompt, teammates)
}

pub(super) fn save_images(attachments: &Value) -> Vec<PathBuf> {
    attachments
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|attachment| {
            let mime = attachment["mime_type"].as_str()?;
            let (head, data) = attachment["data_url"].as_str()?.split_once(";base64,")?;
            if !mime.starts_with("image/") || head != format!("data:{mime}") {
                return None;
            }
            let ending = match mime {
                "image/jpeg" => "jpg",
                "image/gif" => "gif",
                "image/webp" => "webp",
                _ => "png",
            };
            super::images::save_pasted_image(data.to_string(), ending.to_string())
                .ok()
                .map(PathBuf::from)
        })
        .take(8)
        .collect()
}

pub(crate) fn attached_files_dir(run_id: &str) -> PathBuf {
    let name: String = run_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(80)
        .collect();
    crate::engines::support::paths::app_home()
        .join("attached-files")
        .join(if name.is_empty() { "run".into() } else { name })
}

pub(crate) fn sweep_attached_files() {
    let _ = ::files::fs::remove_dir_all(
        crate::engines::support::paths::app_home().join("attached-files"),
    );
}

fn attachment_file_name(name: &str, mime: &str, index: usize) -> String {
    let base: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .take(120)
        .collect();
    let base = base.trim().trim_start_matches('.');
    let base = if base.is_empty() {
        format!("attachment-{}", index + 1)
    } else {
        base.to_string()
    };
    let lower = base.to_ascii_lowercase();
    if mime.starts_with("text/") && (!base.contains('.') || lower.ends_with(".docx")) {
        format!("{base}.txt")
    } else {
        base
    }
}

pub(super) fn save_files(attachments: &Value, run_id: &str) -> Vec<PathBuf> {
    use base64::Engine as _;
    let dir = attached_files_dir(run_id);
    let mut saved = Vec::new();
    for (index, attachment) in attachments.as_array().into_iter().flatten().enumerate() {
        let Some(mime) = attachment["mime_type"].as_str() else {
            continue;
        };
        if mime.starts_with("image/") {
            continue;
        }
        let Some((head, data)) = attachment["data_url"]
            .as_str()
            .and_then(|url| url.split_once(";base64,"))
        else {
            continue;
        };
        if head != format!("data:{mime}") {
            continue;
        }
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data.trim()) else {
            continue;
        };
        if bytes.is_empty() || bytes.len() > 10 * 1024 * 1024 {
            continue;
        }
        let name = attachment_file_name(attachment["name"].as_str().unwrap_or(""), mime, index);
        let mut path = dir.join(&name);
        let mut suffix = index + 1;
        while saved
            .iter()
            .any(|used: &PathBuf| used.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
        {
            path = dir.join(format!("{suffix}-{name}"));
            suffix += 1;
        }
        if ::files::fs::create_dir_all(&dir).is_err() || ::files::fs::write(&path, &bytes).is_err()
        {
            continue;
        }
        saved.push(path);
        if saved.len() == 8 {
            break;
        }
    }
    saved
}

/// Advertise only adapters whose private launcher validates the whole batch.
pub(super) fn supports_private_attachments(engine: &str) -> bool {
    matches!(engine, "claude" | "codex")
}

/// Private text-only scratch sessions (such as local bot rooms) are supported
/// across all five offered CLI engines when no attachments are present.
pub(super) fn supports_private_scratch(engine: &str) -> bool {
    matches!(engine, "claude" | "codex" | "gemini" | "grok" | "agy")
}

fn invalid_private_session(body: &Value, engine: &str, scratch_only: bool) -> bool {
    let supported = if scratch_only {
        supports_private_scratch(engine)
    } else {
        supports_private_attachments(engine)
    };
    !supported
        || !matches!(
            body["permission_mode"].as_str(),
            Some("supervised" | "plan")
        )
        || body["space_id"].as_str().is_some_and(|s| !s.is_empty())
        || ["space", "channel", "session_id"]
            .iter()
            .any(|key| body["engine"][*key].is_string())
        || [
            "agent_kit",
            "hub",
            "capture",
            "agent_memory",
            "history_turns",
            "delegated_from",
        ]
        .iter()
        .any(|key| !body[*key].is_null())
        || ["context", "device_contexts"]
            .iter()
            .any(|key| body[*key].as_array().is_some_and(|items| !items.is_empty()))
        || ["computer_use", "browser"]
            .iter()
            .any(|key| body[*key].as_bool() == Some(true))
        || body["hosted"].as_bool() == Some(true)
        || is_command(body["prompt"].as_str().unwrap_or_default())
}

pub(super) fn validate_scratch(body: &Value, engine: &str) -> Result<(), String> {
    let id = body["conversation_id"].as_str().and_then(|value| value.strip_prefix("scratch_"));
    let model = body["engine"]["model"].as_str().unwrap_or("");
    if !cfg!(desktop) || invalid_private_session(body, engine, true)
        || body["private_scratch"] != true || !body["private_worktree"].is_null()
        || body["private_attachments"] == true || body["engine"]["fresh"] != true
        || !id.is_some_and(|id| uuid::Uuid::parse_str(id).is_ok_and(|key| key.get_version_num() == 4 && key.to_string() == id))
        || !body["attachments"].as_array().is_some_and(Vec::is_empty)
        || !body["prompt"].as_str().is_some_and(|text| !text.trim().is_empty())
        || (!model.is_empty() && (!super::plain_choice(model) || body["model_id"] != model))
        || body["engine"]["teammates"].is_string()
        || ["origin_device_id","parent_run_id","resumed_from","task_id","channel_id"]
            .iter().any(|key| !body[*key].is_null())
        || (body["collaboration_mode"] == "plan") != (body["permission_mode"] == "plan")
    {
        return Err("Use a new private local CLI session without shared context.".into());
    }
    Ok(())
}

// The renderer has to opt into the same all-or-nothing path as a private file
// review. A partial set must never fall through to the optional media path.
fn comparison_files(body: &Value) -> bool {
    let Some(rows) = body["attachments"].as_array() else {
        return false;
    };
    let ids = body["attachment_ids"].as_array();
    if rows.is_empty() {
        return body["private_attachments"] != true
            && (body["attachment_ids"].is_null() || ids.is_some_and(Vec::is_empty));
    }
    let Some(ids) = ids else {
        return false;
    };
    if body["private_attachments"] != true || rows.len() > 4 || ids.len() != rows.len() {
        return false;
    }
    let mut seen = std::collections::HashSet::new();
    rows.iter().zip(ids).all(|(row, expected)| {
        let Some(id) = row["id"].as_str() else {
            return false;
        };
        id.starts_with("attachment_")
            && id.len() > "attachment_".len()
            && expected.as_str() == Some(id)
            && seen.insert(id)
            && matches!(
                row["mime_type"].as_str(),
                Some("image/jpeg" | "image/png" | "image/webp" | "text/plain" | "application/pdf")
            )
            && row["data_url"].as_str().is_some_and(|data| !data.is_empty())
    })
}

pub(super) fn validate_comparison(body: &Value, engine: &str) -> Result<(), String> {
    let model = body["engine"]["model"].as_str().unwrap_or("");
    if invalid_private_session(body, engine, false)
        || !comparison_files(body)
        || !body["channel_id"].is_null()
        || !body["task_id"].is_null()
        || !body["prompt"].as_str().is_some_and(|text| !text.trim().is_empty())
        || !body["conversation_id"].as_str().is_some_and(|id| id.starts_with("comparison_"))
        || !body["engine"]["fresh"].as_bool().unwrap_or(false)
        || !super::plain_choice(model)
        || model == "default"
        || body["model_id"] != model
        || body["engine"]["teammates"].is_string()
        || !body["origin_device_id"].is_null()
        || !body["parent_run_id"].is_null()
        || !body["resumed_from"].is_null()
        || (body["collaboration_mode"] == "plan") != (body["permission_mode"] == "plan")
    {
        return Err("Choose a listed model and a fresh, supervised or plan worktree session.".into());
    }
    Ok(())
}

/// Existing turns may have optional media. A private file review must either
/// deliver every selected input to the local adapter or leave the draft intact.
pub(super) fn private_inputs(
    body: &Value,
    run: &str,
    engine: &str,
    accepts_images: bool,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    let attachments = &body["attachments"];
    let rows = attachments.as_array().ok_or("Select a file to review.")?;
    if invalid_private_session(body, engine, false)
        || !(1..=4).contains(&rows.len())
        || rows.iter().any(|row| match row["mime_type"].as_str() {
            Some("image/jpeg" | "image/png" | "image/webp") => !accepts_images,
            Some("text/plain" | "application/pdf") => false,
            _ => true,
        })
    {
        return Err("These files cannot run in this session. Choose a supervised local Claude Code or Codex session.".into());
    }
    let images = save_images(attachments);
    let files = save_files(attachments, run);
    if images.len() + files.len() != rows.len() {
        for path in images.iter().chain(&files) {
            let _ = ::files::fs::remove_file(path);
        }
        return Err(
            "A file could not be prepared on this Mac. Check the attachment and try again.".into(),
        );
    }
    Ok((images, files))
}

pub(super) fn with_attached_files(prompt: String, files: &[PathBuf]) -> String {
    if files.is_empty() || prompt.trim_start().starts_with('/') {
        return prompt;
    }
    let list: Vec<String> = files
        .iter()
        .map(|path| format!("- {}", path.display()))
        .collect();
    format!(
        "{prompt}\n\n(I attached {}. Read {} with your file tools before answering:)\n{}",
        if files.len() == 1 {
            "a file"
        } else {
            "these files"
        },
        if files.len() == 1 { "it" } else { "them" },
        list.join("\n")
    )
}

pub(super) fn with_teammates(prompt: String, note: &Value) -> String {
    match note.as_str().map(str::trim) {
        Some(note) if !note.is_empty() && !prompt.trim_start().starts_with('/') => {
            let note: String = note.chars().take(2_000).collect();
            format!("{note}\n\n{prompt}")
        }
        _ => prompt,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn comparison_turns_refuse_shared_context_and_permission_changes() {
        let input = json!({
            "conversation_id":"comparison_a", "permission_mode":"plan", "collaboration_mode":"plan",
            "prompt":"Compare the two paths", "model_id":"one", "attachments":[],
            "engine":{"id":"codex","model":"one","fresh":true}
        });
        assert!(validate_comparison(&input, "codex").is_ok());
        assert!(validate_comparison(&input, "unknown").is_err());
        for (key, value) in [
            ("space_id", json!("team")),
            ("prompt", json!("/permissions")),
            ("model_id", json!("other")),
            ("agent_kit", json!({})),
            ("permission_mode", json!("full-access")),
            ("collaboration_mode", json!("act")),
            ("conversation_id", json!("ordinary")),
            ("attachments", json!([{}])),
        ] {
            let mut changed = input.clone();
            changed[key] = value;
            assert!(validate_comparison(&changed, "codex").is_err(), "{key}");
        }
    }

    #[test]
    fn comparison_turns_require_matching_private_files_and_never_shared_context() {
        let file = json!({"id":"attachment_a","mime_type":"text/plain","data_url":"data:text/plain;base64,YQ=="});
        let input = json!({
            "conversation_id":"comparison_a", "permission_mode":"plan", "collaboration_mode":"plan",
            "prompt":"Compare", "model_id":"one", "attachments":[file.clone()],
            "private_attachments":true, "attachment_ids":["attachment_a"],
            "engine":{"id":"codex","model":"one","fresh":true}
        });
        assert!(validate_comparison(&input, "codex").is_ok());
        for (key, value) in [
            ("private_attachments", Value::Null),
            ("attachment_ids", json!(["attachment_b"])),
            ("attachments", json!([])),
            ("attachments", json!([{"id":"attachment_a","mime_type":"application/octet-stream"}])),
            ("space_id", json!("shared")),
            ("channel_id", json!("channel")),
            ("task_id", json!("job")),
            ("origin_device_id", json!("device")),
        ] {
            let mut changed = input.clone();
            changed[key] = value;
            assert!(validate_comparison(&changed, "codex").is_err(), "{key}");
        }
        let mut changed = input.clone();
        changed["attachment_ids"] = json!(["attachment_a", "attachment_a"]);
        changed["attachments"] = json!([file.clone(), file]);
        assert!(validate_comparison(&changed, "codex").is_err());
    }

    #[cfg(desktop)]
    #[test]
    fn scratch_requires_a_fresh_private_supervised_cli_with_no_external_context() {
        let input = json!({
            "conversation_id": format!("scratch_{}",uuid::Uuid::new_v4()),
            "prompt":"Tell me about this task","permission_mode":"supervised","collaboration_mode":"act",
            "private_scratch":true,"engine":{"id":"codex","fresh":true,"model":""},"attachments":[],
        });
        assert!(validate_scratch(&input, "codex").is_ok());
        assert!(validate_scratch(&input, "other").is_err());
        for (key,value) in [
            ("conversation_id",json!("ordinary")),("space_id",json!("shared")),
            ("permission_mode",json!("full-access")),("private_attachments",json!(true)),
            ("agent_memory",json!({})), ("parent_run_id",json!("another")),
            ("attachments",json!([{}])), ("hosted",json!(true)),("prompt",json!("/continue")),
        ] {
            let mut changed = input.clone();
            changed[key] = value;
            assert!(validate_scratch(&changed,"claude").is_err(),"{key}");
        }
    }

    #[test]
    fn advertises_only_local_review_adapters() {
        assert!(supports_private_attachments("claude"));
        assert!(supports_private_attachments("codex"));
        assert!(!supports_private_attachments("agy"));
        assert!(!supports_private_attachments("grok"));
        assert!(!supports_private_attachments(""));
    }

    #[test]
    fn scratch_sessions_support_all_five_engines_without_attachments() {
        let id = format!("scratch_{}", uuid::Uuid::new_v4());
        let base = json!({
            "conversation_id": id,
            "permission_mode": "supervised",
            "collaboration_mode": "act",
            "private_scratch": true,
            "private_attachments": false,
            "attachments": [],
            "prompt": "Compare approaches",
            "engine": { "fresh": true }
        });
        for engine in ["claude", "codex", "gemini", "grok", "agy"] {
            assert!(supports_private_scratch(engine));
            assert!(validate_scratch(&base, engine).is_ok(), "scratch failed for {engine}");
        }
        assert!(!supports_private_scratch("unknown"));
        assert!(validate_scratch(&base, "unknown").is_err());

        let mut with_attachments = base.clone();
        with_attachments["private_attachments"] = json!(true);
        assert!(validate_scratch(&with_attachments, "gemini").is_err());
        assert!(validate_scratch(&with_attachments, "grok").is_err());
        assert!(validate_scratch(&with_attachments, "agy").is_err());

        let mut non_empty = base;
        non_empty["attachments"] = json!([{ "name": "a.txt" }]);
        assert!(validate_scratch(&non_empty, "gemini").is_err());
    }

    #[test]
    fn private_inputs_require_a_supported_local_session_and_the_whole_batch() {
        let _home = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let run = format!("test-{}", uuid::Uuid::new_v4());
        let mut body = json!({
            "permission_mode": "supervised",
            "prompt": "Inspect these",
            "attachments":[
                {"name":"a.txt","mime_type":"text/plain","data_url":"data:text/plain;base64,YQ=="},
                {"name":"3-a.txt","mime_type":"text/plain","data_url":"data:text/plain;base64,Yg=="},
                {"name":"a.txt","mime_type":"text/plain","data_url":"data:text/plain;base64,Yw=="},
                {"name":"pic.png","mime_type":"image/png","data_url":"data:image/png;base64,AQID"}
            ]
        });
        assert!(private_inputs(&body, &run, "unknown", true).is_err());
        assert!(private_inputs(&body, &run, "codex", false).is_err());
        body["space_id"] = json!("shared");
        assert!(private_inputs(&body, &run, "claude", true).is_err());
        body["space_id"] = Value::Null;
        body["engine"] = json!({"channel":"shared"});
        assert!(private_inputs(&body, &run, "claude", true).is_err());
        body["engine"] = Value::Null;
        let (images, files) = private_inputs(&body, &run, "codex", true).unwrap();
        assert_eq!(images.len(), 1);
        assert_eq!(files.len(), 3);
        assert_eq!(::files::fs::read(&files[1]).unwrap(), b"b");
        assert_eq!(::files::fs::read(&files[2]).unwrap(), b"c");
        let _ = ::files::fs::remove_file(&images[0]);
        body["attachments"][3]["data_url"] = json!("broken");
        assert!(private_inputs(&body, &run, "claude", true).is_err());
        assert!(files.iter().all(|path| !::files::fs::is_file(path)));
        let _ = ::files::fs::remove_dir_all(attached_files_dir(&run));
    }

    #[test]
    fn documents_are_saved_for_the_engine_and_named_in_the_prompt() {
        let _home = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let run = format!("test-{}", uuid::Uuid::new_v4());
        let attachments = json!([
            { "name": "report.pdf", "mime_type": "application/pdf", "data_url": "data:application/pdf;base64,JVBERi0=" },
            { "name": "photo.png", "mime_type": "image/png", "data_url": "data:image/png;base64,AAAA" },
            { "name": "../../notes.docx", "mime_type": "text/plain", "data_url": "data:text/plain;base64,aGk=" },
            { "name": "bad.pdf", "mime_type": "application/pdf", "data_url": "data:text/html;base64,aGk=" },
        ]);
        let saved = save_files(&attachments, &run);
        let names: Vec<String> = saved
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["report.pdf", "notes.docx.txt"]);
        assert!(saved
            .iter()
            .all(|path| path.starts_with(attached_files_dir(&run))));
        assert_eq!(::files::fs::read(&saved[0]).unwrap(), b"%PDF-");
        let prompt = with_attached_files("Summarize".into(), &saved);
        assert!(prompt.starts_with("Summarize\n\n(I attached these files."));
        assert!(prompt.contains("report.pdf"));
        assert_eq!(with_attached_files("/compact".into(), &saved), "/compact");
        assert_eq!(with_attached_files("Hi".into(), &[]), "Hi");
        let _ = ::files::fs::remove_dir_all(attached_files_dir(&run));
    }

    #[test]
    fn a_fresh_session_is_given_the_earlier_turns_in_its_system_text() {
        let history = json!([
            { "prompt": "Name a fruit", "reply": "Mango", "created_at": "" },
            { "prompt": "  ", "reply": "skipped", "created_at": "" },
            { "prompt": "Another", "created_at": "" },
        ]);
        let seeded = history_note(&history).unwrap();
        assert!(seeded.starts_with("# Earlier in this chat\n"));
        assert!(seeded.contains("The person: Name a fruit\n\nYou: Mango\n\nThe person: Another"));
        assert!(!seeded.contains("skipped"));
        assert_eq!(history_note(&json!([])), None);
        assert_eq!(history_note(&Value::Null), None);
    }

    #[test]
    fn a_long_history_keeps_its_newest_turns() {
        let old = "x".repeat(HISTORY_SEED_LIMIT);
        let history = json!([
            { "prompt": old, "created_at": "" },
            { "prompt": "Newest", "created_at": "" },
        ]);
        let seeded = history_note(&history).unwrap();
        assert!(seeded.contains("The person: Newest"));
        assert!(!seeded.contains(&old));
    }

    fn juno() -> Value {
        json!({ "name": "Juno", "instructions": "Be brief." })
    }

    #[test]
    fn a_slash_command_reaches_the_engine_exactly_as_typed() {
        let _home = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let files = [attached_files_dir("slash").join("report.pdf")];
        let teammates = json!("Ana is editing app.rs.");
        for typed in [
            "/compact",
            "/init",
            "/review src/main.rs",
            "/my-skill do the thing",
            "/plugin:command arg",
            "  /status",
        ] {
            assert_eq!(turn_text(typed, &files, &teammates), typed);
        }
    }

    #[test]
    fn the_persona_and_context_never_ride_in_the_persons_turn() {
        let turn = turn_text("Hi there", &[], &Value::Null);
        assert_eq!(turn, "Hi there");
        let system = system_text([
            agent_note(&juno()),
            kit_note(&json!({ "skills": ["pdf"], "connectors": ["gmail"] })),
            Some(BROWSER_NOTE.into()),
        ])
        .unwrap();
        assert!(system.contains("you are Juno"));
        assert!(system.contains("# Your instructions\nBe brief."));
        assert!(system.contains("connectors: gmail"));
        assert!(!system.contains("pdf"));
        assert!(!turn.contains("Juno"));
        assert!(!turn.contains("Misty"));
    }

    #[test]
    fn the_work_note_states_mistys_own_rules() {
        let linked = work_note(true, true);
        assert!(linked.contains("separate thread folder"));
        assert!(!linked.contains("outputs/ at the top of your folder"));
        let note = work_note(true, false);
        assert!(note.starts_with("# Where you work\n"));
        assert!(note.contains("outputs/"));
        assert!(note.contains("the Space's artifacts"));
        assert!(note.contains("artifacts_save"));
        assert!(note.contains("the Space's memory says to"));
        assert!(note.contains("scope \"space\""));
        assert!(!note.contains("How we work"));
        assert!(!note.contains("Project's memory"));
        assert!(note.contains("Never overwrite a newer version"));
        assert!(note.contains("artifacts_open"));
        assert!(note.contains("gives you is theirs"));
        assert!(note.contains("ask the person first"));
        assert!(!note.contains("branch"));
        assert!(!note.contains("commit"));
        let alone = work_note(false, false);
        assert!(alone.contains("outputs/"));
        assert!(!alone.contains("artifacts_save"));
        assert!(alone.contains("Nothing you make is shared"));
    }

    #[test]
    fn the_system_text_drops_empty_notes() {
        assert_eq!(system_text([None, Some("  ".into())]), None);
        assert_eq!(agent_note(&json!({ "name": " " })), None);
        assert_eq!(kit_note(&json!({ "connectors": [] })), None);
        assert!(!agent_note(&json!({ "name": "Juno" }))
            .unwrap()
            .contains("# Your instructions"));
    }
}
