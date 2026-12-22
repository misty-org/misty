use crate::browser::app_windows;

pub fn allows(label: &str) -> bool {
    app_windows::is_app_window(label)
}

pub fn allows_command(label: &str, command: &str) -> bool {
    if allows(label) {
        return true;
    }
    (label == "misty-desktop-copilot"
        || label == crate::computer_use::rich_card::LABEL
        || crate::computer_use::annotations::is_annotation_label(label))
        && (command.starts_with("computer_use_") || command.starts_with("voice_whisper_server_"))
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    const ACTIONS: &str = include_str!("../../../permissions/actions/actions.toml");
    const APP_COMMANDS: &[&str] = include!("../../../permissions/app_commands.in");
    const COMMAND_TABLES: [&str; 2] = [
        include_str!("../handlers.rs"),
        include_str!("../handlers/more_commands.rs"),
    ];
    const CAPABILITIES: [&str; 4] = [
        include_str!("../../../capabilities/default.json"),
        include_str!("../../../capabilities/person-window-actions.json"),
        include_str!("../../../capabilities/web_api.json"),
        include_str!("../../../capabilities/plugin_bridge.json"),
    ];

    fn capability(identifier: &str) -> serde_json::Value {
        CAPABILITIES
            .iter()
            .map(|raw| serde_json::from_str::<serde_json::Value>(raw).unwrap())
            .find(|capability| capability["identifier"] == identifier)
            .unwrap_or_else(|| panic!("no capability {identifier}"))
    }

    fn action_sets() -> BTreeMap<String, Vec<String>> {
        let mut sets = BTreeMap::new();
        let mut current = String::new();
        for line in ACTIONS.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix("identifier = \"") {
                current = name.trim_end_matches('"').to_owned();
                sets.insert(current.clone(), Vec::new());
            } else if let Some(permission) = line.strip_prefix("\"allow-") {
                let permission = permission.trim_end_matches(['"', ',']).replace('-', "_");
                sets.get_mut(&current).unwrap().push(permission);
            }
        }
        sets
    }

    fn commands_for(identifier: &str) -> BTreeSet<String> {
        let sets = action_sets();
        capability(identifier)["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|permission| permission.as_str())
            .filter_map(|permission| sets.get(permission))
            .flatten()
            .cloned()
            .collect()
    }

    fn table_commands() -> BTreeSet<String> {
        let mut commands = BTreeSet::new();
        for table in COMMAND_TABLES {
            for line in table.lines().map(str::trim) {
                let Some(path) = line.strip_suffix(',') else {
                    continue;
                };
                if path.contains("::")
                    && path
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
                {
                    commands.insert(path.rsplit("::").next().unwrap().to_owned());
                }
            }
        }
        commands
    }

    #[test]
    fn every_command_is_listed_and_in_exactly_one_action_set() {
        let listed: BTreeSet<String> = APP_COMMANDS.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(
            table_commands(),
            listed,
            "permissions/app_commands.in and the command table differ"
        );
        let mut seen = BTreeSet::new();
        for (set, commands) in action_sets() {
            for command in commands {
                assert!(
                    listed.contains(&command),
                    "{set} names unknown command {command}"
                );
                assert!(
                    seen.insert(command.clone()),
                    "{command} is in two action sets"
                );
            }
        }
        assert_eq!(seen, listed, "some commands are in no action set");
    }

    #[test]
    fn a_persons_window_can_do_everything_on_the_list() {
        let listed: BTreeSet<String> = APP_COMMANDS.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(commands_for("person-window-actions"), listed);
    }

    #[test]
    fn labels_must_be_exact() {
        assert!(allows("window-1"), "window-1");
        for label in [
            "window-1-spoof",
            "incognito-1",
            "misty-cursor-controls",
            "misty-cursor-",
            "misty-cursor-spoof",
            "misty-browser-a",
            "misty-popup-01951d32-40ac-7000-8000-000000000001",
            "browser-a",
            "render-control",
            "misty-agent-01951d32-40ac-7000-8000-000000000001",
            "misty-main",
            "space-personal",
        ] {
            assert!(!allows(label), "{label}");
        }
        assert!(allows_command("misty-desktop-copilot", "computer_use_copilot_run"));
        assert!(allows_command("misty-desktop-copilot", "voice_whisper_server_status"));
        assert!(allows_command("misty-computer-annotations", "computer_use_annotations_snapshot"));
        assert!(!allows_command("misty-desktop-copilot", "device_shell_job"));
        assert!(!allows_command("misty-desktop-copilot", "files_read_bytes"));
        assert!(!allows_command("misty-browser-a", "computer_use_copilot_run"));
        assert!(!allows("misty-plugin-abc"));
        assert!(!allows_command("misty-plugin-abc", "device_shell_job"));
        assert!(!allows_command("misty-plugin-abc", "files_read_bytes"));
        assert!(!allows_command("misty-plugin-abc", "plugin_frame_open"));
    }

    #[test]
    fn private_browser_profiles_are_for_person_windows_only() {
        let command = "browser_private_profiles";
        assert!(commands_for("person-window-actions").contains(command));
        assert!(!commands_for("web-api-pages").contains(command));
        for label in ["misty-browser-a","misty-desktop-copilot","misty-computer-annotations"] {
            assert!(!allows_command(label,command));
        }
    }

    #[test]
    fn cookie_import_is_for_person_windows_only() {
        for command in ["browser_cookies_sources", "browser_cookies_import"] {
            assert!(commands_for("person-window-actions").contains(command));
            assert!(!commands_for("web-api-pages").contains(command));
            for label in [
                "misty-browser-a",
                "misty-desktop-copilot",
                "misty-computer-annotations",
                "misty-plugin-abc",
            ] {
                assert!(!allows_command(label, command));
            }
        }
    }

    #[test]
    fn remote_port_forwards_are_for_person_windows_only() {
        for command in [
            "host_remote_forward_start",
            "host_remote_forward_stop",
            "host_remote_forward_list",
            "host_cloud_vm_key_create",
            "host_cloud_vm_key_discard",
            "host_cloud_vm_attach",
        ] {
            assert!(commands_for("person-window-actions").contains(command));
            assert!(!commands_for("web-api-pages").contains(command));
            for label in [
                "misty-browser-a",
                "misty-desktop-copilot",
                "misty-computer-annotations",
                "misty-plugin-abc",
            ] {
                assert!(!allows_command(label, command));
            }
        }
    }

    #[test]
    fn element_picker_is_only_for_person_windows() {
        let command = "browser_webview_pick_element";
        assert!(commands_for("person-window-actions").contains(command));
        assert!(!commands_for("web-api-pages").contains(command));
        for label in ["misty-browser-a","misty-desktop-copilot", "misty-computer-annotations"] {
            assert!(!allows_command(label, command));
        }
    }

    #[test]
    fn capabilities_never_reach_website_views() {
        let website_labels = [
            "misty-browser-a",
            "misty-browser-storage-1",
            "misty-browser-capture-1",
            "render-control",
            "misty-popup-01951d32-40ac-7000-8000-000000000001",
        ];
        for raw in CAPABILITIES {
            let capability: serde_json::Value = serde_json::from_str(raw).unwrap();
            let name = capability["identifier"].as_str().unwrap();
            assert!(
                capability.get("windows").is_none(),
                "{name} is scoped by window"
            );
            if name == "web-api-pages" {
                assert_eq!(
                    capability["permissions"],
                    serde_json::json!(["web-api:default"])
                );
                assert_eq!(
                    capability["remote"]["urls"],
                    serde_json::json!(["https://*:*", "http://*:*"])
                );
                continue;
            }
            if name == "plugin-bridge" {
                assert_eq!(
                    capability["permissions"],
                    serde_json::json!(["plugin-bridge:default"])
                );
                assert_eq!(
                    capability["webviews"],
                    serde_json::json!(["misty-plugin-*"])
                );
                continue;
            }
            assert!(
                capability.get("remote").is_none(),
                "{name} grants remote URLs"
            );
            for pattern in capability["webviews"].as_array().unwrap() {
                let pattern = pattern.as_str().unwrap();
                for label in website_labels {
                    let matches = match pattern.strip_suffix('*') {
                        Some(prefix) => label.starts_with(prefix),
                        None => label == pattern,
                    };
                    assert!(!matches, "{name}: {pattern} covers {label}");
                }
            }
        }
    }
}
