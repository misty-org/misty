//! Orca github/project-view/issue-comment-mutations, MIT © 2026 Lovecast Inc.
//! The verified node in the issue's current discussion supplies the mutation ID.
use super::*;

const EDIT: &str = r#"mutation($id:ID!,$body:String!,$receipt:String!) {
  change:updateIssueComment(input:{id:$id,body:$body,clientMutationId:$receipt}) {
    clientMutationId issueComment { id body viewerDidAuthor }
  }
}"#;
const DELETE: &str = r#"mutation($id:ID!,$receipt:String!) {
  change:deleteIssueComment(input:{id:$id,clientMutationId:$receipt}) { clientMutationId }
}"#;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Edit,
    Delete,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Comment {
    action: Action,
    comment_id: String,
    revision: String,
    body: Option<String>,
}

impl Comment {
    fn prepare(&self, page: &Value, receipt: &str) -> Option<(&'static str, Value)> {
        let row = page["rows"]
            .as_array()?
            .iter()
            .skip(1)
            .find(|r| r["id"] == self.comment_id)?;
        if row["summary"]["revision"] != self.revision {
            return None;
        }
        let mut args = json!({"id":row["id"],"receipt":receipt});
        match self.action {
            Action::Edit if row["canUpdate"] == true => {
                let text = self.body.as_deref()?.trim();
                if text.is_empty()
                    || text.contains('\0')
                    || text.len() > 65536
                    || row["body"] == text
                {
                    return None;
                }
                args["body"] = json!(text);
                Some((EDIT, args))
            }
            Action::Delete if row["canDelete"] == true && self.body.is_none() => {
                Some((DELETE, args))
            }
            _ => None,
        }
    }
    fn acknowledged(&self, raw: &Value, receipt: &str) -> bool {
        let change = &raw["data"]["change"];
        if !confirmed(raw) || change["clientMutationId"] != receipt {
            return false;
        }
        match self.action {
            Action::Delete => true,
            Action::Edit => {
                let row = &change["issueComment"];
                row["id"] == self.comment_id
                    && row["viewerDidAuthor"] == true
                    && self
                        .body
                        .as_deref()
                        .is_some_and(|v| row["body"] == v.trim())
            }
        }
    }
}

#[tauri::command]
pub async fn repo_issue_change_comment<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    target: Target,
    change: Comment,
) -> Result<(), String> {
    let base = scope(&webview, &target, 1).await?;
    let _guard = CheckoutWrite::acquire(&base.0)?;
    let page = read(&target, &base.1).await?;
    let receipt = uuid::Uuid::new_v4().to_string();
    let (query, vars) = change.prepare(&page, &receipt).ok_or(CHANGED)?;
    if scope(&webview, &target, 1).await? != base {
        return Err(CHANGED.into());
    }
    let result = graphql(query, vars).await.map_err(|_| UNCONFIRMED)?;
    if !change.acknowledged(&result, &receipt) {
        return Err(UNCONFIRMED.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edit_rechecks_owner_body_and_receipt() {
        let (target, mut raw) = super::super::tests::fixture();
        let node = &mut raw["data"]["repository"]["issue"]["comments"]["nodes"][0];
        node["author"]["login"] = json!("me");
        node["viewerDidAuthor"] = json!(true);
        node["viewerCanUpdate"] = json!(true);
        let page = parse(&raw, &target).unwrap();
        let mut edit = Comment {
            action: Action::Edit,
            comment_id: "C_7".into(),
            revision: page["rows"][1]["summary"]["revision"]
                .as_str()
                .unwrap()
                .into(),
            body: Some("edited".into()),
        };
        let (query, args) = edit.prepare(&page, "one").unwrap();
        assert_eq!(query, EDIT);
        assert_eq!(args, json!({"id":"C_7","receipt":"one","body":"edited"}));
        let received = json!({"data":{"change":{"clientMutationId":"one","issueComment":{"id":"C_7","body":"edited","viewerDidAuthor":true}}}});
        assert!(edit.acknowledged(&received, "one"));
        assert!(!edit.acknowledged(&received, "wrong"));
        raw["data"]["repository"]["issue"]["comments"]["nodes"][0]["body"] = json!("other edit");
        assert!(edit
            .prepare(&parse(&raw, &target).unwrap(), "two")
            .is_none());
        edit.body = Some("comment".into());
        assert!(edit.prepare(&page, "three").is_none());
    }
    #[test]
    fn delete_requires_own_comment_and_current_permission() {
        let (target, mut raw) = super::super::tests::fixture();
        let node = &mut raw["data"]["repository"]["issue"]["comments"]["nodes"][0];
        node["author"]["login"] = json!("me");
        node["viewerCanDelete"] = json!(true);
        node["viewerDidAuthor"] = json!(true);
        let page = parse(&raw, &target).unwrap();
        let mut delete = Comment {
            action: Action::Delete,
            comment_id: "C_7".into(),
            revision: page["rows"][1]["summary"]["revision"]
                .as_str()
                .unwrap()
                .into(),
            body: None,
        };
        assert_eq!(delete.prepare(&page, "one").unwrap().0, DELETE);
        for field in ["viewerDidAuthor", "viewerCanDelete"] {
            let mut stale = raw.clone();
            stale["data"]["repository"]["issue"]["comments"]["nodes"][0][field] = json!(false);
            assert!(delete
                .prepare(&parse(&stale, &target).unwrap(), "two")
                .is_none());
        }
        delete.comment_id = "I_7".into();
        assert!(delete.prepare(&page, "three").is_none());
    }
}
