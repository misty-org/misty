//! Adapted from T3 Code PullRequestService.updateComment. MIT © 2026 T3 Tools Inc.
use super::*;
const SAVE: &str = r#"mutation($id:ID!,$body:String!){
  updatePullRequestReviewComment(input:{pullRequestReviewCommentId:$id,body:$body}){
    pullRequestReviewComment{id body viewerDidAuthor}
  }
}"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edit {
    thread_id: String,
    comment_id: String,
    revision: String,
    body: String,
}

impl Edit {
    fn prepare(&self, raw: &Value, t: &Target) -> Result<Value, String> {
        let (row, meta) =
            reviewed_comment(raw, t, &self.thread_id, &self.comment_id, &self.revision)?;
        let body = self.body.trim();
        if !raw["errors"].is_null()
            || meta["canUpdate"] != true
            || body.is_empty()
            || body.len() > 65536
            || body.contains('\0')
            || row["body"] == body
        {
            return Err(CHANGED.into());
        }
        Ok(json!({"id":node(&row["id"]).ok_or(CHANGED)?,"body":body}))
    }
}
#[tauri::command]
pub async fn repo_pr_edit_comment<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    folder: String,
    account: String,
    remote: String,
    target: Target,
    change: Edit,
) -> Result<(), String> {
    check_target(&target)?;
    let slug = github_slug(&target)?;
    let (owner, name) = slug.split_once('/').ok_or(CHANGED)?;
    let origin = format!("github.com/{slug}");
    let root = crate::project::workspace_folder(&webview, &account, &folder).await?;
    let _guard = CheckoutWrite::acquire(&root)?;
    if !tracker::origin(&root, Some(&remote))?.eq_ignore_ascii_case(&origin) {
        return Err(CHANGED.into());
    }
    let response = graphql(
        THREADS.strip_prefix("query=").ok_or(CHANGED)?,
        json!({"owner":owner,"repo":name,"pr":target.number,"cursor":target.cursor}),
    )
    .await?;
    let vars = change.prepare(&response, &target)?;
    if crate::project::workspace_folder(&webview, &account, &folder).await? != root
        || !tracker::origin(&root, Some(&remote))?.eq_ignore_ascii_case(&origin)
    {
        return Err(CHANGED.into());
    }
    let unknown = "Couldn’t confirm the edit. Check the comment before retrying.";
    let result = graphql(SAVE, vars.clone()).await.map_err(|_| unknown)?;
    let row = &result["data"]["updatePullRequestReviewComment"]["pullRequestReviewComment"];
    if !result["errors"].is_null()
        || row["viewerDidAuthor"] != true
        || row["id"] != vars["id"]
        || row["body"] != vars["body"]
    {
        return Err(unknown.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_own_review_note_exact_version_and_update_permission() {
        let mut raw = super::super::tests::fixture();
        let target = super::super::tests::target();
        let path = "/data/repository/pullRequest/reviewThreads/nodes/0/comments/nodes/0";
        let row = raw.pointer_mut(path).unwrap();
        row["author"] = json!({"login":"lee"});
        row["viewerDidAuthor"] = json!(true);
        row["viewerCanUpdate"] = json!(true);
        let page = read_page(&raw, &target).unwrap();
        let edit = Edit {
            body: "updated".into(),
            thread_id: "thread-A".into(),
            comment_id: "9".into(),
            revision: page["threads"][0]["comments"][0]["reactions"]["revision"]
                .as_str()
                .unwrap()
                .into(),
        };
        assert_eq!(
            edit.prepare(&raw, &target).unwrap(),
            json!({"id":"node-9","body":"updated"})
        );
        for (field, value) in [
            ("viewerCanUpdate", json!(false)),
            ("viewerDidAuthor", json!(false)),
            ("body", json!("new text")),
            ("author", json!({"login":"other"})),
        ] {
            let mut changed = raw.clone();
            changed.pointer_mut(path).unwrap()[field] = value;
            assert!(edit.prepare(&changed, &target).is_err());
        }
        raw["data"]["repository"]["pullRequest"]["headRefOid"] = json!("b".repeat(40));
        assert!(edit.prepare(&raw, &target).is_err());
    }
}
