use serde_json::json;

use super::*;

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn a_hosted_run_and_its_child_are_both_hosted() {
    let parent = json!({ "hosted": true });
    assert!(RunLimits::of(&parent, None).hosted);
    assert!(RunLimits::of(&json!({}), Some(&parent)).hosted);
    assert!(!RunLimits::of(&json!({}), None).hosted);
}

#[test]
fn research_off_turns_the_web_off_only_for_hub_runs() {
    assert!(RunLimits::of(&json!({ "hub": { "skills": ["docs"] } }), None).web_off);
    assert!(!RunLimits::of(&json!({ "hub": { "skills": ["research"] } }), None).web_off);
    assert!(!RunLimits::of(&json!({}), None).web_off);
}

#[test]
fn a_hosted_run_loads_none_of_the_hosts_own_servers() {
    let limits = RunLimits {
        hosted: true,
        web_off: false,
    };
    assert_eq!(limits.claude_args(), names(&["--strict-mcp-config"]));
    let codex = limits.codex_args(&names(&["misty", "notes"])).unwrap();
    assert!(codex.contains(&"mcp_servers.notes.enabled=false".to_string()));
    assert!(codex.contains(&"features.plugins=false".to_string()));
    assert!(!codex.iter().any(|arg| arg.contains("mcp_servers.misty")));
    assert!(limits.codex_args(&names(&["has.dot"])).is_err());
    assert_eq!(
        limits.grok_args(&names(&["misty", "notes"])),
        names(&["--deny", "MCPTool(notes__*)"])
    );
    assert!(!limits.grok_env().is_empty());
    assert!(limits.antigravity_refusal(&names(&["notes"])).is_some());
    assert!(limits.antigravity_refusal(&names(&["misty"])).is_none());
}

#[test]
fn an_own_run_is_left_as_it_was() {
    let limits = RunLimits::default();
    assert!(limits.claude_args().is_empty());
    assert!(limits.codex_args(&names(&["notes"])).unwrap().is_empty());
    assert!(limits.grok_args(&names(&["notes"])).is_empty());
    assert!(limits.grok_env().is_empty());
    assert!(limits.antigravity_refusal(&names(&["notes"])).is_none());
}
