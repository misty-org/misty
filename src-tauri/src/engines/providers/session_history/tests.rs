



use super::*;
use serde_json::json;


fn parse(engine: &str, rows: &[serde_json::Value]) -> Option<Vec<String>> {
    let raw = rows
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    transcript::messages(engine, Path::new("/work/repo"), &raw).map(|ms| {
        ms.into_iter()
            .map(|m| format!("{} {}", m.role, m.text))
            .collect()
    })
}

#[test]
fn imports_only_the_exact_project_and_excludes_tools_and_hidden_context() {
    let user = json!({"type":"user","message":{"role":"user","content":"question"}});
    let reply = json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"reply"},{"type":"thinking","text":"private"}]}});
    let header = json!({"cwd":"/work/repo","sessionId":"one"});
    let hidden = json!({"type":"assistant","isSidechain":true,"message":{"content":"hidden"}});
    assert_eq!(
        parse(
            "claude",
            &[header.clone(), hidden, user.clone(), reply.clone()]
        )
        .unwrap(),
        ["user question", "assistant reply"]
    );
    assert!(parse("claude", &[user.clone()]).is_none());
    for changed in [
        json!({"cwd":"/work/repo/sub"}),
        json!({"payload":{"cwd":"/work/else"}}),
        json!({"sessionId":"other"}),
    ] {
        assert!(parse(
            "claude",
            &[header.clone(), user.clone(), changed, reply.clone()]
        )
        .is_none());
    }
}

#[test]
fn codex_events_do_not_duplicate_canonical_response_items() {
    let rows = [
        json!({"type":"session_meta","payload":{"id":"id","cwd":"/work/repo"}}),
        json!({"type":"event_msg","payload":{"type":"user_message","message":"question"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"question"}]}}),
        json!({"type":"response_item","payload":{"type":"message","role":"developer","content":"hidden"}}),
        json!({"type":"response_item","payload":{"type":"function_call_output","output":"hidden"}}),
        json!({"type":"event_msg","payload":{"type":"agent_message","message":"answer"}}),
    ];
    assert_eq!(
        parse("codex", &rows).unwrap(),
        ["user question", "assistant answer"]
    );
}

#[test]
fn pi_keeps_current_leaf_and_rejects_cycles() {
    let mut rows = vec![
        json!({"type":"session","cwd":"/work/repo","id":"one"}),
        json!({"type":"message","id":"a","parentId":null,"message":{"role":"user","content":"start"}}),
        json!({"type":"message","id":"b","parentId":"a","message":{"role":"assistant","content":"old"}}),
        json!({"type":"message","id":"c","parentId":"a","message":{"role":"assistant","content":"new"}}),
    ];
    assert_eq!(parse("pi", &rows).unwrap(), ["user start", "assistant new"]);
    rows.push(json!({"type":"branch","id":"d","parentId":"d"}));
    assert!(parse("pi", &rows).is_none());
}

