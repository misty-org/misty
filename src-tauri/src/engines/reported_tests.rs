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

#[test]
fn acp_commands_carry_their_description_and_hint() {
    acp_update(
        "test-acp",
        &json!({"update": {
            "sessionUpdate": "available_commands_update",
            "availableCommands": [
                {"name": "init", "description": "Analyze the project\nand write a file"},
                {"name": "/memory", "description": "Manage memory", "input": {"hint": "show | add"}},
            ],
            "_meta": {"availableSkills": ["review-pr"]},
        }}),
    );
    let report = report_of("test-acp");
    let commands = report.commands.unwrap();
    assert_eq!(
        commands[0].description,
        "Analyze the project and write a file"
    );
    assert_eq!(commands[1].name, "memory");
    assert_eq!(commands[1].argument_hint.as_deref(), Some("show | add"));
    assert_eq!(report.skills.unwrap()[0].name, "review-pr");
    acp_update(
        "test-acp",
        &json!({"update": {"sessionUpdate": "agent_message_chunk"}}),
    );
    assert_eq!(report_of("test-acp").commands.unwrap().len(), 2);
    forget("test-acp");
}

#[test]
fn a_long_list_of_choices_keeps_whole_choices() {
    let subcommands: Vec<String> = (0..40).map(|n| format!("choice{n}")).collect();
    acp_update(
        "test-long",
        &json!({"update": {
            "sessionUpdate": "available_commands_update",
            "availableCommands": [
                {"name": "many", "_meta": {"subcommands": subcommands}},
                {"name": "two", "description": "Two"},
            ],
        }}),
    );
    let commands = report_of("test-long").commands.unwrap();
    let hint = commands[0].argument_hint.clone().unwrap();
    assert!(hint.chars().count() <= MOST_CHOICES, "{hint}");
    assert!(hint
        .split(" | ")
        .all(|choice| subcommands.contains(&choice.to_string())));
    forget("test-long");
}
