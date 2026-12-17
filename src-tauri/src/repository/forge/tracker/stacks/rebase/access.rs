//! T3 stackActions.graphql. Read each layer's head repository and viewer
//! permissions together with the currently checked-out target's base.
use super::*;
use serde_json::json;
const DENIED: &str =
    "Check write access, active auto-merges and the repository for every open layer.";
const QUERY: &str = r#"query PullRequestBranchAccess($owner:String!, $name:String!, $base:String!) {
  viewer { login }
  repository(owner:$owner,name:$name) {
    nameWithOwner
    ref(qualifiedName:$base) { target { oid } }
    LAYERS
  }
}"#;
const FIELDS: &str = r#"{ number state headRefName headRefOid
    autoMergeRequest { enabledAt }
    headRepository { viewerPermission nameWithOwner }
}"#;
fn query(group: &[Layer]) -> String {
    let fields = group
        .iter()
        .map(|l| {
            format!(
                "pr{}: pullRequest(number:{}) {}",
                l.number, l.number, FIELDS
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    QUERY.replace("LAYERS", &fields)
}

fn checked(data: &Value, repo: &str, viewer: &str, group: &[Layer]) -> Result<String, String> {
    let same = |v: &Value| {
        v["nameWithOwner"]
            .as_str()
            .is_some_and(|n| n.eq_ignore_ascii_case(repo))
    };
    let source = &data["repository"];
    if data["viewer"]["login"] != viewer || !same(source) {
        return Err(CHANGED.into());
    }
    for layer in group {
        let pr = &source[format!("pr{}", layer.number)];
        if pr["number"] != layer.number
            || pr["state"] != "OPEN"
            || pr["headRefName"] != layer.head_branch
            || pr["headRefOid"] != layer.head_sha
        {
            return Err(CHANGED.into());
        }
        let head = &pr["headRepository"];
        if !same(head)
            || !matches!(
                head["viewerPermission"].as_str(),
                Some("ADMIN" | "MAINTAIN" | "WRITE")
            )
            || pr.get("autoMergeRequest") != Some(&Value::Null)
        {
            return Err(DENIED.into());
        }
    }
    wire::head(&source["ref"]["target"]["oid"]).map_err(str::to_owned)
}
pub(super) async fn verify(repo: &str, stack: &Stack) -> Result<String, String> {
    let (owner, name) = repo.split_once('/').ok_or(CHANGED)?;
    let mut base = None;
    for group in open_layers(stack)?.chunks(20) {
        let vars = json!({"owner":owner,"name":name,"base":format!("refs/heads/{}",stack.base)});
        let response = super::super::super::graphql::execute(&query(group), vars).await?;
        let oid = checked(&response, repo, &stack.viewer, group)?;
        if base
            .replace(oid.clone())
            .is_some_and(|previous| previous != oid)
        {
            return Err(CHANGED.into());
        }
    }
    base.ok_or_else(|| CHANGED.to_owned())
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn checks_each_head_permission_viewer_and_automatic_merge() {
        let mut group = vec![Layer {
            number: 3,
            head_branch: "feature".into(),
            head_sha: "f".repeat(40),
            is_draft: true,
            state: "open".into(),
            title: "test".into(),
        }];
        let mut data = json!({"viewer":{"login":"sam"},"repository":{"nameWithOwner":"a/b","ref":{"target":{"oid":"a".repeat(40)}},"pr3":{"number":3,"state":"OPEN","headRefName":"feature","headRefOid":"f".repeat(40),"autoMergeRequest":null,"headRepository":{"viewerPermission":"WRITE","nameWithOwner":"a/B"}}}});
        assert_eq!(
            checked(&data, "a/b", "sam", &group).unwrap(),
            "a".repeat(40)
        );
        assert!(checked(&data, "a/b", "sue", &group).is_err());
        for (key, v) in [
            ("headRefName", json!("else")),
            ("headRefOid", json!("1".repeat(40))),
            ("autoMergeRequest", json!({})),
            (
                "headRepository",
                json!({"nameWithOwner":"a/b","viewerPermission":"READ"}),
            ),
            (
                "headRepository",
                json!({"nameWithOwner":"z/b","viewerPermission":"ADMIN"}),
            ),
        ] {
            let mut other = data.clone();
            other["repository"]["pr3"][key] = v;
            assert!(checked(&other, "a/b", "sam", &group).is_err());
        }
        group.push(Layer {
            number: 4,
            ..group[0].clone()
        });
        assert!(checked(&data, "a/b", "sam", &group).is_err());
        data["repository"]["pr4"] = data["repository"]["pr3"].clone();
        data["repository"]["pr4"]["number"] = json!(4);
        assert!(checked(&data, "a/b", "sam", &group).is_ok());
    }
}
