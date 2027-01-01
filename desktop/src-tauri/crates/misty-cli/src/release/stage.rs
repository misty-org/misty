use anyhow::Result;
use serde_json::Value;

use crate::{process::CommandSpec, workspace::Workspace};

use super::{build, model::PUBLIC_REPOSITORY, state};

#[derive(Debug, PartialEq, Eq)]
pub enum Stage {
    NotStarted,
    Draft {
        here: Vec<String>,
        elsewhere: Vec<String>,
    },
    Published,
}

pub fn stage(workspace: &Workspace, version: &str) -> Result<Stage> {
    let tag = format!("misty-v{version}");
    let Ok(view) = CommandSpec::new("gh")
        .args(["release", "view", &tag, "--repo", PUBLIC_REPOSITORY])
        .args(["--json", "isDraft,assets"])
        .capture(&workspace.misty)
    else {
        return Ok(Stage::NotStarted);
    };
    let view: Value = serde_json::from_str(&view)?;
    if view["isDraft"] != Value::Bool(true) {
        return Ok(Stage::Published);
    }
    let manifest = state::load_manifest(workspace, version, true)?;
    Ok(draft_stage(
        &view,
        &manifest.platforms,
        build::current_platforms().unwrap_or_default(),
    ))
}

fn draft_stage(view: &Value, platforms: &[String], local: &[&str]) -> Stage {
    let uploaded = |platform: &String| {
        let name = format!("release-{platform}.json");
        view["assets"]
            .as_array()
            .is_some_and(|assets| assets.iter().any(|asset| asset["name"] == name.as_str()))
    };
    let (here, elsewhere) = platforms
        .iter()
        .filter(|platform| !uploaded(platform))
        .cloned()
        .partition(|platform| local.contains(&platform.as_str()));
    Stage::Draft { here, elsewhere }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_draft_offers_what_this_computer_can_build_then_points_elsewhere() {
        let platforms = ["macos-aarch64".to_owned(), "windows-x86_64".to_owned()];
        let view = json!({ "assets": [{ "name": "misty-release-manifest.json" }] });
        assert_eq!(
            draft_stage(&view, &platforms, &["macos-aarch64"]),
            Stage::Draft {
                here: vec!["macos-aarch64".into()],
                elsewhere: vec!["windows-x86_64".into()],
            }
        );
        let view = json!({ "assets": [{ "name": "release-macos-aarch64.json" }] });
        assert_eq!(
            draft_stage(&view, &platforms, &["macos-aarch64"]),
            Stage::Draft {
                here: vec![],
                elsewhere: vec!["windows-x86_64".into()],
            }
        );
    }

    #[test]
    fn a_draft_with_every_system_uploaded_is_ready_to_publish() {
        let view = json!({ "assets": [{ "name": "release-windows-x86_64.json" }] });
        assert_eq!(
            draft_stage(&view, &["windows-x86_64".to_owned()], &["windows-x86_64"]),
            Stage::Draft {
                here: vec![],
                elsewhere: vec![],
            }
        );
    }

    #[test]
    fn a_release_is_not_started_published_or_a_draft() {
        let app = crate::release::tests::app("1.2.3");
        app.fake.fail("gh-release-view", 1);
        assert_eq!(stage(&app.workspace, "1.2.3").unwrap(), Stage::NotStarted);
        app.fake.fail("gh-release-view", 0);
        app.fake.answer("gh-release-view", r#"{"isDraft":false}"#);
        assert_eq!(stage(&app.workspace, "1.2.3").unwrap(), Stage::Published);
        app.fake
            .answer("gh-release-view", r#"{"isDraft":true,"assets":[]}"#);
        let host = crate::release::tests::host_platform();
        app.save_manifest(&app.manifest("1.2.3", &[host]));
        assert_eq!(
            stage(&app.workspace, "1.2.3").unwrap(),
            Stage::Draft {
                here: vec![host.to_owned()],
                elsewhere: vec![],
            }
        );
        app.fake.answer("gh-release-view", "not json");
        assert!(stage(&app.workspace, "1.2.3").is_err());
    }
}
