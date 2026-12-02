use tauri::test::MockRuntime;
use tauri::Manager;

use super::*;

const REFUSED: &str = "Only a profile's window can read agent chats.";

struct Fixture {
    _directory: tempfile::TempDir,
    app: tauri::App<MockRuntime>,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        app.manage(MistyRuntime::new_with_data_root(Some(
            directory.path().to_path_buf(),
        )));
        Self {
            _directory: directory,
            app,
        }
    }

    fn webview(&self, label: &str) -> tauri::Webview<MockRuntime> {
        let window =
            tauri::WebviewWindowBuilder::new(&self.app, label, tauri::WebviewUrl::default())
                .build()
                .unwrap();
        let webview: &tauri::Webview<MockRuntime> = window.as_ref();
        webview.clone()
    }

    fn state(&self) -> State<'_, MistyRuntime> {
        self.app.state::<MistyRuntime>()
    }
}

#[tokio::test]
async fn only_a_profile_window_reaches_agent_chats() {
    let fixture = Fixture::new();
    let main = fixture.webview("settings");
    let refused = |result: Result<(), String>| assert_eq!(result.unwrap_err(), REFUSED);
    refused(
        agent_chats_list(main.clone(), fixture.state(), "a".into(), "agent".into())
            .await
            .map(|_| ()),
    );
    refused(
        agent_chats_get(
            main.clone(),
            fixture.state(),
            "a".into(),
            "agent".into(),
            "x".into(),
        )
        .await
        .map(|_| ()),
    );
    refused(
        agent_chats_messages_page(
            main.clone(),
            fixture.state(),
            "a".into(),
            "c".into(),
            None,
            10,
        )
        .await
        .map(|_| ()),
    );
    refused(
        agent_chats_messages_upsert(
            main.clone(),
            fixture.state(),
            "a".into(),
            "c".into(),
            vec![],
            vec![],
        )
        .await,
    );
    refused(
        agent_chats_swap(
            main.clone(),
            fixture.state(),
            "a".into(),
            "agent".into(),
            "x".into(),
            None,
            "{}".into(),
        )
        .await
        .map(|_| ()),
    );
    refused(
        agent_chats_put(
            main.clone(),
            fixture.state(),
            "a".into(),
            "agent".into(),
            "x".into(),
            "{}".into(),
        )
        .await,
    );
    refused(
        agent_chats_delete(
            main,
            fixture.state(),
            "a".into(),
            "agent".into(),
            "x".into(),
        )
        .await,
    );
}

#[tokio::test]
async fn a_profile_window_keeps_and_swaps_chat_documents() {
    let fixture = Fixture::new();
    let window = fixture.webview("window-1");
    let put = |id: &str, document: &str| {
        agent_chats_put(
            window.clone(),
            fixture.state(),
            "acct".into(),
            "agent".into(),
            id.into(),
            document.into(),
        )
    };
    put("scout", r#"{"id":"scout","voice":"qwen-ryan"}"#)
        .await
        .unwrap();
    assert_eq!(
        put("bad", r#"{"voice":"Not A Voice"}"#).await.unwrap_err(),
        "invalid_agent_voice"
    );
    assert_eq!(
        put("bad", "not json").await.unwrap_err(),
        "invalid_agent_chat"
    );
    let read = agent_chats_get(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "agent".into(),
        "scout".into(),
    )
    .await
    .unwrap();
    assert_eq!(
        read.as_deref(),
        Some(r#"{"id":"scout","voice":"qwen-ryan"}"#)
    );
    let listed = agent_chats_list(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "agent".into(),
    )
    .await
    .unwrap();
    assert_eq!(listed.len(), 1);
    assert!(agent_chats_list(
        window.clone(),
        fixture.state(),
        "other".into(),
        "agent".into()
    )
    .await
    .unwrap()
    .is_empty());
    let swap = |expected: Option<&str>, document: &str| {
        agent_chats_swap(
            window.clone(),
            fixture.state(),
            "acct".into(),
            "agent".into(),
            "scout".into(),
            expected.map(str::to_owned),
            document.into(),
        )
    };
    assert!(!swap(None, r#"{"id":"scout"}"#).await.unwrap());
    assert!(!swap(Some(r#"{"id":"stale"}"#), r#"{"id":"scout"}"#)
        .await
        .unwrap());
    assert!(swap(
        Some(r#"{"id":"scout","voice":"qwen-ryan"}"#),
        r#"{"id":"scout","v":2}"#
    )
    .await
    .unwrap());
    assert_eq!(
        agent_chats_list(
            window.clone(),
            fixture.state(),
            "acct".into(),
            "lunch".into()
        )
        .await
        .unwrap_err(),
        "invalid_agent_chat"
    );
    agent_chats_delete(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "agent".into(),
        "scout".into(),
    )
    .await
    .unwrap();
    assert!(agent_chats_get(
        window,
        fixture.state(),
        "acct".into(),
        "agent".into(),
        "scout".into()
    )
    .await
    .unwrap()
    .is_none());
}

#[tokio::test]
async fn deleting_a_conversation_takes_its_messages_with_it() {
    let fixture = Fixture::new();
    let window = fixture.webview("window-2");
    agent_chats_put(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "conversation".into(),
        "chat-1".into(),
        r#"{"id":"chat-1"}"#.into(),
    )
    .await
    .unwrap();
    agent_chats_messages_upsert(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "chat-1".into(),
        vec![r#"{"id":"m1","role":"user","text":"hi"}"#.into()],
        vec![],
    )
    .await
    .unwrap();
    let page = agent_chats_messages_page(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "chat-1".into(),
        None,
        10,
    )
    .await
    .unwrap();
    assert_eq!(page.messages.len(), 1);
    assert!(!page.has_older);
    let listed = agent_chats_list(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "conversation".into(),
    )
    .await
    .unwrap();
    let conversation: serde_json::Value = serde_json::from_str(&listed[0]).unwrap();
    assert_eq!(conversation["messages"][0]["id"], "m1");
    agent_chats_delete(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "conversation".into(),
        "chat-1".into(),
    )
    .await
    .unwrap();
    let page = agent_chats_messages_page(
        window.clone(),
        fixture.state(),
        "acct".into(),
        "chat-1".into(),
        None,
        10,
    )
    .await
    .unwrap();
    assert!(page.messages.is_empty());
    agent_chats_delete(
        window,
        fixture.state(),
        "acct".into(),
        "conversation".into(),
        "not a folder name!".into(),
    )
    .await
    .unwrap();
}
