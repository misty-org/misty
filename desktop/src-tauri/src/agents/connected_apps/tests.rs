use super::policy;

#[test]
fn classifies_tools_like_the_server() {
    let tags = |items: &[&str]| {
        items
            .iter()
            .map(|item| (*item).to_owned())
            .collect::<Vec<_>>()
    };
    for (slug, tagged, want) in [
        (
            "GMAIL_FETCH_EMAILS",
            tags(&["readOnlyHint"]),
            policy::Kind::Read,
        ),
        ("GMAIL_FETCH_EMAILS", tags(&[]), policy::Kind::Read),
        (
            "GMAIL_SEND_EMAIL",
            tags(&["createHint"]),
            policy::Kind::Consequential,
        ),
        ("GITHUB_DELETE_REPO", tags(&[]), policy::Kind::Destructive),
        (
            "NOTION_UPDATE_PAGE",
            tags(&["destructiveHint"]),
            policy::Kind::Destructive,
        ),
        (
            "NOTION_CREATE_PAGE",
            tags(&["createHint"]),
            policy::Kind::Write,
        ),
        (
            "GMAIL_GET_AND_SEND",
            tags(&["readOnlyHint"]),
            policy::Kind::Read,
        ),
        (
            "GMAIL_GET_THING",
            tags(&["updateHint"]),
            policy::Kind::Write,
        ),
        (
            "STRIPE_CREATE_REFUND",
            tags(&[]),
            policy::Kind::Consequential,
        ),
    ] {
        assert_eq!(policy::classify(slug, &tagged), want, "{slug}");
    }
}

#[test]
fn making_a_message_email_or_comment_is_a_send() {
    for slug in [
        "SLACK_CREATE_MESSAGE",
        "GITHUB_CREATE_ISSUE_COMMENT",
        "OUTLOOK_NEW_EMAIL",
        "TEAMS_ADD_MESSAGE",
    ] {
        assert_eq!(
            policy::classify(slug, &[]),
            policy::Kind::Consequential,
            "{slug}"
        );
    }
    assert_eq!(
        policy::classify("GMAIL_FETCH_EMAILS", &[]),
        policy::Kind::Read
    );
    assert_eq!(
        policy::classify("SLACK_GET_MESSAGE", &[]),
        policy::Kind::Read
    );
    assert_eq!(
        policy::classify("GMAIL_CREATE_EMAIL_DRAFT", &[]),
        policy::Kind::Write
    );
    assert_eq!(
        policy::classify("GMAIL_ADD_LABEL_TO_EMAIL", &[]),
        policy::Kind::Write
    );
    assert_eq!(
        policy::classify("NOTION_CREATE_PAGE", &[]),
        policy::Kind::Write
    );
}
