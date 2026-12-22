use crate::browser::app_windows;

pub fn allows(label: &str) -> bool {
    app_windows::is_app_window(label)
}

pub fn allows_command(label: &str, command: &str) -> bool {
    if allows(label) {
        return true;
    }
    if label == crate::buddy::overlay::LABEL {
        return command == "buddy_cursor_state";
    }
    if label == crate::buddy::rich_card::LABEL {
        return matches!(command, "buddy_card_snapshot" | "buddy_card_dismiss" | "buddy_card_ask_part");
    }
    if crate::buddy::annotations::is_annotation_label(label) {
        return matches!(command, "buddy_annotations_snapshot" | "buddy_draw_mode" | "buddy_submit_drawing");
    }
    label == crate::buddy::bar::LABEL
        && (command.starts_with("buddy_") || command.starts_with("voice_whisper_server_"))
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
    fn buddy_overlays_only_receive_their_own_controls() {
        assert!(allows_command("misty-buddy-cursor", "buddy_cursor_state"));
        assert!(allows_command("misty-buddy-card", "buddy_card_ask_part"));
        assert!(allows_command("misty-buddy-annotations-2", "buddy_submit_drawing"));
        assert!(!allows_command("misty-buddy-annotations-fake", "buddy_draw_mode"));
        for label in ["misty-buddy-cursor", "misty-buddy-card", "misty-buddy-annotations-2"] {
            assert!(!allows_command(label, "buddy_bar_run"));
            assert!(!allows_command(label, "buddy_tts_set_key"));
            assert!(!allows_command(label, "voice_whisper_server_status"));
        }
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
        assert!(allows_command("misty-buddy", "buddy_bar_run"));
        assert!(allows_command("misty-buddy", "voice_whisper_server_status"));
        assert!(allows_command("misty-buddy-annotations", "buddy_annotations_snapshot"));
        assert!(!allows_command("misty-buddy", "device_shell_job"));
        assert!(!allows_command("misty-buddy", "files_read_bytes"));
        assert!(!allows_command("misty-browser-a", "buddy_bar_run"));
        assert!(!allows("misty-plugin-abc"));
        assert!(!allows_command("misty-plugin-abc", "device_shell_job"));
        assert!(!allows_command("misty-plugin-abc", "files_read_bytes"));
        assert!(!allows_command("misty-plugin-abc", "plugin_frame_open"));
    }

    #[test]
    fn cookie_import_is_for_person_windows_only() {
        for command in ["browser_cookies_sources", "browser_cookies_import"] {
            assert!(commands_for("person-window-actions").contains(command));
            assert!(!commands_for("web-api-pages").contains(command));
            for label in [
                "misty-browser-a",
                "misty-buddy",
                "misty-buddy-annotations",
                "misty-plugin-abc",
            ] {
                assert!(!allows_command(label, command));
            }
        }
    }

    #[test]
    fn cloud_computers_are_for_person_windows_only() {
        for command in [
            "host_cloud_vm_key_create",
            "host_cloud_vm_key_discard",
            "host_cloud_vm_attach",
        ] {
            assert!(commands_for("person-window-actions").contains(command));
            assert!(!commands_for("web-api-pages").contains(command));
            for label in [
                "misty-browser-a",
                "misty-buddy",
                "misty-buddy-annotations",
                "misty-plugin-abc",
            ] {
                assert!(!allows_command(label, command));
            }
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
