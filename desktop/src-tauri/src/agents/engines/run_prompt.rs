pub(crate) use misty_agents::starts::run_prompt::*;
use std::path::PathBuf;

use misty_agents::engine::attached_files::file_name;
use serde_json::Value;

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

/// Deletes the files of all runs but these.
pub(super) fn sweep_attached_files(keep: &[String]) {
    let keep: Vec<PathBuf> = keep.iter().map(|run| attached_files_dir(run)).collect();
    let all = crate::engines::support::paths::app_home().join("attached-files");
    let Ok(entries) = misty_core::files::fs::read_dir(all) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if !keep.contains(&path) {
            let _ = misty_core::files::fs::remove_dir_all(path);
        }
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
        let name = file_name(attachment["name"].as_str().unwrap_or(""), mime, index);
        let mut path = dir.join(&name);
        let mut suffix = index + 1;
        while saved
            .iter()
            .any(|used: &PathBuf| used.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
        {
            path = dir.join(format!("{suffix}-{name}"));
            suffix += 1;
        }
        if misty_core::files::fs::create_dir_all(&dir).is_err()
            || misty_core::files::fs::write(&path, &bytes).is_err()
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

#[cfg(test)]
mod tests {
    use super::*;
    use misty_agents::engine::attached_files::with_attached_files;
    use misty_agents::engine::history_seed::DEFAULT_HISTORY_SEED_CHARS;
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
        assert_eq!(misty_core::files::fs::read(&saved[0]).unwrap(), b"%PDF-");
        let prompt = with_attached_files("Summarize".into(), &saved);
        assert!(prompt.starts_with("Summarize\n\n(I attached these files."));
        assert!(prompt.contains("report.pdf"));
        assert_eq!(with_attached_files("/compact".into(), &saved), "/compact");
        assert_eq!(with_attached_files("Hi".into(), &[]), "Hi");
        let _ = misty_core::files::fs::remove_dir_all(attached_files_dir(&run));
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

    #[test]
    fn a_long_chat_goes_on_elsewhere_for_little() {
        let history: Vec<Value> = (0..300)
            .map(|at| json!({ "prompt": format!("Question {at} {}", "word ".repeat(400)), "reply": "answer ".repeat(900) }))
            .collect();
        let seeded = history_note(&Value::Array(history)).unwrap();
        assert!(seeded.chars().count() <= DEFAULT_HISTORY_SEED_CHARS);
        assert!(seeded.contains("in short:\n- Question"));
        assert!(seeded.contains("The person: Question 299"));
    }

    #[test]
    fn the_work_note_states_mistys_own_rules() {
        let linked = work_note(true);
        assert!(linked.contains("separate thread folder"));
        assert!(!linked.contains("outputs/ at the top of your folder"));
        let note = work_note(false);
        assert!(note.starts_with("# Where you work\n"));
        assert!(note.contains("outputs/"));
        assert!(note.contains("a Space's Library"));
        assert!(note.contains("library_save"));
        assert!(!note.contains("artifacts_save"));
        assert!(!note.contains("artifacts_open"));
        assert!(!note.contains("connected app"));
        assert!(!note.contains("How we work"));
        assert!(!note.contains("Project's memory"));
        assert!(note.contains("Never overwrite a newer version"));
        assert!(note.contains("gives you is theirs"));
        assert!(note.contains("owner's own notes and instructions take precedence"));
        assert!(!note.contains("then the Space's memory, then the person's notes"));
        assert!(!note.contains("branch"));
        assert!(!note.contains("commit"));
    }

    #[test]
    fn every_tool_the_notes_name_is_one_misty_has() {
        let has: Vec<String> = misty_agents::tools::catalog()
            .iter()
            .map(|spec| format!("{}_{}", spec.domain, spec.action))
            .collect();
        let text = instructions(&json!({}), false).unwrap();
        let named: Vec<&str> = text
            .split(|c: char| !(c.is_ascii_lowercase() || c == '_'))
            .filter(|word| word.contains('_'))
            .collect();
        assert!(named.contains(&"browser_open") && named.contains(&"library_save"));
        for tool in named {
            assert!(has.iter().any(|name| name == tool), "{tool} doesn't exist");
        }
    }

    #[test]
    fn an_agent_s_instructions_say_who_it_is_first_and_leave_the_chat_out() {
        let body = json!({
            "agent": { "name": "Juno", "instructions": "Be short." },
            "history_turns": [{ "prompt": "Name a fruit", "reply": "Mango" }],
        });
        let text = instructions(&body, true).unwrap();
        assert!(text.starts_with("# Who you are\nIn this chat you are Juno"));
        assert!(text.contains("# Your instructions\nBe short."));
        assert!(text.contains("linked working folder"));
        assert!(text.contains("# Misty's browser"));
        assert!(!text.contains("Mango"));
    }

    #[test]
    fn the_system_text_drops_empty_notes() {
        assert_eq!(system_text([None, Some("  ".into())]), None);
        assert_eq!(agent_note(&json!({ "name": " " })), None);
        assert!(!agent_note(&json!({ "name": "Juno" }))
            .unwrap()
            .contains("# Your instructions"));
    }
}
