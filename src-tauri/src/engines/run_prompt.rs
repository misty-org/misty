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

pub(super) fn work_note(project_name: &str, in_project: bool) -> String {
    let mut note = String::from(
        "# Where you work\nThis folder is your own working folder for this chat, kept by Misty on this \
computer. Put what you make for the person (documents, pictures, video, audio, designs, data, reports, a \
script they asked for) in outputs/ at the top of your folder, and do any other work anywhere else in your \
folder. The person sees what is in outputs/. A folder the person gives you is theirs: what you write there \
is their own files, never an output and never shared.",
    );
    if in_project {
        let name = project_name.trim();
        let named = if name.is_empty() || name.chars().any(char::is_control) {
            "your Project".to_owned()
        } else {
            format!("the Project {name}")
        };
        note.push_str(&format!(
            "\n\nNothing you make is shared with anyone unless you upload it to {named}'s artifacts with \
artifacts_save, which you do only when the person asks or the Space's memory says to (read it with \
memory_read and scope \"space\"). \
Uploading the same output again makes a new version of its artifact. Never overwrite a newer version of an \
artifact: when an upload is refused because the artifact changed since you took it in, take in the newer \
version first with artifacts_open, make your changes on it, then upload again."
        ));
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
        if saved.contains(&path) {
            path = dir.join(format!("{}-{name}", index + 1));
        }
        if ::files::fs::create_dir_all(&dir).is_err()
            || ::files::fs::write(&path, &bytes).is_err()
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
        let note = work_note("Website", true);
        assert!(note.starts_with("# Where you work\n"));
        assert!(note.contains("outputs/"));
        assert!(note.contains("the Project Website's artifacts"));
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
        assert!(work_note("", true).contains("your Project's artifacts"));
        let alone = work_note("Website", false);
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
