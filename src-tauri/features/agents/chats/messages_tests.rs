use serde_json::json;

use super::*;

async fn service_with_chat() -> (tempfile::TempDir, Store, AgentChatsService) {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::at(directory.path().join("misty.db"));
    let service = AgentChatsService::new(store.clone());
    service
        .put(
            "a".into(),
            "conversation".into(),
            "c1".into(),
            json!({ "id": "c1", "agentId": "scout" }).to_string(),
        )
        .await
        .unwrap();
    (directory, store, service)
}

fn message(id: &str, content: &str, state: &str) -> String {
    json!({ "id": id, "role": "assistant", "content": content, "state": state, "createdAt": "2026-11-30" })
        .to_string()
}

fn recalled(store: &Store) -> Vec<(String, String, String)> {
    let connection = store.connect().unwrap();
    let mut statement = connection
        .prepare("SELECT message, text, agent_id FROM chat_recall ORDER BY message")
        .unwrap();
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .flatten()
        .collect();
    rows
}

#[tokio::test]
async fn messages_load_newest_first_in_pages() {
    let (_directory, _store, service) = service_with_chat().await;
    let documents: Vec<String> = (0..5)
        .map(|n| message(&format!("m{n}"), &format!("text {n}"), "completed"))
        .collect();
    service
        .upsert_messages("a".into(), "c1".into(), documents.clone(), Vec::new())
        .await
        .unwrap();
    let newest = service
        .messages_page("a".into(), "c1".into(), None, 2)
        .await
        .unwrap();
    assert_eq!(newest.messages, documents[3..].to_vec());
    assert!(newest.has_older);
    assert_eq!(newest.before_seq, Some(3));
    let older = service
        .messages_page("a".into(), "c1".into(), newest.before_seq, 10)
        .await
        .unwrap();
    assert_eq!(older.messages, documents[..3].to_vec());
    assert!(!older.has_older);
    assert_eq!(older.before_seq, Some(0));
    let empty = service
        .messages_page("a".into(), "c1".into(), Some(0), 0)
        .await
        .unwrap();
    assert!(empty.messages.is_empty() && empty.before_seq.is_none() && !empty.has_older);
    let other = service
        .messages_page("b".into(), "c1".into(), None, 5)
        .await
        .unwrap();
    assert!(other.messages.is_empty());
}

#[tokio::test]
async fn a_saved_message_keeps_its_place_and_its_recall_follows_it() {
    let (_directory, store, service) = service_with_chat().await;
    service
        .upsert_messages(
            "a".into(),
            "c1".into(),
            vec![
                message("m0", "first answer", "completed"),
                message("m1", "half", "streaming"),
                message("m2", "   ", "completed"),
            ],
            Vec::new(),
        )
        .await
        .unwrap();
    assert_eq!(
        recalled(&store),
        [(
            "m0".to_owned(),
            "first answer".to_owned(),
            "scout".to_owned()
        )]
    );
    service
        .upsert_messages(
            "a".into(),
            "c1".into(),
            vec![
                message("m0", "edited answer", "completed"),
                message("m1", "whole", "completed"),
            ],
            Vec::new(),
        )
        .await
        .unwrap();
    let page = service
        .messages_page("a".into(), "c1".into(), None, 10)
        .await
        .unwrap();
    assert_eq!(page.messages.len(), 3);
    assert!(page.messages[0].contains("edited answer"));
    assert!(page.messages[1].contains("whole"));
    let texts: Vec<String> = recalled(&store).into_iter().map(|row| row.1).collect();
    assert_eq!(texts, ["edited answer", "whole"]);
    service
        .upsert_messages("a".into(), "c1".into(), Vec::new(), vec!["m0".into()])
        .await
        .unwrap();
    let texts: Vec<String> = recalled(&store).into_iter().map(|row| row.1).collect();
    assert_eq!(texts, ["whole"]);
    let page = service
        .messages_page("a".into(), "c1".into(), None, 10)
        .await
        .unwrap();
    assert_eq!(page.messages.len(), 2);
    service
        .upsert_messages("a".into(), "c1".into(), Vec::new(), vec!["never".into()])
        .await
        .unwrap();
}

#[tokio::test]
async fn messages_go_only_into_a_chat_that_exists() {
    let (_directory, _store, service) = service_with_chat().await;
    assert_eq!(
        service
            .upsert_messages(
                "a".into(),
                "gone".into(),
                vec![message("m", "x", "completed")],
                Vec::new()
            )
            .await
            .unwrap_err(),
        "This chat is no longer available."
    );
}

#[tokio::test]
async fn bad_messages_are_refused_before_anything_is_written() {
    let (_directory, _store, service) = service_with_chat().await;
    let refused = |messages: Vec<String>, deleted: Vec<String>| {
        let service = service.clone();
        async move {
            service
                .upsert_messages("a".into(), "c1".into(), messages, deleted)
                .await
                .unwrap_err()
        }
    };
    assert_eq!(
        refused(vec!["{".into()], Vec::new()).await,
        "invalid_agent_chat"
    );
    assert_eq!(
        refused(vec![json!({ "content": "x" }).to_string()], Vec::new()).await,
        "invalid_agent_chat"
    );
    assert_eq!(
        refused(vec![json!({ "id": "" }).to_string()], Vec::new()).await,
        "invalid_agent_chat"
    );
    assert_eq!(
        refused(
            vec![message("m", "x", "completed"); MAX_CHAT_MESSAGE_PAGE_SIZE + 1],
            Vec::new()
        )
        .await,
        "invalid_agent_chat"
    );
    assert_eq!(
        refused(Vec::new(), vec!["".into()]).await,
        "invalid_agent_chat"
    );
    assert_eq!(
        refused(Vec::new(), vec!["x".into(); MAX_CHAT_MESSAGE_PAGE_SIZE + 1]).await,
        "invalid_agent_chat"
    );
    assert!(service
        .messages_page("a".into(), "c1".into(), None, 10)
        .await
        .unwrap()
        .messages
        .is_empty());
    assert!(service
        .messages_page("".into(), "c1".into(), None, 10)
        .await
        .is_err());
    assert!(service
        .messages_page("a".into(), "c\n1".into(), None, 10)
        .await
        .is_err());
}

#[test]
fn keys_documents_and_voices_are_checked() {
    assert!(valid_key("a"));
    assert!(!valid_key(""));
    assert!(!valid_key(&"k".repeat(257)));
    assert!(!valid_key("a\tb"));
    assert!(check("a", "tutor_index", "x").is_ok());
    assert!(check("a", "unknown", "x").is_err());
    assert!(check_kind_document("conversation", r#"{"voice": 5}"#).is_ok());
    assert!(check_kind_document("agent", r#"{"voice": null}"#).is_ok());
    assert!(check_kind_document("agent", r#"{"voice": "af-heart-2"}"#).is_ok());
    assert_eq!(
        check_kind_document("agent", r#"{"voice": "Af Heart"}"#).unwrap_err(),
        "invalid_agent_voice"
    );
    assert!(check_kind_document("agent", &json!({ "voice": "v".repeat(65) }).to_string()).is_err());
    assert!(check_document("not json").is_err());
}
