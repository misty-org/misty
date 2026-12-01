use std::collections::HashMap;

use super::super::{EngineCatalog, EngineModel};
use super::*;

struct CodexHome {
    _held: parking_lot::MutexGuard<'static, ()>,
    _dir: tempfile::TempDir,
    before: Option<std::ffi::OsString>,
    path: std::path::PathBuf,
}

impl CodexHome {
    fn new() -> Self {
        let held = crate::engines::support::paths::HOME_ENV_LOCK.lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let before = std::env::var_os("CODEX_HOME");
        std::env::set_var("CODEX_HOME", &path);
        Self {
            _held: held,
            _dir: dir,
            before,
            path,
        }
    }

    fn config(&self, text: &str) {
        std::fs::write(self.path.join("config.toml"), text).unwrap();
    }
}

impl Drop for CodexHome {
    fn drop(&mut self) {
        match self.before.take() {
            Some(value) => std::env::set_var("CODEX_HOME", value),
            None => std::env::remove_var("CODEX_HOME"),
        }
    }
}

fn catalog(ids: &[&str]) -> EngineCatalog {
    EngineCatalog {
        models: ids
            .iter()
            .map(|id| EngineModel {
                id: (*id).into(),
                name: None,
                description: None,
                provider: "codex".into(),
                context_window: None,
            })
            .collect(),
        details: HashMap::new(),
        authoritative: true,
    }
}

fn ids(catalog: &EngineCatalog) -> Vec<&str> {
    catalog
        .models
        .iter()
        .map(|model| model.id.as_str())
        .collect()
}

fn current(catalog: &EngineCatalog) -> Vec<&str> {
    catalog
        .details
        .iter()
        .filter(|(_, details)| details.current)
        .map(|(id, _)| id.as_str())
        .collect()
}

#[test]
fn the_model_codex_is_set_to_leads_the_list_and_is_marked_current() {
    let home = CodexHome::new();
    home.config("model = \"luna\"\n");
    assert_eq!(configured_default("codex").as_deref(), Some("luna"));
    assert_eq!(configured_default("claude"), None);
    let settled = settle("codex", catalog(&["sol", "terra", "luna", "mars"]));
    assert_eq!(ids(&settled), ["luna", "sol", "terra", "mars"]);
    assert_eq!(current(&settled), ["luna"]);
}

#[test]
fn a_set_model_codex_does_not_list_marks_its_first_instead() {
    let home = CodexHome::new();
    home.config("model = \"retired\"\n");
    let settled = settle("codex", catalog(&["sol", "terra"]));
    assert_eq!(ids(&settled), ["sol", "terra"]);
    assert_eq!(current(&settled), ["sol"]);
}

#[test]
fn nothing_is_marked_without_a_set_model_or_with_a_provider_of_its_own() {
    let home = CodexHome::new();
    let untouched = settle("codex", catalog(&["sol", "terra"]));
    assert_eq!(ids(&untouched), ["sol", "terra"]);
    assert!(current(&untouched).is_empty());

    home.config("model = \"terra\"\nmodel_provider = \"ollama\"\n");
    assert_eq!(configured_default("codex"), None);
    assert!(current(&settle("codex", catalog(&["sol", "terra"]))).is_empty());

    home.config("model = \"  \"\n");
    assert_eq!(configured_default("codex"), None);
    home.config("model = [broken");
    assert_eq!(configured_default("codex"), None);

    home.config("model = \"terra\"\n");
    let empty = settle("codex", catalog(&[]));
    assert!(empty.models.is_empty());
    assert!(current(&empty).is_empty());
}

#[tokio::test]
async fn a_run_falls_back_to_a_listed_model_only_when_the_set_one_is_gone() {
    let home = CodexHome::new();
    assert_eq!(model_for_run("claude").await, None);
    assert_eq!(model_for_run("codex").await, None, "no model set");

    home.config("model = \"retired\"\n");
    settle("codex", catalog(&["sol", "terra"]));
    assert_eq!(model_for_run("codex").await.as_deref(), Some("sol"));

    home.config("model = \"terra\"\n");
    assert_eq!(model_for_run("codex").await, None, "the set one is listed");
}
