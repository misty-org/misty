#![allow(clippy::disallowed_methods)]

use super::*;
use crate::engines::fake_acp::FakeAcp;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn context(fake: &FakeAcp, session: Option<&str>, args: &str) -> Context {
    Context {
        engine: "qwen".into(),
        account: "ana".into(),
        conversation: "chat".into(),
        folder: Some(fake.workspace().to_path_buf()),
        session: session.map(str::to_string),
        args: args.into(),
        db: database::store::Store::at(fake.root().join("data/misty.db")),
    }
}

fn shown(output: Result<Output, String>) -> String {
    serde_json::to_string(&output.unwrap()).unwrap()
}

#[tokio::test]
async fn qwen_reads_its_own_settings_and_context_files() {
    let Some(fake) = FakeAcp::new(json!({})) else {
        return;
    };
    let mut held = fake.on_path("unused-qwen");
    let home = fake.root().join("home");
    held.home(&home);
    let folder = fake.workspace();
    write(
        &home.join(".qwen/settings.json"),
        r#"{"context": {"fileName": ["NOTES.md"]}, "permissions": {"allow": ["Bash(ls)"]}}"#,
    );
    write(&home.join(".qwen/NOTES.md"), "global notes\n");
    write(&folder.join("NOTES.md"), "project notes\n");
    write(
        &folder.join(".qwen/agents/tester.md"),
        "---\nname: tester\ndescription: Runs the tests\n---\nTest.\n",
    );
    write(
        &folder.join(".qwen/settings.json"),
        r#"{"permissions": {"deny": ["Read(secrets)"]}}"#,
    );
    let memory = shown(run_qwen(context(&fake, None, ""), "memory").await);
    assert!(
        memory.contains("NOTES.md") && !memory.contains("QWEN.md"),
        "{memory}"
    );
    let agents = shown(run_qwen(context(&fake, None, ""), "agents").await);
    assert!(agents.contains("Runs the tests"), "{agents}");
    let rules = shown(run_qwen(context(&fake, None, ""), "permissions").await);
    assert!(
        rules.contains("Bash(ls)") && rules.contains("Read(secrets)"),
        "{rules}"
    );

    write(
        &home.join(".qwen/settings.json"),
        r#"{"context": {"fileName": "ONE.md"}}"#,
    );
    let memory = shown(run_qwen(context(&fake, None, ""), "memory").await);
    assert!(memory.contains("ONE.md"), "{memory}");
    std::fs::remove_file(home.join(".qwen/settings.json")).unwrap();
    let memory = shown(run_qwen(context(&fake, None, ""), "memory").await);
    assert!(
        memory.contains("QWEN.md") && memory.contains("AGENTS.md"),
        "{memory}"
    );
}

#[tokio::test]
async fn qwen_links_and_prompts_need_no_engine() {
    let Some(fake) = FakeAcp::new(json!({})) else {
        return;
    };
    let open = |output: Result<Output, String>| match output.unwrap() {
        Output::Open { target } => target,
        other => panic!("{other:?}"),
    };
    let send = |output: Result<Output, String>| match output.unwrap() {
        Output::Send { text } => text,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        open(run_qwen(context(&fake, None, "explore"), "extensions").await),
        "url:https://geminicli.com/extensions/"
    );
    assert_eq!(
        open(run_qwen(context(&fake, None, "explore claudecode"), "extensions").await),
        "url:https://claudemarketplaces.com/"
    );
    assert!(
        run_qwen(context(&fake, None, "explore other"), "extensions")
            .await
            .is_err()
    );
    assert_eq!(
        send(run_qwen(context(&fake, None, "list"), "extensions").await),
        "/extensions list"
    );
    assert_eq!(
        send(run_qwen(context(&fake, None, ""), "extensions").await),
        "/extensions"
    );
    assert!(open(run_qwen(context(&fake, None, ""), "upgrade").await).contains("qwen_code"));
    assert!(
        open(run_qwen(context(&fake, None, ""), "setup-github").await).contains("qwen-code-action")
    );
    assert!(send(run_qwen(context(&fake, None, ""), "recap").await)
        .starts_with("The user stepped away"));
    assert!(run_qwen(context(&fake, None, ""), "unknown").await.is_err());
}

#[tokio::test]
async fn the_commit_prompt_comes_from_the_installed_package() {
    let Some(fake) = FakeAcp::new(json!({})) else {
        return;
    };
    let _held = fake.on_path("qwen");
    let send = |output: Result<Output, String>| match output.unwrap() {
        Output::Send { text } => text,
        other => panic!("{other:?}"),
    };
    assert!(run_qwen(context(&fake, None, ""), "commit").await.is_err());
    write(&fake.root().join("package.json"), "{}");
    write(&fake.root().join("chunks/a.js"), "var other=1;");
    write(
        &fake.root().join("chunks/b.js"),
        "x;var COMMIT_PROMPT=`Write a commit.\\nUse \\u0041 and \\u{1F600} \\`ok\\``;rest",
    );
    let prompt = send(run_qwen(context(&fake, None, ""), "commit").await);
    assert_eq!(prompt, "Write a commit.\nUse A and \u{1F600} `ok`");
    let more = send(run_qwen(context(&fake, None, "be brief"), "commit").await);
    assert!(more.ends_with("Additional instructions from the user:\nbe brief"));
}

#[test]
fn template_literals_stop_at_substitutions() {
    assert_eq!(template_literal("a\\tb`"), Some("a\tb".into()));
    assert_eq!(template_literal("${x}`"), None);
    assert_eq!(template_literal("no end"), None);
    assert_eq!(template_literal("a\\\nb`"), Some("ab".into()));
    assert_eq!(bare_rpc_error("rpc:-1:m: gone"), "gone");
    assert_eq!(bare_rpc_error("plain"), "plain");
}

#[tokio::test]
async fn a_branch_loads_the_session_then_branches_it() {
    let Some(fake) = FakeAcp::new(json!({
        "qwen/control/session/branch": {"result": {"newSessionId": "qb-2", "displayName": "Copy"}},
        "session/load": {"asks": [{"method": "fs/read_text_file", "params": {}}], "result": {}},
    })) else {
        return;
    };
    let _held = fake.on_path("qwen");
    let output = run_qwen(context(&fake, Some("s-1"), "Copy"), "branch")
        .await
        .unwrap();
    match output {
        Output::Fork { session, title, .. } => {
            assert_eq!(session, "qb-2");
            assert_eq!(title.as_deref(), Some("Copy"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fake.argv(), ["--acp"]);
    let branch = fake.request("qwen/control/session/branch").unwrap();
    assert_eq!(
        branch["params"],
        json!({"sessionId": "s-1", "name": "Copy"})
    );
    let refused = fake.replies();
    assert_eq!(refused[0]["error"]["code"], acp::JSONRPC_METHOD_NOT_FOUND);
    assert!(run_qwen(context(&fake, None, ""), "branch").await.is_err());
}

#[tokio::test]
async fn a_refused_branch_says_why() {
    let Some(fake) = FakeAcp::new(json!({
        "session/load": {"error": {"code": -32000, "message": "Session not found"}},
    })) else {
        return;
    };
    let _held = fake.on_path("qwen");
    let error = run_qwen(context(&fake, Some("s-1"), ""), "branch")
        .await
        .unwrap_err();
    assert_eq!(error, "Session not found");
    let Some(blank) = FakeAcp::new(json!({
        "qwen/control/session/branch": {"result": {}},
    })) else {
        return;
    };
    drop(_held);
    let _held = blank.on_path("qwen");
    let error = run_qwen(context(&blank, Some("s-1"), ""), "branch")
        .await
        .unwrap_err();
    assert_eq!(error, "Qwen Code's branch gave no session id.");
}
