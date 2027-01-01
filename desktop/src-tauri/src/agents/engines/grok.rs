#[cfg(test)]
pub(crate) use misty_agents::starts::grok::*;

#[cfg(test)]
mod channel_tests {
    use super::*;
    use crate::engines::BuiltCommand;
    use std::path::{Path, PathBuf};

    fn built() -> BuiltCommand {
        BuiltCommand {
            command: tokio::process::Command::new("grok"),
            cleanup_files: Vec::new(),
        }
    }

    fn env_path(built: &BuiltCommand, key: &str) -> PathBuf {
        built
            .command
            .as_std()
            .get_envs()
            .find(|(name, _)| *name == key)
            .and_then(|(_, value)| value)
            .map(PathBuf::from)
            .unwrap()
    }

    #[test]
    fn concurrent_channels_isolate_cli_config_saves_and_keep_native_files() {
        let directory =
            std::env::temp_dir().join(format!("misty-grok-channel-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let config = directory.join("config.toml");
        let auth = directory.join("auth.json");
        let original = "# keep this comment\n[models]\ndefault = \"native-model\"\n[model.selected-model]\napi_key = \"old-key\"\nenv_key = \"OLD_KEY\"\nbase_url = \"https://old.example\"\ncontext_window = 200000\n";
        std::fs::write(&config, original).unwrap();
        std::fs::write(&auth, "native-auth").unwrap();
        std::fs::create_dir_all(directory.join("sessions")).unwrap();
        std::fs::write(directory.join("sessions/keep.jsonl"), "history").unwrap();
        std::fs::write(directory.join("requirements.toml"), "policy = true").unwrap();
        let mut a = built();
        let mut b = built();
        for (built, key, base) in [
            (&mut a, "key-a", "https://a.example"),
            (&mut b, "key-b", "https://b.example"),
        ] {
            let provider =
                serde_json::json!({"apiKey":key,"baseUrl":base,"model":"channel-default"});
            stage_channel(
                built,
                &provider,
                Some("selected-model"),
                &directory,
                &directory.join("staging"),
            )
            .unwrap();
            let staged_path = env_path(built, "GROK_HOME").join("config.toml");
            assert_ne!(staged_path, config);
            let staged: toml::Value =
                toml::from_str(&std::fs::read_to_string(&staged_path).unwrap()).unwrap();
            assert_eq!(staged["models"]["default"].as_str(), Some("selected-model"));
            assert_eq!(
                staged["model"]["selected-model"]["api_key"].as_str(),
                Some(key)
            );
            assert_eq!(
                staged["model"]["selected-model"]["base_url"].as_str(),
                Some(base)
            );
            assert!(staged["model"]["selected-model"].get("env_key").is_none());
            assert_eq!(
                staged["model"]["selected-model"]["context_window"].as_integer(),
                Some(200000)
            );
            assert_eq!(staged["endpoints"]["models_base_url"].as_str(), Some(base));
            assert_eq!(
                std::fs::read_to_string(env_path(built, "GROK_HOME").join("auth.json")).unwrap(),
                "native-auth"
            );
            let home = env_path(built, "GROK_HOME");
            assert_eq!(
                std::fs::read_to_string(home.join("requirements.toml")).unwrap(),
                "policy = true"
            );
            assert_eq!(
                std::fs::read_to_string(home.join("sessions/keep.jsonl")).unwrap(),
                "history"
            );
            std::fs::write(home.join("sessions/new.jsonl"), "new history").unwrap();
            std::fs::write(&staged_path, "rewritten by CLI").unwrap();
            std::fs::write(
                env_path(built, "GROK_HOME").join("auth.json"),
                "updated-auth",
            )
            .unwrap();
            std::fs::write(staged_path.with_extension("tmp"), "temporary secret").unwrap();
        }
        let a_path = env_path(&a, "GROK_HOME").join("config.toml");
        let b_path = env_path(&b, "GROK_HOME").join("config.toml");
        assert_ne!(a_path, b_path);
        super::super::cleanup_staged_files(&a.cleanup_files);
        assert!(!a_path.parent().unwrap().exists());
        assert!(b_path.exists());
        super::super::cleanup_staged_files(&b.cleanup_files);
        assert_eq!(
            std::fs::read_to_string(directory.join("sessions/keep.jsonl")).unwrap(),
            "history"
        );
        assert_eq!(
            std::fs::read_to_string(directory.join("sessions/new.jsonl")).unwrap(),
            "new history"
        );
        assert_eq!(std::fs::read_to_string(config).unwrap(), original);
        assert_eq!(std::fs::read_to_string(auth).unwrap(), "native-auth");
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn staging_never_follows_symlinks_outside_the_native_home() {
        let directory =
            std::env::temp_dir().join(format!("misty-grok-symlink-test-{}", uuid::Uuid::new_v4()));
        let outside = directory.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "secret").unwrap();
        let native = directory.join("native");
        std::fs::create_dir_all(native.join("skills")).unwrap();
        std::fs::write(native.join("skills/real.txt"), "real").unwrap();
        std::fs::write(native.join("config.toml"), "[models]\ndefault = \"m\"\n").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), native.join("linked-secret"))
            .unwrap();
        std::os::unix::fs::symlink(&outside, native.join("skills/linked-dir")).unwrap();
        let mut built = built();
        stage_channel(
            &mut built,
            &serde_json::json!({}),
            None,
            &native,
            &directory.join("staging"),
        )
        .unwrap();
        let home = env_path(&built, "GROK_HOME");
        assert!(!home.join("linked-secret").exists());
        assert!(!home.join("skills/linked-dir").exists());
        assert_eq!(
            std::fs::read_to_string(home.join("skills/real.txt")).unwrap(),
            "real"
        );
        super::super::cleanup_staged_files(&built.cleanup_files);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn invalid_native_config_fails_before_staging() {
        let directory =
            std::env::temp_dir().join(format!("misty-grok-invalid-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let config = directory.join("config.toml");
        std::fs::write(&config, "endpoints = 1").unwrap();
        let mut built = built();
        assert!(stage_channel(
            &mut built,
            &serde_json::json!({}),
            None,
            &directory,
            &directory.join("staging")
        )
        .is_err());
        assert!(built.cleanup_files.is_empty());
        assert!(!Path::new(&directory.join("staging")).exists());
        assert_eq!(std::fs::read_to_string(config).unwrap(), "endpoints = 1");
        std::fs::remove_dir_all(directory).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engines::BuiltCommand;
    use crate::engines::Engine;
    use crate::engines::SendRequest;

    #[test]
    fn host_command_passes_effort_flag() {
        let req = SendRequest {
            session_id: Some("s1".into()),
            model: Some("grok-3".into()),
            effort: Some("high".into()),
            permission: Some("bypass".into()),
            ..SendRequest::for_test("/tmp", "hi")
        };
        let built = GrokEngine.host_command(&req, "grok").unwrap();
        let args: Vec<String> = built
            .command
            .as_std()
            .get_args()
            .map(|a| a.to_string_lossy().to_string())
            .collect();
        assert!(args.windows(2).any(|w| w == ["--effort", "high"]));
        assert!(built
            .command
            .as_std()
            .get_envs()
            .any(|(key, value)| key == "GROK_MEMORY" && value == Some(std::ffi::OsStr::new("0"))));
        let leader = args.iter().position(|a| a == "--no-leader");
        assert!(leader.is_some_and(|at| Some(at) < args.iter().position(|a| a == "stdio")));
        let denied: Vec<_> = args
            .windows(2)
            .filter(|w| w[0] == "--deny")
            .map(|w| w[1].clone())
            .collect();
        assert!(denied
            .iter()
            .any(|rule| rule.contains("/.grok/sessions/**")));
        assert!(denied
            .iter()
            .all(|rule| rule.starts_with("Read(") || rule.starts_with("Edit(")));
        // Grok takes one slash for the top of the drive, where Claude Code takes two.
        assert!(!denied.iter().any(|rule| rule.contains("(//")));
        assert!(args.iter().rposition(|a| a == "--deny") < args.iter().position(|a| a == "agent"));
        let sandboxed = built.command.as_std().get_envs().any(|(key, value)| {
            key == "GROK_SANDBOX" && value == Some(std::ffi::OsStr::new("workspace"))
        });
        if GrokEngine.folder_sandbox() {
            assert!(args.contains(&"--always-approve".to_string()), "{args:?}");
            assert!(sandboxed);
            assert!(
                args.iter().position(|a| a == "--always-approve")
                    < args.iter().position(|a| a == "stdio")
            );
        } else {
            assert!(!args.contains(&"--always-approve".to_string()), "{args:?}");
            assert!(!sandboxed);
        }
    }
}
