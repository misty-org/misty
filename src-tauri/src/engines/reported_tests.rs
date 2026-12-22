use super::*;
use serde_json::json;

#[test]
fn claude_init_keeps_commands_apart_from_skills() {
    claude_init(
        "test-claude",
        &json!({
            "slash_commands": ["compact", "context", "review", "pdf", "bad name", ""],
            "skills": ["pdf"],
        }),
    );
    let report = report_of("test-claude");
    let commands: Vec<_> = report
        .commands
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(commands, ["compact", "context", "review"]);
    assert_eq!(report.skills.unwrap()[0].name, "pdf");
    forget("test-claude");
}

