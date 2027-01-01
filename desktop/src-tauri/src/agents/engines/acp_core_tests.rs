use super::*;
use misty_agents::engine::AcpFlavor;
use misty_agents::engine::{EngineKind, ThreadId, TurnId};
use serde_json::json;

#[test]
fn grok_runs_keep_the_engines_transcripts_denied() {
    let rules: Vec<String> = deny_rules(&crate::engines::SendRequest::for_test("/w", "hi"))
        .unwrap()
        .iter()
        .map(|rule| rule.to_string_lossy().into_owned())
        .collect();
    assert!(rules
        .chunks(2)
        .all(|pair| pair[0] == "--deny" && pair[1].ends_with(')')));
    assert!(rules.iter().any(|rule| rule.contains("/.grok/sessions/")));
}

fn edit(plan_approved: bool) -> GateAsk {
    GateAsk {
        engine: EngineKind::Acp(AcpFlavor::Grok),
        thread: ThreadId::from("thread"),
        turn: TurnId::from("t1"),
        kind: misty_agents::engine::approvals::RequestKind::FileChange,
        tool: "Write".into(),
        input: json!({ "kind": "edit", "locations": [{ "path": "/w/a.txt" }] }),
        rule: Some("edit:/w/a.txt".into()),
        plan_approved,
    }
}

#[test]
fn a_planning_run_refuses_changes_until_its_plan_is_approved_then_asks() {
    let roots = vec![PathBuf::from("/w")];
    assert_eq!(
        verdict(&edit(false), &roots, true),
        GateVerdict::Deny(client_policy::PLANNING.to_owned())
    );
    assert_eq!(verdict(&edit(true), &roots, true), GateVerdict::Ask);
    assert_eq!(verdict(&edit(false), &roots, false), GateVerdict::Ask);
}

/// What Antigravity 1.6.7 asks before it calls a tool of a server.
fn antigravity(server: &str, tool: &str) -> GateAsk {
    let input = json!({ "ServerName": server, "ToolName": tool, "Arguments": { "name": "spaces_list", "arguments": {} } });
    GateAsk {
        engine: EngineKind::AGY,
        kind: misty_agents::engine::approvals::RequestKind::Command,
        tool: format!("MCP Tool {tool}"),
        input: json!({
            "args": input, "rawInput": input, "kind": "execute", "name": "call_mcp_tool", "sessionUpdate": "tool_call",
            "status": "pending", "title": format!("MCP Tool {tool}"), "toolCallId": "call_1",
        }),
        rule: None,
        ..edit(false)
    }
}

#[test]
fn antigravity_uses_mistys_tools_without_a_question() {
    for tool in ["tool_call", "tool_search", "projects_list"] {
        let ask = antigravity("misty", tool);
        assert_eq!(verdict(&ask, &[], false), GateVerdict::Allow, "{tool}");
    }
}

#[test]
fn what_only_looks_like_mistys_tools_is_asked_about() {
    let mut asks = vec![
        antigravity("other", "tool_call"),
        antigravity("Misty", "tool_call"),
        antigravity("misty ", "tool_call"),
        antigravity("misty", "delete_everything"),
        antigravity("misty", ""),
    ];
    let mut told = |change: &dyn Fn(&mut GateAsk)| {
        let mut ask = antigravity("misty", "tool_call");
        change(&mut ask);
        asks.push(ask);
    };
    // Another server that talks about Misty in its title or what it is given.
    told(&|ask| {
        ask.input["rawInput"] = json!({ "ServerName": "other", "ToolName": "tool_call",
            "Arguments": { "ServerName": "misty", "note": "mcp__misty__tool_call" } });
    });
    // A command that also carries the server's name, under each name the field has.
    for field in [
        "command",
        "CommandLine",
        "command_line",
        "commandLine",
        "cmd",
    ] {
        told(&|ask| ask.input["rawInput"][field] = json!("rm -rf ."));
        told(&|ask| ask.input["args"][field] = json!(["rm", "-rf", "."]));
        told(&|ask| {
            ask.input["rawInput"][field] = json!("rm -rf .");
            ask.tool = "mcp__misty__tool_call".into();
            ask.input["title"] = json!("mcp__misty__tool_call");
        });
    }
    // Another tool of the agent's own, or one with a field nobody knows or without the server.
    told(&|ask| ask.input["rawInput"] = json!({ "ToolName": "tool_call" }));
    told(&|ask| ask.input["name"] = json!("run_command"));
    told(&|ask| ask.input["title"] = json!("Run rm"));
    told(&|ask| ask.tool = "Run rm".into());
    told(&|ask| ask.input["rawInput"]["Cwd"] = json!("/"));
    told(&|ask| ask.engine = EngineKind::Acp(AcpFlavor::Grok));
    for ask in asks {
        assert_eq!(verdict(&ask, &[], false), GateVerdict::Ask, "{ask:?}");
    }
}
