use std::path::{Path, PathBuf};

use misty_core::files::{
    agent_files::{all_failed, failure, may_leave, path_list, text, Want},
    disk::WalkFor,
    Access,
};
use serde_json::{json, Value};
use tauri::AppHandle;

use super::admit;
use crate::files::{agent_trash::move_to_trash_for_agent, entry::FinderTag, failed, gated};

fn shown(path: &Path) -> String {
    path.display().to_string()
}

pub(super) fn trash(app: &AppHandle, input: &Value) -> Result<Value, String> {
    let path = to_trash(input)?;
    move_to_trash_for_agent(app, &path)?;
    Ok(json!({
        "trashed": shown(&path),
        "note": "It is in the Trash, where the person puts it back or deletes it.",
    }))
}

/// The item a call may put in the Trash.
pub(super) fn to_trash(input: &Value) -> Result<PathBuf, String> {
    let path = admit(&Want::all_of(text(input, "path")?, Access::Write))?;
    // The Trash takes a path, so the item is opened and looked at first.
    gated::parent_for(&path, Access::Write, WalkFor::Agent)
        .and_then(|(folder, name)| folder.metadata(&name))
        .map_err(|error| failed(&path, error))?;
    may_leave(&path, None)?;
    Ok(path)
}

pub(super) fn tags_of(input: &Value) -> Result<Vec<FinderTag>, String> {
    input["tags"]
        .as_array()
        .ok_or("Say which tags, as a list (an empty one clears them).")?
        .iter()
        .map(|tag| -> Result<FinderTag, String> {
            // A tag is its name. One with a color of its own comes as an object.
            let name = tag
                .as_str()
                .or_else(|| tag["name"].as_str())
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .ok_or("Each tag needs a name.")?;
            Ok(FinderTag {
                name: name.to_owned(),
                color: tag["color"].as_u64().unwrap_or(0).min(7) as u8,
            })
        })
        .collect()
}

pub(super) fn tag(input: &Value) -> Result<Value, String> {
    if !cfg!(target_os = "macos") {
        return Err("Tags are Finder's, so they work only on a Mac.".into());
    }
    let paths = path_list(input, "paths")?;
    let tags = tags_of(input)?;
    let (mut done, mut failures) = (Vec::new(), Vec::new());
    for asked in &paths {
        let tagged = admit(&Want::one(asked, Access::Write)).and_then(|path| {
            crate::files::tags::write_tags(&path, &tags)
                .map(|()| shown(&path))
                .map_err(|error| failed(&path, error))
        });
        match tagged {
            Ok(path) => done.push(json!(path)),
            Err(error) => failures.push(failure(asked, error)),
        }
    }
    all_failed(&done, &failures)?;
    Ok(json!({ "tagged": done, "tags": tags, "failed": failures }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_names_or_names_with_a_color() {
        let tags = |tags: Value| tags_of(&json!({ "tags": tags }));
        let named = tags(json!(["Work", { "name": " Later ", "color": 3 }])).unwrap();
        assert_eq!(
            named
                .iter()
                .map(|tag| (tag.name.as_str(), tag.color))
                .collect::<Vec<_>>(),
            [("Work", 0), ("Later", 3)]
        );
        assert!(tags(json!([])).unwrap().is_empty());
        for bad in [
            json!([" "]),
            json!([{ "color": 1 }]),
            json!([3]),
            json!("Work"),
            Value::Null,
        ] {
            assert!(tags(bad.clone()).is_err(), "{bad}");
        }
    }
}
