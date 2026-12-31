use std::io::Write;

use serde_json::json;

use super::*;

fn reader(root: &Path, folder: &Path, agent: &str) -> Reader {
    Reader {
        root: root.to_owned(),
        folder: folder.to_owned(),
        agent: agent.to_owned(),
        file: None,
        at: 0,
        skipping: false,
        seen: HashSet::new(),
    }
}

fn words(id: &str) -> String {
    json!({ "type": "assistant", "uuid": id, "message": {} }).to_string()
}

#[test]
fn whole_lines_are_read_once() {
    let home = tempfile::tempdir().unwrap();
    let folder = home.path().join("projects/p/s/subagents");
    std::fs::create_dir_all(&folder).unwrap();
    let mut file = File::create(folder.join("agent-a1.jsonl")).unwrap();
    let mut reader = reader(&home.path().join("projects"), &folder, "a1");

    let meta = json!({ "type": "user", "uuid": "m", "isMeta": true });
    write!(file, "{}\n{meta}\nnot json\n{{\"type\":", words("1")).unwrap();
    let (lines, more) = reader.next();
    assert_eq!((lines.len(), more), (1, false));

    // The rest of a half-written line comes with the next look.
    write!(file, "\"user\",\"uuid\":\"2\"}}\n{}\n", words("1")).unwrap();
    let (lines, _) = reader.next();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["uuid"], "2");

    // A line that is far too long is left out, and what follows isn't.
    let long = "x".repeat(MOST_AT_ONCE as usize + 10);
    write!(file, "{long}\n{}\n", words("3")).unwrap();
    assert!(reader.next().1);
    let (lines, _) = reader.next();
    assert_eq!(lines[0]["uuid"], "3");
}

#[test]
fn only_files_among_the_sessions_are_read() {
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("projects");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(home.path().join("agent-a1.jsonl"), words("1") + "\n").unwrap();
    assert!(open(&root, home.path(), "a1").is_none());
    assert!(open(&root, &root.join(".."), "a1").is_none());
    assert!(open(home.path(), home.path(), "../a1").is_none());
    assert!(open(home.path(), home.path(), "a1").is_some());
}
