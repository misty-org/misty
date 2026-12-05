use std::path::PathBuf;

use serde_json::Value;

const HISTORY_SEED_LIMIT: usize = 60_000;

pub(super) fn with_history(prompt: String, history: &Value) -> String {
    let Some(turns) = history.as_array().filter(|turns| !turns.is_empty()) else {
        return prompt;
    };
    let mut kept: Vec<String> = Vec::new();
    let mut size = 0;
    for turn in turns.iter().rev() {
        let asked = turn["prompt"].as_str().unwrap_or("").trim();
        if asked.is_empty() {
            continue;
        }
        let reply = agent_runs::without_cursor_tags(turn["reply"].as_str().unwrap_or(""));
        let reply = reply.trim();
        let text = if reply.is_empty() {
            format!("Me: {asked}")
        } else {
            format!("Me: {asked}\n\nYou: {reply}")
        };
        size += text.len();
        if size > HISTORY_SEED_LIMIT && !kept.is_empty() {
            break;
        }
        kept.push(text);
    }
    if kept.is_empty() {
        return prompt;
    }
    kept.reverse();
    format!(
        "(This chat continues an earlier conversation. Here it is, oldest first:)\n\n{}\n\n---\n\n{prompt}",
        kept.join("\n\n")
    )
}

pub(super) fn with_project(
    prompt: String,
    project: Option<&super::project_clones::ChatProject>,
    branch: Option<&str>,
    resumed: bool,
) -> String {
    let Some(project) = project.filter(|_| !resumed) else {
        return prompt;
    };
    let name = project.name.trim();
    let named = match (name.is_empty(), project.key.is_empty()) {
        (false, false) => format!("{name} ({})", project.key),
        (false, true) => name.to_owned(),
        (true, false) => project.key.clone(),
        (true, true) => "a Project".to_owned(),
    };
    let mut lines = vec![format!(
        "This thread works in {named}, a Project of this Space."
    )];
    lines.push(match (project.repo.is_empty(), branch) {
        (false, Some(branch)) => format!(
            "Its code is the GitHub repository {}, and this folder is your own git worktree of it on the branch {branch}.",
            project.repo
        ),
        (false, None) => format!("Its code is the GitHub repository {}.", project.repo),
        (true, Some(branch)) => format!(
            "It has no GitHub repository. This folder is your own git worktree of the Project's folder on this computer, on the branch {branch}."
        ),
        (true, None) => {
            "It has no GitHub repository. This folder is the Project's folder on this computer.".to_owned()
        }
    });
    if !project.key.is_empty() {
        lines.push(format!(
            "Its tasks are read and changed with the task tools, naming the project {}.",
            project.key
        ));
    }
    if !project.task.is_empty() {
        lines.push(format!(
            "This thread is for the task {task}: read it in full with task_get {task}, through misty_call, and keep it current as you work.",
            task = project.task
        ));
    }
    format!("{prompt}\n\n# Your project\n{}", lines.join(" "))
}

pub(super) fn with_agent(prompt: String, agent: &Value, resumed: bool) -> String {
    let name = agent["name"].as_str().unwrap_or("").trim();
    if name.is_empty() {
        return prompt;
    }
    let who = format!(
        "(You are {name}, an agent made in Misty. Always speak as {name}: never call \
yourself Misty, the app, or the engine you run on, and don't sign your replies with your name."
    );
    let instructions = agent["instructions"].as_str().unwrap_or("").trim();
    if resumed || instructions.is_empty() {
        return format!("{who})\n\n{prompt}");
    }
    format!("{who} Your instructions:)\n\n{instructions}\n\n---\n\n{prompt}")
}

pub(super) fn with_kit(prompt: String, kit: &Value, resumed: bool) -> String {
    if resumed {
        return prompt;
    }
    let kinds = [
        ("skills", "skills"),
        ("plugins", "plugins"),
        ("mcp_servers", "MCP servers"),
        ("connectors", "connectors"),
    ];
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
        return prompt;
    }
    format!(
        "{prompt}\n\n(This agent's kit, the only skills, plugins, MCP servers and connectors it works with: \
{}. Don't use any other skill, plugin, MCP server or connector you find on this computer for this agent's work.)",
        named.join("; ")
    )
}

const BROWSER_HINT: &str = "\n\n(Use Misty's browser for this, through the misty MCP server: open a tab with \
screen_open, read it with browser_snapshot and act with browser_steps, or do several page steps in one \
browser_run program. Save what a program collects with its saveAs option rather than copying it into \
files yourself. I can watch it and take over.)";

pub(super) fn with_browser_hint(prompt: &str, browser: bool) -> String {
    if !browser {
        return prompt.to_string();
    }
    format!("{prompt}{BROWSER_HINT}")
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
    let _ = file_access::fs::remove_dir_all(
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
        if saved.contains(&path) {
            path = dir.join(format!("{}-{name}", index + 1));
        }
        if file_access::fs::create_dir_all(&dir).is_err()
            || file_access::fs::write(&path, &bytes).is_err()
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
        assert_eq!(file_access::fs::read(&saved[0]).unwrap(), b"%PDF-");
        let prompt = with_attached_files("Summarize".into(), &saved);
        assert!(prompt.starts_with("Summarize\n\n(I attached these files."));
        assert!(prompt.contains("report.pdf"));
        assert_eq!(with_attached_files("/compact".into(), &saved), "/compact");
        assert_eq!(with_attached_files("Hi".into(), &[]), "Hi");
        let _ = file_access::fs::remove_dir_all(attached_files_dir(&run));
    }

    #[test]
    fn a_fresh_session_is_given_the_earlier_turns() {
        let history = json!([
            { "prompt": "Name a fruit", "reply": "Mango", "created_at": "" },
            { "prompt": "  ", "reply": "skipped", "created_at": "" },
            { "prompt": "Another", "created_at": "" },
        ]);
        let seeded = with_history("And now?".into(), &history);
        assert!(seeded.starts_with("(This chat continues an earlier conversation."));
        assert!(seeded.contains("Me: Name a fruit\n\nYou: Mango\n\nMe: Another"));
        assert!(!seeded.contains("skipped"));
        assert!(seeded.ends_with("---\n\nAnd now?"));
        assert_eq!(with_history("Hi".into(), &json!([])), "Hi");
        assert_eq!(with_history("Hi".into(), &Value::Null), "Hi");
    }

    #[test]
    fn earlier_replies_lose_the_cursor_companions_tags() {
        let history = json!([
            { "prompt": "Rock", "reply": "I pick paper. [POINT:none] [GUIDE:1/2]", "created_at": "" },
        ]);
        let seeded = with_history("Again".into(), &history);
        assert!(seeded.contains("You: I pick paper."));
        assert!(!seeded.contains("[POINT"));
        assert!(!seeded.contains("[GUIDE"));
    }

    #[test]
    fn a_long_history_keeps_its_newest_turns() {
        let old = "x".repeat(HISTORY_SEED_LIMIT);
        let history = json!([
            { "prompt": old, "created_at": "" },
            { "prompt": "Newest", "created_at": "" },
        ]);
        let seeded = with_history("Go".into(), &history);
        assert!(seeded.contains("Me: Newest"));
        assert!(!seeded.contains(&old));
    }
}
