//! An edit's file and texts under the names a row reads, with the lines it really changes.

use serde_json::{json, Value};

use crate::engine::providers::acp::calls::Call;
use crate::engine::providers::acp::dialect::text;

const OLD: [&str; 3] = ["TargetContent", "target_content", "Target"];
const NEW: [&str; 5] = [
    "ReplacementContent",
    "replacement_content",
    "Replacement",
    "CodeContent",
    "Content",
];
const MANY: [&str; 3] = ["ReplacementChunks", "replacement_chunks", "Edits"];
const LONGEST_FILE: u64 = 1024 * 1024;

fn part<'a>(from: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .find_map(|key| from[*key].as_str())
        .unwrap_or("")
}

fn pieces(input: &Value) -> Vec<&Value> {
    match MANY.iter().find_map(|key| input[*key].as_array()) {
        Some(pieces) => pieces.iter().collect(),
        None => vec![input],
    }
}

fn path(input: &Value) -> Option<&str> {
    ["TargetFile", "target_file", "AbsolutePath", "Path", "File"]
        .iter()
        .find_map(|key| text(input, key))
}

/// The line a text begins at, if it stands in the file only once within the lines the agent named.
fn place(file: &str, piece: &Value) -> Option<usize> {
    let old = part(piece, &OLD);
    let wanted: Vec<&str> = old.lines().collect();
    if wanted.is_empty() {
        return None;
    }
    let lines: Vec<&str> = file.lines().collect();
    let line = |keys: [&str; 2]| {
        let told = keys.iter().find_map(|key| piece[*key].as_u64())?;
        usize::try_from(told).ok().filter(|line| *line > 0)
    };
    let first = line(["StartLine", "start_line"]).unwrap_or(1) - 1;
    let last = line(["EndLine", "end_line"])
        .unwrap_or(lines.len())
        .min(lines.len());
    let within = lines.get(first..last)?;
    let mut found = within
        .windows(wanted.len())
        .enumerate()
        .filter(|(_, here)| *here == wanted.as_slice())
        .map(|(at, _)| first + at + 1);
    let only = found.next()?;
    found.next().is_none().then_some(only)
}

/// Where each text of an edit stands in its file, which has to be looked up before the edit is made.
pub fn places(input: &Value) -> Option<Vec<usize>> {
    let path = std::path::Path::new(path(input)?);
    if !path.is_absolute() {
        return None;
    }
    let file = small_file(path)?;
    let mut places = Vec::new();
    for piece in pieces(input) {
        places.push(place(&file, piece)?);
    }
    Some(places)
}

#[allow(
    clippy::disallowed_methods,
    reason = "only looks up which line an edit of the agent's own is about, and shows nothing else of the file"
)]
fn small_file(path: &std::path::Path) -> Option<String> {
    let about = std::fs::symlink_metadata(path).ok()?;
    (about.is_file() && about.len() <= LONGEST_FILE)
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
}

/// The change as a patch, without the lines that stay the same at both ends.
fn patch(pieces: &[&Value], places: &[usize]) -> Option<String> {
    if places.len() != pieces.len() {
        return None;
    }
    let mut order: Vec<(usize, &Value)> =
        places.iter().copied().zip(pieces.iter().copied()).collect();
    order.sort_by_key(|(at, _)| *at);
    let (mut out, mut added, mut removed) = (String::new(), 0, 0);
    for (at, piece) in order {
        let old: Vec<&str> = part(piece, &OLD).lines().collect();
        let new: Vec<&str> = part(piece, &NEW).lines().collect();
        let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
        let head = same.saturating_sub(3);
        let (old, new) = (&old[head..], &new[head..]);
        let same = same - head;
        let from = at + head;
        // An empty side is counted from the line before it.
        let to = (from + added).saturating_sub(removed + usize::from(new.is_empty()));
        out.push_str(&format!(
            "@@ -{from},{} +{to},{} @@\n",
            old.len(),
            new.len()
        ));
        let mut put = |mark: char, lines: &[&str]| {
            for line in lines {
                out.push(mark);
                out.push_str(line);
                out.push('\n');
            }
        };
        put(' ', &old[..same]);
        put('-', &old[same..]);
        put('+', &new[same..]);
        added += new.len();
        removed += old.len();
    }
    out.pop();
    Some(out)
}

/// What the row of an edit is made from.
pub fn row(call: &Call) -> Option<Value> {
    let input = call.input();
    let path = path(input)?;
    let pieces = pieces(input);
    let whole = |keys: &[&str]| {
        pieces
            .iter()
            .map(|piece| part(piece, keys))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (old, new) = (whole(&OLD), whole(&NEW));
    if old.is_empty() && new.is_empty() {
        return None;
    }
    let mut row = json!({ "path": path, "old_string": old, "new_string": new });
    let places: Vec<usize> = call.get("_meta")["misty"]["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| usize::try_from(line.as_u64()?).ok())
        .collect();
    if let Some(patch) = patch(&pieces, &places) {
        row["patch"] = json!(patch);
    }
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_is_shown_at_the_line_it_changes() {
        let file = "one\ntwo\nthree\ntwo\n";
        let piece = json!({ "TargetContent": "two", "ReplacementContent": "2\n2" });
        assert_eq!(place(file, &piece), None);
        let piece = json!({
            "TargetContent": "two", "ReplacementContent": "2\n2", "StartLine": 3, "EndLine": 4,
        });
        assert_eq!(place(file, &piece), Some(4));
        assert_eq!(
            patch(&[&piece], &[4]).as_deref(),
            Some("@@ -4,1 +4,2 @@\n-two\n+2\n+2")
        );
        assert_eq!(patch(&[&piece], &[]), None);
    }

    #[test]
    fn several_changes_keep_their_order_in_the_file() {
        let late = json!({ "Target": "d", "Replacement": "D" });
        let early = json!({ "Target": "a", "Replacement": "" });
        assert_eq!(
            patch(&[&late, &early], &[9, 2]).as_deref(),
            Some("@@ -2,1 +1,0 @@\n-a\n@@ -9,1 +8,1 @@\n-d\n+D")
        );
    }
}
