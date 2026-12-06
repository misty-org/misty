use serde_json::json;

use super::*;

struct Ring(ProjectKey);

impl KeyRing for Ring {
    fn key(&self, epoch: u64) -> Option<ProjectKey> {
        (epoch == self.0.epoch).then(|| self.0.clone())
    }
}

fn chat() -> Vec<Value> {
    vec![
        json!({ "id": "m1", "role": "user", "mode": "ask", "content": "Why does login fail?", "createdAt": "2026-12-06T10:00:00Z", "state": "completed" }),
        json!({
            "id": "m2",
            "role": "assistant",
            "mode": "ask",
            "content": "The session cookie expired too early.",
            "createdAt": "2026-12-06T10:01:00Z",
            "state": "completed",
            "reasoning": "PRIVATE THINKING",
            "progress": [
                { "type": "note", "text": "AGENT NOTE WITH OUTPUT" },
                {
                    "type": "tool",
                    "id": "t1",
                    "name": "Bash",
                    "state": "completed",
                    "args": { "command": "cat .env && echo TOOL ARGUMENT" },
                    "result": "DATABASE_URL=postgres://secret TOOL OUTPUT",
                },
                {
                    "type": "tool",
                    "id": "t2",
                    "name": "Read",
                    "state": "completed",
                    "path": "/Users/ana/web/src/auth/session.ts",
                    "result": "export const FILE CONTENTS = 1;",
                },
                {
                    "type": "tool",
                    "id": "t3",
                    "name": "mcp__misty__memory_write",
                    "state": "failed",
                    "error": "RAW ERROR TEXT",
                },
            ],
            "attachments": [{ "name": "ATTACHED.png" }],
        }),
        json!({ "id": "m3", "role": "user", "mode": "ask", "content": "MISTY BUILT PROMPT", "createdAt": "2026-12-06T10:02:00Z", "state": "completed", "source": "goal_continuation" }),
        json!({ "id": "m4", "role": "assistant", "mode": "ask", "content": "HALF WRITTEN", "createdAt": "2026-12-06T10:03:00Z", "state": "streaming" }),
        json!({ "id": "m5", "role": "user", "mode": "ask", "content": "Here is my key sk-ant-abcdefghijklmnopqrstuvwxyz0123", "createdAt": "2026-12-06T10:04:00Z" }),
    ]
}

#[test]
fn a_snapshot_keeps_what_was_written_and_one_line_per_step_only() {
    let messages = snapshot_messages(&chat());
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[0], SnapshotMessage { role: "person".into(), text: "Why does login fail?".into(), at: "2026-12-06T10:00:00Z".into(), steps: vec![] });
    assert_eq!(messages[1].role, "agent");
    assert_eq!(messages[1].text, "The session cookie expired too early.");
    assert_eq!(messages[1].steps, vec!["Ran a command", "Read session.ts", "Wrote memory (failed)"]);
    assert_eq!(messages[2].role, "person");
    assert!(!messages[2].text.contains("sk-ant-"));
    assert!(messages[2].text.contains(HIDDEN));
    let everything = serde_json::to_string(&messages).unwrap();
    for leaked in [
        "TOOL OUTPUT",
        "TOOL ARGUMENT",
        "postgres://",
        "FILE CONTENTS",
        "RAW ERROR",
        "PRIVATE THINKING",
        "AGENT NOTE",
        "ATTACHED",
        "MISTY BUILT PROMPT",
        "HALF WRITTEN",
        "/Users/ana",
        "auth/",
    ] {
        assert!(!everything.contains(leaked), "{leaked} reached the snapshot");
    }
}

#[test]
fn secrets_are_hidden_in_what_was_written() {
    let github = ["ghp", "_abcdefghijklmnopqrstuvwxyz0123456789"].concat();
    let aws = ["AKIA", "ABCDEFGHIJKLMNOP"].concat();
    let text = without_secrets(&format!(
        "token: {github} and {aws}\npassword = hunter22hunter\n-----BEGIN RSA PRIVATE KEY-----\nMIIabc\n-----END RSA PRIVATE KEY-----\nplain words stay"
    ));
    assert!(!text.contains("ghp_"));
    assert!(!text.contains("AKIA"));
    assert!(!text.contains("hunter22"));
    assert!(!text.contains("MIIabc"));
    assert!(text.contains("plain words stay"));
}

#[test]
fn a_snapshot_opens_only_in_its_project_under_its_own_id() {
    let key = ProjectKey::new(3, [4; 32]);
    let ring = Ring(key.clone());
    let id = new_snapshot_id();
    let head = SnapshotHead {
        title: "Fix login".into(),
        agent_id: "a1".into(),
        agent_name: "Juno".into(),
        branch: "ana/login".into(),
        shared_by: "ana".into(),
        messages: 1,
    };
    let body = SnapshotBody { messages: vec![SnapshotMessage { role: "agent".into(), text: "Done.".into(), at: String::new(), steps: vec!["Edited a file".into()] }] };
    let (sealed_head, sealed_body) = seal_snapshot(&key, "p1", &id, &head, &body).unwrap();
    assert_eq!(&sealed_head[..4], SNAPSHOT_MAGIC);
    assert_eq!(u64::from_be_bytes(sealed_body[4..12].try_into().unwrap()), 3);
    assert_eq!(open_head(&ring, "p1", &id, &sealed_head), Some(head));
    assert_eq!(open_body(&ring, "p1", &id, &sealed_body), Some(body));
    assert!(open_head(&ring, "p2", &id, &sealed_head).is_none());
    assert!(open_body(&ring, "p1", &new_snapshot_id(), &sealed_body).is_none());
    assert!(open_head(&ring, "p1", &id, &sealed_body).is_none());
    assert!(open_body(&ring, "p1", &id, &sealed_head).is_none());
    assert!(!String::from_utf8_lossy(&sealed_body).contains("Done."));
    assert!(seal_snapshot(&key, "p1", "not-an-id", &SnapshotHead { messages: 0, ..open_head(&ring, "p1", &id, &sealed_head).unwrap() }, &SnapshotBody { messages: vec![] }).is_err());
}
