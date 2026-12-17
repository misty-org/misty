//! Orca 298e0587 src/main/github/project-view/project-view-discovery.ts.
//! MIT © 2026 Lovecast Inc. A bounded, on-demand lookup through the person's gh.
use super::*;

const OWNED: &str = r#"query {
  viewer {
    id login
    projectsV2(first:40) {
      pageInfo { hasNextPage }
      nodes {
        id number title url
        owner { __typename ... on Organization { login } ... on User { login } }
      }
    }
  }
}"#;

const ORGS: &str = r#"query {
  viewer {
    id login
    organizations(first:20) {
      pageInfo { hasNextPage }
      nodes {
        login
        projectsV2(first:20) {
          pageInfo { hasNextPage }
          nodes { id number title url }
        }
      }
    }
  }
}"#;

#[derive(Serialize)]
struct Summary {
    #[serde(skip)]
    id: String,
    title: String,
    url: String,
    owner: String,
    number: i32,
}

#[derive(Serialize)]
pub struct Directory {
    viewer: String,
    limited: bool,
    projects: Vec<Summary>,
}

fn identity(raw: &Value) -> Checked<(String, String)> {
    let v = &raw["viewer"];
    Ok((token(&v["id"])?, token(&v["login"])?))
}

impl Directory {
    fn add(&mut self, group: &Value, organization: Option<&str>) -> Checked<()> {
        let limit = if organization.is_some() { 20 } else { 40 };
        let rows = group["nodes"]
            .as_array()
            .filter(|a| a.len() <= limit)
            .ok_or(CHANGED)?;
        self.limited |= group["pageInfo"]["hasNextPage"].as_bool().ok_or(CHANGED)?;
        for row in rows {
            if row.is_null() {
                self.limited = true;
                continue;
            }
            let id = token(&row["id"])?;
            let title = text(&row["title"])?;
            let reference = Reference::parse(&text(&row["url"])?)?;
            let (owner, root) = if let Some(org) = organization {
                (org, "organization")
            } else {
                let root = match row["owner"]["__typename"].as_str() {
                    Some("User") => "user",
                    Some("Organization") => "organization",
                    _ => return Err(CHANGED.into()),
                };
                (row["owner"]["login"].as_str().ok_or(CHANGED)?, root)
            };
            if !reference.owner.eq_ignore_ascii_case(owner)
                || reference.root != root
                || reference.view.is_some()
                || row["number"] != reference.number
                || title.trim().is_empty()
            {
                return Err(CHANGED.into());
            }
            if let Some(prev) = self
                .projects
                .iter()
                .find(|v| v.id == id || v.url.eq_ignore_ascii_case(&reference.url))
            {
                if prev.id != id || !prev.url.eq_ignore_ascii_case(&reference.url) {
                    return Err(CHANGED.into());
                }
                continue;
            }
            self.projects.push(Summary {
                id,
                title,
                owner: reference.owner,
                number: reference.number,
                url: reference.url,
            });
        }
        Ok(())
    }
    fn collect(person: &Value, orgs: Option<&Value>) -> Checked<Self> {
        let account = identity(person)?;
        let mut out = Self {
            viewer: account.1.clone(),
            limited: orgs.is_none(),
            projects: vec![],
        };
        out.add(&person["viewer"]["projectsV2"], None)?;
        if let Some(data) = orgs {
            if identity(data)? != account {
                return Err(CHANGED.into());
            }
            let group = &data["viewer"]["organizations"];
            out.limited |= group["pageInfo"]["hasNextPage"].as_bool().ok_or(CHANGED)?;
            for org in group["nodes"]
                .as_array()
                .filter(|v| v.len() <= 20)
                .ok_or(CHANGED)?
            {
                if org.is_null() || org["projectsV2"].is_null() {
                    out.limited = true;
                    continue;
                }
                out.add(&org["projectsV2"], Some(&token(&org["login"])?))?;
            }
        }
        Ok(out)
    }
}
#[tauri::command]
pub async fn repo_github_discover_projects<R: tauri::Runtime>(
    webview: tauri::Webview<R>,
    account: String,
    remote: String,
) -> Checked<Directory> {
    verify(&webview, &account)?;
    if !target(&remote)?.starts_with("github.com/") {
        return Err(MISMATCH.into());
    }
    let person = wire::graphql(OWNED, json!({})).await?;
    verify(&webview, &account)?;
    let orgs = wire::graphql(ORGS, json!({})).await.ok();
    verify(&webview, &account)?;
    Directory::collect(&person, orgs.as_ref())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn data() -> (Value, Value) {
        let page = json!({"hasNextPage":false});
        let entry = json!({"id":"project_1","title":"Fixes","number":1,"url":"https://github.com/orgs/acme/projects/1","owner":{"__typename":"Organization","login":"acme"}});
        (
            json!({"viewer":{"id":"V","login":"me","projectsV2":{"pageInfo":page,"nodes":[entry]}}}),
            json!({"viewer":{"id":"V","login":"me","organizations":{"pageInfo":page,"nodes":[{"login":"acme","projectsV2":{"pageInfo":page,"nodes":[entry]}}]}}}),
        )
    }
    #[test]
    fn projects_are_deduplicated_and_partial_pages_keep_valid_entries() {
        let (me, orgs) = data();
        let result = Directory::collect(&me, Some(&orgs)).unwrap();
        assert!(!result.limited);
        assert_eq!(result.projects.len(), 1);
        let partial = Directory::collect(&me, None).unwrap();
        assert!(partial.limited);
        assert_eq!(partial.projects.len(), 1);
    }
    #[test]
    fn rejects_switched_viewers_foreign_links_and_inconsistent_owners() {
        let (mut me, mut orgs) = data();
        orgs["viewer"]["id"] = json!("other");
        assert!(Directory::collect(&me, Some(&orgs)).is_err());
        for url in [
            "https://github.com/orgs/other/projects/1",
            "https://github.com/orgs/acme/projects/8",
            "https://github.com.evil/orgs/acme/projects/1",
        ] {
            me["viewer"]["projectsV2"]["nodes"][0]["url"] = json!(url);
            assert!(Directory::collect(&me, None).is_err());
        }
    }
}
