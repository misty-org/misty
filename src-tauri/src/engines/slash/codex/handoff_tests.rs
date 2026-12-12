use super::super::fake_tests::{info, notice, rows, Fake};
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn import_shows_what_codex_found_then_brings_it_over() {
    let fake = Fake::new();
    assert!(run(fake.context(None, "maybe"), "import").await.is_err());
    fake.answer("externalAgentConfig/detect", json!({ "items": [] }));
    assert_eq!(
        notice(run(fake.context(None, ""), "import").await.unwrap()),
        "Codex found nothing to import from Claude Code."
    );
    fake.answer(
        "externalAgentConfig/detect",
        json!({ "items": [
            { "itemType": "AGENTS_MD", "description": "CLAUDE.md", "cwd": "/w" },
            { "itemType": "MCP_SERVER_CONFIG", "description": "2 servers" },
            { "itemType": "SLASH_COMMANDS", "description": "4 commands" }
        ]}),
    );
    let (title, sections) = info(run(fake.context(None, ""), "import").await.unwrap());
    assert_eq!(title, "Import from Claude Code");
    assert_eq!(
        rows(&sections[0]),
        [
            ("Instructions".to_string(), "CLAUDE.md (/w)".to_string()),
            ("MCP servers".to_string(), "2 servers".to_string()),
            ("Slash commands".to_string(), "4 commands".to_string()),
        ]
    );
    assert!(fake.requests().contains(r#""includeHome":true"#));

    fake.answer("externalAgentConfig/import", json!({ "importId": "imp-1" }));
    fake.then_notify(
        "externalAgentConfig/import",
        &[
            json!({"jsonrpc": "2.0", "method": "externalAgentConfig/import/completed",
                "params": {"importId": "other", "itemTypeResults": []}}),
            json!({"jsonrpc": "2.0", "method": "externalAgentConfig/import/completed",
            "params": {"importId": "imp-1", "itemTypeResults": [
                {"itemType": "AGENTS_MD", "successes": [{}], "failures": []},
                {"itemType": "MCP_SERVER_CONFIG", "successes": [{}],
                    "failures": [{"message": "github needs a token"}]}
            ]}}),
        ],
    );
    let (title, sections) = info(run(fake.context(None, "yes"), "import").await.unwrap());
    assert_eq!(title, "Imported from Claude Code");
    assert_eq!(
        rows(&sections[0]),
        [
            ("Instructions".to_string(), "1 imported".to_string()),
            (
                "MCP servers".to_string(),
                "1 imported, 1 failed".to_string()
            ),
        ]
    );
    assert_eq!(sections[0].text.as_deref(), Some("- github needs a token"));
}

#[tokio::test(flavor = "multi_thread")]
async fn feedback_goes_to_codex_with_its_kind() {
    let fake = Fake::new();
    let error = run(fake.context(None, ""), "feedback").await.unwrap_err();
    assert!(error.starts_with("Write what happened"));
    fake.answer("feedback/upload", json!({ "threadId": "fb-9" }));
    assert_eq!(
        notice(
            run(fake.context(Some("t-1"), "bug it crashed"), "feedback")
                .await
                .unwrap()
        ),
        "Sent your feedback to Codex's maintainers (id fb-9)."
    );
    let sent = fake.requests();
    assert!(sent.contains(r#""classification":"bug""#), "{sent}");
    assert!(sent.contains(r#""reason":"it crashed""#), "{sent}");
    assert!(sent.contains(r#""threadId":"t-1""#), "{sent}");
    fake.answer("feedback/upload", json!({}));
    assert_eq!(
        notice(
            run(fake.context(None, "slow today"), "feedback")
                .await
                .unwrap()
        ),
        "Sent your feedback to Codex's maintainers."
    );
    assert!(fake.requests().contains(r#""classification":"other""#));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_desktop_app_opens_on_the_chats_folder() {
    let fake = Fake::new();
    assert_eq!(
        notice(run(fake.context(None, ""), "app").await.unwrap()),
        "Opening this folder in the Codex desktop app."
    );
}
