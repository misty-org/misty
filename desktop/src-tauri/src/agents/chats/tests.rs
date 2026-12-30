use serde_json::json;

use super::*;

#[tokio::test]
async fn chats_stay_per_account_and_kind() {
    let directory = tempfile::tempdir().unwrap();
    let service = AgentChatsService::new(Store::at(directory.path().join("misty.db")));
    let put = |account: &str, kind: &str, id: &str, document: &str| {
        service.put(account.into(), kind.into(), id.into(), document.into())
    };
    put("a", "conversation", "c1", r#"{"id":"c1"}"#)
        .await
        .unwrap();
    put("a", "conversation", "c1", r#"{"id":"c1","title":"Edited"}"#)
        .await
        .unwrap();
    put("a", "folder", "f1", r#"{"id":"f1"}"#).await.unwrap();
    put("b", "conversation", "c2", r#"{"id":"c2"}"#)
        .await
        .unwrap();
    let listed = service
        .list("a".into(), "conversation".into())
        .await
        .unwrap();
    assert_eq!(listed, vec![r#"{"id":"c1","title":"Edited"}"#.to_owned()]);
    service
        .delete("a".into(), "conversation".into(), "c1".into())
        .await
        .unwrap();
    assert!(service
        .list("a".into(), "conversation".into())
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        service
            .list("b".into(), "conversation".into())
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn a_swap_writes_only_over_what_it_read() {
    let directory = tempfile::tempdir().unwrap();
    let service = AgentChatsService::new(Store::at(directory.path().join("misty.db")));
    let swap = |expected: Option<&str>, document: &str| {
        service.swap(
            "a".into(),
            "collaboration".into(),
            "c1".into(),
            expected.map(str::to_owned),
            document.into(),
        )
    };
    let read = || service.get("a".into(), "collaboration".into(), "c1".into());
    assert_eq!(read().await.unwrap(), None);
    assert!(swap(None, r#"{"v":1}"#).await.unwrap());
    assert!(!swap(None, r#"{"v":2}"#).await.unwrap());
    assert!(!swap(Some(r#"{"v":0}"#), r#"{"v":2}"#).await.unwrap());
    assert_eq!(read().await.unwrap().as_deref(), Some(r#"{"v":1}"#));
    assert!(swap(Some(r#"{"v":1}"#), r#"{"v":2}"#).await.unwrap());
    assert_eq!(read().await.unwrap().as_deref(), Some(r#"{"v":2}"#));
    assert!(swap(Some(r#"{"v":2}"#), "not json").await.is_err());
}

#[tokio::test]
async fn racing_swaps_have_one_winner() {
    let directory = tempfile::tempdir().unwrap();
    let service = AgentChatsService::new(Store::at(directory.path().join("misty.db")));
    let start = r#"{"state":"idle"}"#;
    service
        .put("a".into(), "run".into(), "s1".into(), start.into())
        .await
        .unwrap();
    let racers: Vec<_> = (0..8)
        .map(|index| {
            let service = service.clone();
            tokio::spawn(async move {
                service
                    .swap(
                        "a".into(),
                        "run".into(),
                        "s1".into(),
                        Some(start.to_owned()),
                        format!(r#"{{"state":"running","by":{index}}}"#),
                    )
                    .await
                    .unwrap()
            })
        })
        .collect();
    let mut winners = 0;
    for racer in racers {
        winners += usize::from(racer.await.unwrap());
    }
    assert_eq!(winners, 1);
}

#[tokio::test]
async fn bad_documents_and_kinds_are_refused() {
    let directory = tempfile::tempdir().unwrap();
    let service = AgentChatsService::new(Store::at(directory.path().join("misty.db")));
    assert!(service
        .put(
            "a".into(),
            "conversation".into(),
            "c1".into(),
            "not json".into()
        )
        .await
        .is_err());
    assert!(service
        .put("a\tb".into(), "run".into(), "c1".into(), "{}".into())
        .await
        .is_err());
    assert!(service
        .put("a".into(), "run".into(), "k".repeat(257), "{}".into())
        .await
        .is_err());
    assert!(service
        .put("a".into(), "secrets".into(), "c1".into(), "{}".into())
        .await
        .is_err());
}

#[tokio::test]
async fn chat_deletion_removes_only_its_local_coordinator_history() {
    let directory = tempfile::tempdir().unwrap();
    let service = AgentChatsService::new(Store::at(directory.path().join("misty.db")));
    for (account, id, chat) in [
        ("a", "orchestration:one", "thread"),
        ("b", "orchestration:one", "thread"),
        ("a", "orchestration:two", "other"),
        ("a", "unrelated", "thread"),
    ] {
        service
            .put(
                account.into(),
                "run".into(),
                id.into(),
                json!({"conversationId":chat}).to_string(),
            )
            .await
            .unwrap();
    }
    service
        .delete("a".into(), "conversation".into(), "thread".into())
        .await
        .unwrap();
    let has = |account: &str, id: &str| service.get(account.into(), "run".into(), id.into());
    assert!(has("a", "orchestration:one").await.unwrap().is_none());
    assert!(has("b", "orchestration:one").await.unwrap().is_some());
    assert!(has("a", "orchestration:two").await.unwrap().is_some());
    assert!(has("a", "unrelated").await.unwrap().is_some());
}
