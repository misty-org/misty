//! Reads what the background program wrote down about a run, so a turn that ended while no window was open can still be
//! shown. The program keeps it in its session folder, under `runs`.

use std::path::{Path, PathBuf};

use misty_core::files::fs;
use serde_json::Value;

const OUTPUTS: &str = "outputs.ndjson";

/// A run's ID is part of a path here, so it is never more than one plain name.
fn plain(run_id: &str) -> bool {
    !run_id.is_empty()
        && run_id.len() <= 128
        && !run_id.starts_with('.')
        && run_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}

fn took(folder: &Path, run_id: &str) -> bool {
    fs::read(folder.join("meta.json"))
        .ok()
        .and_then(|raw| serde_json::from_slice::<Value>(&raw).ok())
        .and_then(|meta| {
            let taken = meta["invocations"].as_array()?;
            Some(taken.iter().any(|run| run.as_str() == Some(run_id)))
        })
        .unwrap_or(false)
}

fn folder_of(runs: &Path, run_id: &str) -> Option<PathBuf> {
    if !plain(run_id) {
        return None;
    }
    let own = runs.join(run_id.replace(':', "_"));
    if fs::is_file(own.join(OUTPUTS)) {
        return Some(own);
    }
    // A running agent takes later turns too, and those are written down with its first one.
    fs::read_dir(runs)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .find(|folder| took(folder, run_id))
}

fn outputs_in(runs: &Path, run_id: &str) -> Vec<String> {
    let Some(text) =
        folder_of(runs, run_id).and_then(|folder| fs::read_to_string(folder.join(OUTPUTS)).ok())
    else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| Some(line.split_once('\t')?.1.to_owned()))
        .collect()
}

/// Everything an agent's process said, as JSON of `EngineOutput`, for the process that ran this turn.
pub(crate) async fn outputs_of(run_id: &str) -> Vec<String> {
    let Ok(paths) = super::current_paths() else {
        return Vec::new();
    };
    let run_id = run_id.to_owned();
    tokio::task::spawn_blocking(move || outputs_in(&paths.dir.join("runs"), &run_id))
        .await
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_is_found_in_its_own_folder_or_with_the_first_turn_of_its_agent() {
        let home = tempfile::tempdir().unwrap();
        let first = home.path().join("wake_1");
        fs::create_dir_all(&first).unwrap();
        fs::write(first.join(OUTPUTS), "1\t{\"a\":1}\n2\t{\"b\":2}\nbroken\n").unwrap();
        fs::write(
            first.join("meta.json"),
            r#"{"run_id":"wake:1","invocations":["wake:2"]}"#,
        )
        .unwrap();
        assert_eq!(
            outputs_in(home.path(), "wake:1"),
            [r#"{"a":1}"#, r#"{"b":2}"#]
        );
        assert_eq!(outputs_in(home.path(), "wake:2").len(), 2);
        assert!(outputs_in(home.path(), "wake:3").is_empty());
    }

    #[test]
    fn a_run_s_id_never_leaves_the_folder() {
        let home = tempfile::tempdir().unwrap();
        let runs = home.path().join("runs");
        fs::create_dir_all(&runs).unwrap();
        fs::write(home.path().join(OUTPUTS), "1\t{}\n").unwrap();
        for id in ["..", "../runs/..", "", "a/b"] {
            assert!(outputs_in(&runs, id).is_empty(), "{id}");
        }
    }
}
