//! T3 GitHubSourceControlProvider.createRepository and GitLabCli.createRepository.
//! Only the authenticated user's namespace. Never trust a CLI response to
//! supply a credential, command, destination host, or push URL.
use super::*;
use serde_json::{json, Value};

const SIGN_IN: &str = "Sign in to the provider CLI and refresh the publishing review.";

impl Provider {
    pub(super) fn host(self) -> &'static str {
        match self {
            Self::Github => "github.com",
            Self::Gitlab => "gitlab.com",
        }
    }
    fn create(self, name: &str, visibility: Visibility) -> (&'static str, Value) {
        match self {
            Self::Github => (
                "user/repos",
                json!({"name":name,"private":visibility==Visibility::Private,"auto_init":false}),
            ),
            Self::Gitlab => (
                "projects",
                json!({"name":name,"path":name,"visibility":visibility,"initialize_with_readme":false}),
            ),
        }
    }
    #[cfg(not(test))]
    async fn call(self, endpoint: &str, body: Option<Value>) -> Result<Value, String> {
        use crate::repository::forge::tracker::{cli_with_input, neutral_dir};
        let tool = match self {
            Self::Github => "gh",
            Self::Gitlab => "glab",
        };
        let mut args = vec!["api", "--hostname", self.host(), endpoint];
        let input = match body {
            Some(body) => {
                args.extend(["--method", "POST", "--input", "-"]);
                if self == Self::Gitlab {
                    args.extend(["--header", "Content-Type: application/json"]);
                }
                Some(serde_json::to_vec(&body).map_err(|_| SIGN_IN)?)
            }
            None => None,
        };
        let raw = cli_with_input(tool, &args, &neutral_dir()?, input)
            .await
            .map_err(|_| SIGN_IN)?;
        serde_json::from_str(&raw).map_err(|_| SIGN_IN.to_owned())
    }
    #[cfg(test)]
    async fn call(self, endpoint: &str, body: Option<Value>) -> Result<Value, String> {
        super::tests::request(self, endpoint, body)
    }
    pub(super) async fn viewer(self) -> Result<String, String> {
        let me = self.call("user", None).await?;
        let key = if self == Self::Github {
            "login"
        } else {
            "username"
        };
        let login = me[key].as_str().filter(|s| valid_slug(s)).ok_or(SIGN_IN)?;
        Ok(login.to_owned())
    }
}

impl Review {
    pub(super) async fn create_remote(&self, name: &str, visibility: Visibility) -> bool {
        let (endpoint, body) = self.provider.create(name, visibility);
        let Ok(data) = self.provider.call(endpoint, Some(body)).await else {
            return false;
        };
        self.created(&data, name, visibility)
    }
    fn created(&self, data: &Value, name: &str, visibility: Visibility) -> bool {
        let (path, html, safe) = match self.provider {
            Provider::Github => (
                "full_name",
                "html_url",
                data["private"] == (visibility == Visibility::Private)
                    && data["owner"]["login"] == self.viewer,
            ),
            Provider::Gitlab => (
                "path_with_namespace",
                "web_url",
                data["visibility"] == json!(visibility)
                    && data["namespace"]["kind"] == "user"
                    && data["namespace"]["full_path"] == self.viewer,
            ),
        };
        let slug = format!("{}/{name}", self.viewer);
        safe && data["id"].as_u64().is_some_and(|id| id > 0)
            && data[path] == slug
            && data[html] == format!("https://{}/{slug}", self.provider.host())
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn full_provider_identity_and_visibility_must_match() {
        for provider in [Provider::Github, Provider::Gitlab] {
            let gh = provider == Provider::Github;
            let spec = Review {
                provider,
                host: provider.host().into(),
                viewer: "alice".into(),
                branch: "trunk".into(),
                head: None,
            };
            for visibility in [Visibility::Private, Visibility::Public] {
                let (route, payload) = provider.create("code", visibility);
                let mut data = if gh {
                    assert_eq!(route, "user/repos");
                    assert_eq!(
                        payload,
                        json!({"name":"code","private":visibility==Visibility::Private,"auto_init":false})
                    );
                    json!({"id":1,"owner":{"login":"alice"},"full_name":"alice/code","html_url":"https://github.com/alice/code","private":payload["private"]})
                } else {
                    assert_eq!(route, "projects");
                    assert_eq!(
                        payload,
                        json!({"path":"code","name":"code","visibility":visibility,"initialize_with_readme":false})
                    );
                    json!({"id":1,"namespace":{"kind":"user","full_path":"alice"},"path_with_namespace":"alice/code","web_url":"https://gitlab.com/alice/code","visibility":visibility})
                };
                assert!(spec.created(&data, "code", visibility));
                assert!(!spec.created(&data, "other", visibility));
                assert!(!spec.created(
                    &data,
                    "code",
                    if visibility == Visibility::Private {
                        Visibility::Public
                    } else {
                        Visibility::Private
                    }
                ));
                data[if gh { "html_url" } else { "web_url" }] = json!("https://unrelated.invalid");
                assert!(!spec.created(&data, "code", visibility));
            }
        }
    }
}
