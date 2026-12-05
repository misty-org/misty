use super::*;
use crate::engines::fake_acp::FakeAcp;

fn context(fake: &FakeAcp, engine: &str, args: &str) -> Context {
    Context {
        engine: engine.into(),
        account: "ana".into(),
        conversation: "chat".into(),
        folder: Some(fake.workspace().to_path_buf()),
        session: Some("s-1".into()),
        args: args.into(),
        db: database::store::Store::at(fake.workspace().join("data/misty.db")),
    }
}

fn shown(output: &Output) -> Value {
    serde_json::to_value(output).unwrap()
}

#[tokio::test]
async fn a_handshake_failure_reports_the_engines_words() {
    let Some(fake) = FakeAcp::new(json!({
        "initialize": {"error": {"code": -32000, "message": "Not logged in"}},
    })) else {
        return;
    };
    let _path = fake.on_path("grok");
    let error = run(context(&fake, "grok", ""), "fork").await.unwrap_err();
    assert_eq!(error, "Not logged in");
}

#[tokio::test]
async fn grok_forks_renames_and_reports_on_its_sessions() {
    let Some(fake) = FakeAcp::new(json!({
        "_x.ai/session/fork": {"result": {"result": {"newSessionId": "g-2"}}},
        "_x.ai/session/rename": {"result": {}},
        "_x.ai/session/info": {"result": {"modelDisplayName": "Grok 4.6", "turns": 3,
            "context": {"used": 50, "total": 100}, "sessionId": "s-1"}},
    })) else {
        return;
    };
    let _path = fake.on_path("grok");
    let forked = run(context(&fake, "grok", "Try B"), "fork").await.unwrap();
    assert_eq!(
        shown(&forked),
        shown(&Output::Fork {
            session: "g-2".into(),
            title: Some("Try B".into()),
            prompt: None
        })
    );
    let fork = fake.request("_x.ai/session/fork").unwrap();
    assert_eq!(fork["params"]["sourceSessionId"], "s-1");
    assert!(run(context(&fake, "grok", ""), "rename").await.is_err());
    let renamed = run(context(&fake, "grok", "New name"), "rename")
        .await
        .unwrap();
    assert_eq!(
        shown(&renamed),
        shown(&Output::Rename {
            title: "New name".into()
        })
    );
    let status = shown(&run(context(&fake, "grok", ""), "status").await.unwrap()).to_string();
    assert!(
        status.contains("Grok 4.6") && status.contains("50 of 100 tokens (50%)"),
        "{status}"
    );
    assert!(fake.methods().iter().any(|method| method == "session/load"));
}

#[tokio::test]
async fn misty_answers_some_commands_without_the_engine() {
    let Some(fake) = FakeAcp::new(json!({})) else {
        return;
    };
    let mut no_folder = context(&fake, "grok", "");
    no_folder.folder = None;
    assert_eq!(
        run(no_folder, "fork").await.unwrap_err(),
        "Link this chat to a folder first."
    );
    let mut no_session = context(&fake, "grok", "");
    no_session.session = None;
    assert!(run(no_session, "fork")
        .await
        .unwrap_err()
        .contains("no session yet"));
    assert!(run(context(&fake, "grok", ""), "compact").await.is_err());
}
