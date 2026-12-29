//! The files tools as the app runs them: for a place outside a chat's folders, which the person is
//! asked about first, and for what only the app has (Finder, tags, and what agents changed). What
//! the others do is in `misty_core::files::agent_files`, the same as in the folders a run works in.
use misty_core::files::{
    agent_files::{self, text, Want},
    disk::fs_disk,
    Access,
};
use serde_json::{json, Value};
use tauri::AppHandle;

use super::admit;
use crate::files::failed;

#[path = "agent_tools_changes.rs"]
mod changes;
#[path = "agent_tools_history.rs"]
mod history;

const DELETE: &str = "files.delete";

/// The longest answer that gets back to the agent.
const MOST_ANSWER: usize = 1_800_000;

#[derive(Debug)]
pub(crate) struct Refused {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

pub(crate) async fn call(
    app: &AppHandle,
    agent_id: &str,
    chat_id: &str,
    run_id: &str,
    name: &str,
    input: Value,
) -> Result<Value, Refused> {
    if name == DELETE {
        return Err(Refused {
            code: "delete_off",
            message: "Agents never permanently delete files. Move it to the trash with files.trash instead. \
Nothing was deleted."
                .to_owned(),
        });
    }
    let caller = crate::files::agent_authorize::AgentCaller {
        kept: crate::files::agent_authorize::Kept::App(app.clone()),
        agent: agent_id.to_owned(),
        chat: chat_id.to_owned(),
        run: run_id.to_owned(),
        op: name.to_owned(),
    };
    let refused = |message: String| Refused {
        code: "files_failed",
        message,
    };
    crate::files::agent_ask::ready(&caller, name, &input)
        .await
        .map_err(refused)?;
    let name = name.to_owned();
    let app = app.clone();
    tokio::task::spawn_blocking(move || {
        let again = caller.clone();
        let done = crate::files::agent_authorize::within(caller, || run(&app, &name, &input))?;
        if only_reads(&name) {
            crate::files::agent_ask::still_allowed(&again, &name, &input)?;
        }
        Ok(done)
    })
    .await
    .map_err(|error| refused(error.to_string()))?
    .map_err(refused)
}

fn only_reads(name: &str) -> bool {
    matches!(
        name,
        "files.list"
            | "files.search"
            | "files.info"
            | "files.stat"
            | "files.read"
            | "files.glob"
            | "files.grep"
            | "files.search_content"
            | "files.history"
    )
}

fn run(app: &AppHandle, name: &str, input: &Value) -> Result<Value, String> {
    match name {
        "files.history" => history::history(input),
        "files.restore" => history::restore(app, input),
        "files.reveal" => reveal(app, input),
        "files.tag" => changes::tag(input),
        "files.trash" => changes::trash(app, input),
        _ => on_disk(name, input),
    }
}

/// Runs a tool that works the same in the folders a run works in, once its call was let through.
pub(in crate::files) fn on_disk(name: &str, input: &Value) -> Result<Value, String> {
    let done = agent_files::run(name, input, &admit, true)?;
    if matches!(name, "files.write" | "files.edit") {
        history::note(&done)?;
    }
    if only_reads(name) && done.to_string().len() > MOST_ANSWER {
        return Err(
            "That is too much to hand over from outside this chat's folders at once. Copy it into \
them with files_copy, and read it there."
                .into(),
        );
    }
    Ok(done)
}

fn reveal(app: &AppHandle, input: &Value) -> Result<Value, String> {
    use tauri_plugin_opener::OpenerExt;
    let path = admit(&Want::one(text(input, "path")?, Access::Read))?;
    fs_disk::symlink_metadata(&path).map_err(|error| failed(&path, error))?;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|error| failed(&path, error))?;
    Ok(json!({ "shown": path.display().to_string() }))
}

#[cfg(test)]
mod tests {
    use misty_core::files::agent_files::path_list;

    use super::*;

    #[test]
    fn the_app_s_own_file_tools_read_what_their_schema_asks_for() {
        use misty_agents::tools::DesktopAction as Act;
        let mut seen = 0;
        for spec in misty_agents::tools::catalog()
            .iter()
            .filter(|spec| spec.domain == "files")
        {
            let Some(action) = spec.id.as_desktop_action() else {
                continue;
            };
            let name = spec.full_name();
            let schema = misty_agents::tools::input_schema(spec);
            let fields = schema["properties"].as_object().unwrap();
            let whole: Value = fields
                .iter()
                .map(|(field, about)| {
                    let value = match about["type"].as_str().unwrap() {
                        "string" => json!("/tmp/one"),
                        "integer" => json!(2),
                        "array" if about["items"]["type"] == "string" => json!(["/tmp/one"]),
                        other => panic!("{name}.{field} is a {other}, which nothing here reads"),
                    };
                    (field.clone(), value)
                })
                .collect::<serde_json::Map<_, _>>()
                .into();
            let read = |input: &Value| -> Result<Vec<&str>, String> {
                Ok(match action {
                    Act::FilesReveal | Act::FilesHistory => {
                        text(input, "path")?;
                        vec!["path"]
                    }
                    Act::FilesRestore => {
                        text(input, "path")?;
                        assert_eq!(history::earlier(input), Ok(history::Earlier::Version(2)));
                        let mut replaced = input.clone();
                        replaced["version"] = Value::Null;
                        assert_eq!(
                            history::earlier(&replaced),
                            Ok(history::Earlier::Replaced("/tmp/one"))
                        );
                        vec!["path", "replaced", "version"]
                    }
                    Act::FilesTag => {
                        path_list(input, "paths")?;
                        changes::tags_of(input)?;
                        vec!["paths", "tags"]
                    }
                    other => panic!("{other:?} is a files tool nothing here reads"),
                })
            };
            let mut used = read(&whole).unwrap_or_else(|why| panic!("{name}: {why}"));
            used.sort_unstable();
            let mut told: Vec<&str> = fields.keys().map(String::as_str).collect();
            told.sort_unstable();
            assert_eq!(used, told, "{name}");
            for field in spec.required_fields {
                let mut without = whole.clone();
                without.as_object_mut().unwrap().remove(*field);
                assert!(read(&without).is_err(), "{name} runs without {field}");
            }
            seen += 1;
        }
        assert_eq!(seen, 4);
        assert!(history::earlier(&json!({ "path": "/tmp/one" })).is_err());
    }

    #[test]
    fn the_tools_never_delete_outright() {
        for source in [
            include_str!("agent_tools.rs"),
            include_str!("agent_tools_changes.rs"),
            include_str!("agent_tools_history.rs"),
            include_str!("agent_trash.rs"),
        ] {
            assert!(!source.contains(&["trash", "::delete("].concat()));
        }
        assert!(include_str!("agent_tools_changes.rs").contains("move_to_trash_for_agent("));
    }
}

#[cfg(all(test, unix))]
#[path = "agent_tools_tests.rs"]
mod run_tests;
