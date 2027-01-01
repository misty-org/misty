use super::*;
use crate::starts::modes::{offered, ModeKind};
use crate::starts::Engine;
use crate::starts::{engine_by_id, SendRequest};
use serde_json::json;

const SKIP_FLAGS: &[&str] = &[
    "--dangerously-skip-permissions",
    "--dangerously-bypass-approvals-and-sandbox",
    "-y",
    "--yolo",
    "--always-approve",
    "--auto-approve",
    "bypass_permissions",
    "--plan-yolo",
];

fn request(permission: &str) -> SendRequest {
    SendRequest {
        permission: Some(permission.into()),
        ..SendRequest::for_test(std::env::temp_dir(), "hello")
    }
}

fn argv(engine: &dyn Engine, permission: &str) -> Option<Vec<String>> {
    let req = request(permission);
    let built = if engine.drives_own_transport() {
        engine.host_command(&req, engine.id())
    } else {
        engine.build_command(&req, engine.id())
    }
    .ok()?;
    let command = built.command.as_std();
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    for path in built.cleanup_files {
        let _ = std::fs::remove_file(path);
    }
    Some(args)
}

fn launch(engine: &dyn Engine, id: &str) -> Result<&'static str, String> {
    launch_for(
        engine,
        &json!({ "engine": { "id": engine.id() }, "engine_mode": id }),
    )
}

#[test]
fn gemini_supervised_only_rejects_legacy_escalation_and_plan() {
    let adapter = engine_by_id("gemini").unwrap();
    assert_eq!(launch(adapter.as_ref(), "default"), Ok("manual"));
    for mode in ["plan", "auto", "accept-edits", "bypass", "unknown"] {
        assert!(launch(adapter.as_ref(), mode).is_err());
        assert!(launch_for(adapter.as_ref(), &json!({"permission_mode":mode})).is_err());
    }
    assert!(launch_for(
        adapter.as_ref(),
        &json!({
            "conversation_id":"one", "engine_mode":"default", "collaboration_mode":"plan"
        })
    )
    .is_err());
}

#[test]
fn only_a_no_asking_mode_passes_an_engines_skip_permissions_flag() {
    for id in crate::starts::config::engine_support::config::ENGINES {
        let engine = engine_by_id(id).expect("known engine");
        for mode in offered(engine.as_ref()) {
            let level = launch(engine.as_ref(), mode.id).expect("an offered mode launches");
            assert_eq!(level, mode.launch, "{id} {}", mode.id);
            if mode.kind != ModeKind::NoAsking {
                assert_ne!(level, "bypass", "{id} {}", mode.id);
            }
            let Some(args) = argv(engine.as_ref(), level) else {
                continue;
            };
            let skipped = args.iter().any(|arg| SKIP_FLAGS.contains(&arg.as_str()));
            if mode.kind != ModeKind::NoAsking {
                assert!(!skipped, "{id} in {} passed a skip flag: {args:?}", mode.id);
            }
        }
    }
}

const FOLDER_SANDBOXED: &[&str] = &["claude", "agy", "grok", "codex"];

#[test]
fn only_an_engine_with_a_folder_sandbox_lists_a_no_asking_mode() {
    for id in crate::starts::config::engine_support::config::ENGINES {
        let engine = engine_by_id(id).unwrap();
        let lists = engine
            .modes()
            .iter()
            .any(|mode| mode.kind == ModeKind::NoAsking);
        assert_eq!(lists, FOLDER_SANDBOXED.contains(&id), "{id}");
        let offers = offered(engine.as_ref())
            .iter()
            .any(|mode| mode.kind == ModeKind::NoAsking);
        assert_eq!(offers, lists && engine.folder_sandbox(), "{id}");
    }
    let claude = engine_by_id("claude").unwrap();
    assert_eq!(claude.folder_sandbox(), cfg!(target_os = "macos"));
    for id in ["agy", "grok", "codex"] {
        let engine = engine_by_id(id).unwrap();
        assert_eq!(engine.folder_sandbox(), cfg!(target_os = "macos"), "{id}");
    }
}

#[test]
fn unconfined_acp_launchers_never_offer_or_resolve_bypass() {
    for id in [
        "opencode",
        "cursor",
        "kiro",
        "pi",
        "muse",
        "fx",
        "gemini",
        "copilot",
        "droid",
        "qwen-code",
        "kimi",
        "goose",
        "codebuddy",
        "omp",
        "cline",
        "kilo",
        "devin",
        "hermes",
        "aug",
        "mimo-code",
        "dsh",
        "qoder-cn",
        "opencode2",
        "crush",
        "minimax-code",
        "ante",
        "autohand",
        "command-code",
        "mistral-vibe",
        "qoder",
    ] {
        let engine = engine_by_id(id).unwrap();
        assert!(!engine.folder_sandbox(), "{id}");
        assert!(!engine.supported_permissions().contains(&"bypass"), "{id}");
        assert_ne!(engine.resolve_permission(Some("bypass")), "bypass", "{id}");
        assert!(launch(engine.as_ref(), "auto").is_err(), "{id}");
    }
}

#[test]
fn a_no_asking_mode_skips_asks_only_inside_the_engines_sandbox() {
    let engine = engine_by_id("claude").unwrap();
    let Ok(level) = launch(engine.as_ref(), "bypassPermissions") else {
        assert!(!engine.folder_sandbox());
        return;
    };
    let args = argv(engine.as_ref(), level).unwrap();
    for flag in ["--dangerously-skip-permissions", "--settings"] {
        assert!(args.contains(&flag.to_string()), "{args:?}");
    }
}

#[test]
fn a_mode_the_engine_does_not_list_is_refused() {
    let claude = engine_by_id("claude").unwrap();
    assert!(launch(claude.as_ref(), "yolo").is_err());
    assert!(launch(claude.as_ref(), "auto").is_err());
    let codex = engine_by_id("codex").unwrap();
    assert!(launch(codex.as_ref(), "yolo").is_err());
    assert_eq!(launch(codex.as_ref(), "plan"), Ok("plan"));
}

#[test]
fn an_old_request_maps_to_the_engines_closest_mode() {
    let claude = engine_by_id("claude").unwrap();
    let old = |body: serde_json::Value| launch_for(claude.as_ref(), &body);
    assert_eq!(old(json!({ "permission_mode": "ask" })), Ok("manual"));
    assert_eq!(old(json!({ "permission_mode": "auto" })), Ok("auto"));
    assert_eq!(
        old(
            json!({ "permission_mode": "auto", "collaboration_mode": "plan", "conversation_id": "c" })
        ),
        Ok("plan")
    );
    let bypass = old(json!({ "permission_mode": "bypass" }));
    assert_eq!(
        bypass,
        Ok(if claude.folder_sandbox() {
            "bypass"
        } else {
            "auto"
        })
    );
    let codex = engine_by_id("codex").unwrap();
    assert_eq!(
        launch_for(codex.as_ref(), &json!({ "permission_mode": "auto" })),
        Ok("auto")
    );
    let agy = engine_by_id("agy").unwrap();
    assert_eq!(
        launch_for(agy.as_ref(), &json!({ "permission_mode": "ask" })),
        Ok("manual")
    );
}

#[test]
fn every_engine_offers_a_mode_with_one_kind_each_label() {
    for id in crate::starts::config::engine_support::config::ENGINES {
        let engine = engine_by_id(id).unwrap();
        let modes = offered(engine.as_ref());
        assert!(!modes.is_empty(), "{id}");
        for (index, mode) in modes.iter().enumerate() {
            assert!(!mode.label.is_empty() && !mode.id.is_empty(), "{id}");
            assert!(
                modes[..index]
                    .iter()
                    .all(|earlier| earlier.id != mode.id && earlier.launch != mode.launch),
                "{id}: {} repeats an id or launch level",
                mode.id
            );
            let rest: String = mode.label.chars().skip(1).collect();
            assert!(
                mode.label == mode.label.to_uppercase() || rest == rest.to_lowercase(),
                "{id}: {}",
                mode.label
            );
        }
    }
}

#[test]
fn claude_bypass_settings_hold_it_to_the_folder() {
    let claude = engine_by_id("claude").unwrap();
    let Ok(level) = launch_for(
        claude.as_ref(),
        &json!({ "engine_mode": "bypassPermissions" }),
    ) else {
        return;
    };
    let mut req = request(level);
    req.additional_dirs = vec!["/data/shared".into()];
    let built = claude.build_command(&req, "claude").unwrap();
    let args: Vec<String> = built
        .command
        .as_std()
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let at = args.iter().position(|arg| arg == "--settings").unwrap();
    let settings: serde_json::Value = serde_json::from_str(&args[at + 1]).unwrap();
    assert_eq!(settings["sandbox"]["enabled"], true);
    assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
    assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);
    assert_eq!(
        settings["sandbox"]["filesystem"]["allowWrite"],
        serde_json::json!(["/data/shared"])
    );
    assert_eq!(
        settings["permissions"]["blockWritesOutsideWorkingDirectories"],
        true
    );
    assert!(args.windows(2).any(|w| w == ["--add-dir", "/data/shared"]));
}
