#![allow(clippy::disallowed_methods)]

use std::path::Path;

use serde_json::{json, Value};

use super::{run, Context, Output};
use crate::engines::fake_acp::FakeAcp;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn context(fake: &FakeAcp, engine: &str, session: Option<&str>, args: &str) -> Context {
    Context {
        engine: engine.into(),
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

fn sent(output: Result<Output, String>) -> String {
    match output.unwrap() {
        Output::Send { text } => text,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn qoders_own_files_are_read_from_home_and_the_project() {
    let Some(fake) = FakeAcp::new(json!({
        "session/fork": {"result": {"sessionId": "qf-2"}},
    })) else {
        return;
    };
    let mut held = fake.on_path("qodercli");
    let home = fake.root().join("home");
    held.home(&home);
    let folder = fake.workspace();
    write(
        &folder.join(".qoder/agents/reviewer.md"),
        "---\nname: reviewer\ndescription: Reviews the diff\n---\nYou review.\n",
    );
    write(
        &home.join(".qoder/agents/helper.md"),
        "---\nname: helper\ndescription: Helps out\n---\nHelp.\n",
    );
    write(
        &folder.join(".qoder/settings.json"),
        r#"{
  "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "echo pre" }] }] },
  "permissions": { "allow": ["Bash(git status)"], "defaultMode": "accept_edits" },
  "context": { "fileName": ["QODER.md", "AGENTS.md"] }
}"#,
    );
    write(
        &folder.join(".qoder/settings.local.json"),
        r#"{ "permissions": { "deny": ["Read(.env)"] } }"#,
    );
    write(&folder.join("AGENTS.md"), "# Project\n");
    write(&folder.join("AGENTS.local.md"), "# Mine\nonly\n");

    let agents = shown(run(context(&fake, "qoder", None, ""), "agents").await);
    assert!(
        agents.contains("Reviews the diff") && agents.contains("Helps out"),
        "{agents}"
    );
    let hooks = shown(run(context(&fake, "qoder", None, ""), "hooks").await);
    assert!(hooks.contains("echo pre"), "{hooks}");
    let rules = shown(run(context(&fake, "qoder", None, ""), "permissions").await);
    assert!(
        rules.contains("Read(.env)") && rules.contains("accept_edits"),
        "{rules}"
    );
    let memory = shown(run(context(&fake, "qoder", None, ""), "memory").await);
    assert!(memory.contains("AGENTS.local.md"), "{memory}");

    let init = sent(run(context(&fake, "qoder", None, ""), "init").await);
    assert!(init.starts_with("Analyze the codebase and write a minimal QODER.md."));
    assert!(!init.contains("{name}"));
    let review = sent(run(context(&fake, "qoder", None, ""), "review").await);
    assert!(review.starts_with("/review Review the current changes"));
    let focused = sent(run(context(&fake, "qoder", None, "only auth"), "review").await);
    assert_eq!(focused, "/review only auth");
    assert!(run(context(&fake, "qoder", None, ""), "nope")
        .await
        .is_err());

    let error = run(context(&fake, "qoder", None, ""), "branch")
        .await
        .unwrap_err();
    assert!(error.contains("no session for this chat yet"), "{error}");
    let mut no_folder = context(&fake, "qoder", Some("s-1"), "");
    no_folder.folder = None;
    assert!(run(no_folder, "fork")
        .await
        .unwrap_err()
        .contains("no folder"));
    let forked = run(context(&fake, "qoder", Some("s-1"), "copy"), "fork")
        .await
        .unwrap();
    match forked {
        Output::Fork { session, title, .. } => {
            assert_eq!(session, "qf-2");
            assert_eq!(title.as_deref(), Some("copy"));
        }
        other => panic!("{other:?}"),
    }
    let fork: Value = fake.request("session/fork").unwrap();
    assert_eq!(fork["params"]["sessionId"], "s-1");
}

#[tokio::test]
async fn the_china_distribution_reads_its_own_folder() {
    let Some(fake) = FakeAcp::new(json!({})) else {
        return;
    };
    let mut held = fake.on_path("unused");
    let home = fake.root().join("home");
    held.home(&home);
    let name = crate::engines::qoder::QoderDistribution::Cn.default_config_dir_name();
    write(
        &home.join(name).join("agents/cn.md"),
        "---\nname: cn\ndescription: China helper\n---\nHi.\n",
    );
    let agents = shown(run(context(&fake, "qoder-cn", None, ""), "agents").await);
    assert!(agents.contains("China helper"), "{agents}");
    let init = sent(run(context(&fake, "qoder-cn", None, ""), "init").await);
    assert!(init.contains("minimal AGENTS.md"), "{init}");
}
