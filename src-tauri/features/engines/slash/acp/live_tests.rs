use super::*;
use crate::engines::slash::run as run_command;
use crate::engines::test_support::use_real_home;

fn engine_context(
    engine: &str,
    folder: &Path,
    session: Option<&str>,
    args: &str,
    db: &database::store::Store,
) -> Context {
    Context {
        engine: engine.into(),
        account: "live-test".into(),
        conversation: "live-test".into(),
        folder: Some(folder.to_path_buf()),
        session: session.map(str::to_string),
        args: args.into(),
        db: db.clone(),
    }
}

async fn show(context: Context, name: &str) -> Result<Output, String> {
    let args = context.args.clone();
    let outcome = run_command(context, name).await;
    let shown = match &outcome {
        Ok(output) => serde_json::to_string_pretty(output).unwrap(),
        Err(error) => format!("ERROR: {error}"),
    };
    println!("\n===== /{name} {args}\n{shown}");
    outcome
}

fn project() -> (tempfile::TempDir, PathBuf, database::store::Store) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("project")).unwrap();
    let folder = dir.path().join("project").canonicalize().unwrap();
    let db = database::store::Store::at(dir.path().join("misty.db"));
    (dir, folder, db)
}

async fn new_session(context: &Context, folder: &Path) -> (Value, String) {
    let mut live = OutOfTurn::open(context, folder).await.unwrap();
    let agent = live.agent.clone();
    let created = live
        .call(
            "session/new",
            json!({ "cwd": live.cwd(), "mcpServers": [] }),
            SESSION_NEW_TIMEOUT,
        )
        .await;
    live.close().await;
    let created = created.unwrap();
    let session = text(&created, "sessionId").expect("a session id");
    (agent, session)
}

#[tokio::test]
#[ignore = "runs the installed Grok on a scratch home with a fake key and closed ports"]
async fn grok_fork_rename_and_status_on_a_scratch_home() {
    use_real_home();
    let (dir, folder, db) = project();
    std::env::set_var("GROK_HOME", dir.path().join("grok-home"));
    std::env::set_var("XAI_API_KEY", "xai-fake-probe");
    std::env::set_var("GROK_XAI_API_BASE_URL", "http://127.0.0.1:9");
    std::env::set_var("GROK_CLI_CHAT_PROXY_BASE_URL", "http://127.0.0.1:9");
    let at =
        |session: Option<&str>, args: &str| engine_context("grok", &folder, session, args, &db);
    let (agent, session) = new_session(&at(None, ""), &folder).await;
    assert!(agent["_meta"]["agentVersion"].as_str().is_some(), "{agent}");

    let Output::Info { sections, .. } = show(at(Some(&session), ""), "status").await.unwrap()
    else {
        panic!("/status shows the session");
    };
    let rows = &sections[0].rows;
    assert!(rows
        .iter()
        .any(|row| row.label == "Session" && row.value == session));
    assert!(rows.iter().any(|row| row.label == "Context"));

    let renamed = show(at(Some(&session), "Probe title"), "rename")
        .await
        .unwrap();
    assert!(matches!(&renamed, Output::Rename { title } if title == "Probe title"));
    assert!(show(at(Some(&session), ""), "rename").await.is_err());

    let forked = show(at(Some(&session), ""), "fork").await.unwrap();
    assert!(
        matches!(&forked, Output::Fork { session: fork, title: None, .. } if *fork != session),
        "{forked:?}"
    );
}
