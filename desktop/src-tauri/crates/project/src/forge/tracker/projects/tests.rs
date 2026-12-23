use super::*;
pub(super) const REPO: &str = "github.com/acme/client";
pub(super) const LINK: &str = "https://github.com/orgs/acme/projects/20";
pub(super) fn config() -> Value {
    json!({"viewer":{"id":"U_1","login":"alex"},"owner":{"projectV2":{
        "id":"P_1","url":LINK,"title":"First release",
        "views":{"pageInfo":{"hasNextPage":false},"nodes":[{"id":"view1","name":"Ready","number":1,"filter":"status:ready"}]},
        "fields":{"pageInfo":{"hasNextPage":false},"nodes":[
            {"dataType":"TITLE","name":"Title","id":"F_title"},
            {"dataType":"SINGLE_SELECT","name":"Status","id":"F_1","options":[{"id":"opt2","name":"Done"},{"id":"opt1","name":"Ready"}]},
            {"dataType":"TEXT","name":"Notes","id":"F_2"},
            {"dataType":"NUMBER","name":"Estimate","id":"F_3"},
            {"dataType":"DATE","name":"Target","id":"F_4"},
            {"dataType":"ITERATION","name":"Cycle","id":"F_5","configuration":{"iterations":[{"id":"iter","title":"Three"}],"completedIterations":[]}}
        ]}
    }}})
}
pub(super) fn item() -> Value {
    json!({"id":"entry1","updatedAt":"t1","content":{"id":"issue","__typename":"Issue","title":"Home","state":"OPEN","number":7,"url":"https://github.com/acme/client/issues/7","repository":{"nameWithOwner":"acme/client"}},"fieldValues":{"pageInfo":{"hasNextPage":false},"nodes":[{"field":{"id":"F_1"},"name":"Ready","optionId":"opt1"}]}})
}
pub(super) fn populate() -> Page {
    let mut page = Page::parse(&Reference::parse(LINK).unwrap(), &config(), REPO).unwrap();
    page.fill(
        REPO,
        &json!({"pageInfo":{"hasNextPage":false},"nodes":[item()]}),
    )
    .unwrap();
    page
}
#[test]
fn exact_project_reference_scopes_view_and_account() {
    let view = Reference::parse(&format!("{LINK}/views/1")).unwrap();
    assert_eq!(view.view, Some(1));
    assert_eq!(view.root, "organization");
    assert_eq!(
        Reference::parse("https://github.com/users/alex/projects/3")
            .unwrap()
            .root,
        "user"
    );
    for bad in [
        "http://github.com/orgs/org/projects/2",
        "https://evil@github.com/orgs/org/projects/2",
        "https://github.com/orgs/../projects/3",
        "https://github.com/orgs/abc/projects/2fake",
        "https://github.com/users/a/projects/1/views/0",
        "https://github.com/orgs/abc/projects/2?org=other",
    ] {
        assert!(Reference::parse(bad).is_err())
    }
    let a = Page::parse(&view, &config(), REPO).unwrap();
    assert_eq!(a.fields.len(), 5);
    let mut config = config();
    config["viewer"]["id"] = json!("U2");
    assert_ne!(
        a.revision,
        Page::parse(&view, &config, REPO).unwrap().revision
    );
    config["owner"]["projectV2"]["url"] = json!("https://github.com/orgs/other/projects/20");
    assert!(Page::parse(&view, &config, REPO).is_err());
}
#[test]
fn excludes_other_repositories_even_when_the_view_has_a_broader_filter() {
    let mut page = Page::parse(&Reference::parse(LINK).unwrap(), &config(), REPO).unwrap();
    let mut other = item();
    other["content"]["repository"]["nameWithOwner"] = json!("acme/secret");
    page.fill(REPO,&json!({"pageInfo":{"hasNextPage":true,"endCursor":"after="},"nodes":[null,other,item(),{"content":{"__typename":"DraftIssue"}}]})).unwrap();
    assert_eq!(page.rows.len(), 1);
    assert_eq!(page.next.as_deref(), Some("after="));
    assert_eq!(page.rows[0].values["F_1"], "opt1");
    let mut lied = item();
    lied["content"]["url"] = json!("https://github.com/acme/other/issues/7");
    assert!(page
        .fill(
            REPO,
            &json!({"pageInfo":{"hasNextPage":false},"nodes":[lied]})
        )
        .is_err());
}

#[test]
fn issue_and_pull_request_states_have_distinct_graphql_types() {
    let mut page = Page::parse(&Reference::parse(LINK).unwrap(), &config(), REPO).unwrap();
    let mut pr = item();
    pr["id"] = json!("pr2");
    pr["content"] = json!({"id":"pr","__typename":"PullRequest","title":"Home","pullRequestState":"MERGED","number":8,"url":"https://github.com/acme/client/pull/8","repository":{"nameWithOwner":"acme/client"}});
    page.fill(
        REPO,
        &json!({"pageInfo":{"hasNextPage":false},"nodes":[pr,item()]}),
    )
    .unwrap();
    let rows = serde_json::to_value(&page).unwrap();
    assert_eq!(rows["rows"][0]["state"], "MERGED");
    assert_eq!(rows["rows"][1]["state"], "OPEN");
}
