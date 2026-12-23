use super::*;

pub(super) fn fixture() -> (Target, Value) {
    let target = Target {
        account: "a".into(),
        folder: "x".into(),
        remote: "https://github.com/acme/app".into(),
        number: 7,
        url: "https://github.com/acme/app/issues/7".into(),
        head_sha: None,
    };
    let issue = json!({"id":"I_7","number":7,"title":"Tasks","body":"text","state":"OPEN","url":target.url,"author":{"login":"sam"},"reactionGroups":[],"comments":{"nodes":[{"id":"C_7","body":"comment","author":{"login":"ana"},"reactionGroups":[{"content":"HEART","viewerHasReacted":true,"reactors":{"totalCount":1}}]}]}});
    (
        target,
        json!({"data":{"viewer":{"id":"V_1","login":"me"},"repository":{"issue":issue}}}),
    )
}

fn change(page: &Value, index: usize) -> Change {
    let row = &page["rows"][index];
    Change {
        comment_id: row["id"].as_str().unwrap().into(),
        revision: row["summary"]["revision"].as_str().unwrap().into(),
        content: "heart".into(),
        reacted: index == 0,
    }
}

#[test]
fn issue_and_comment_reactions_are_checked_separately() {
    let (t, raw) = fixture();
    let page = parse(&raw, &t).unwrap();
    let mut add = change(&page, 0);
    assert_eq!(
        add.prepare(&page),
        Some(("addReaction", json!({"subject":"I_7","content":"HEART"})))
    );
    let remove = change(&page, 1);
    assert_eq!(
        remove.prepare(&page),
        Some(("removeReaction", json!({"subject":"C_7","content":"HEART"})))
    );
    add.comment_id = "C_7".into();
    assert!(add.prepare(&page).is_none());
    let mut reply = json!({"data":{"change":{"subject":{"id":"C_7","reactionGroups":[]}}}});
    assert!(remove.acknowledged(&reply));
    reply["errors"] = json!([{"message":"private"}]);
    assert!(!remove.acknowledged(&reply));
}
#[test]
fn stale_issue_viewer_or_comment_rejects_reactions() {
    let (t, raw) = fixture();
    let page = parse(&raw, &t).unwrap();
    let remove = change(&page, 1);
    for (path, new) in [
        ("/data/viewer/id", json!("someone")),
        (
            "/data/repository/issue/comments/nodes/0/body",
            json!("changed"),
        ),
        (
            "/data/repository/issue/comments/nodes/0/reactionGroups",
            json!([]),
        ),
    ] {
        let mut edited = raw.clone();
        *edited.pointer_mut(path).unwrap() = new;
        assert!(remove.prepare(&parse(&edited, &t).unwrap()).is_none());
    }
    let mut bad = raw.clone();
    bad["data"]["repository"]["issue"]["url"] = json!("https://github.com/acme/other/issues/7");
    assert!(parse(&bad, &t).is_none());
    let mut bad = raw;
    bad["data"]["repository"]["issue"]["comments"]["nodes"][0]["id"] = json!("I_7");
    assert!(parse(&bad, &t).is_none());
}
