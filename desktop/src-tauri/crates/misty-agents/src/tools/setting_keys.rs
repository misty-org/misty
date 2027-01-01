//! Which settings an agent may change with `app.settings_update`, and which only the owner changes.
//!
//! A new setting is the owner's alone until someone puts it in one of these lists, and the test below fails until then.

use std::sync::LazyLock;

/// Settings of the app's own list (`device-preferences/definitions.json`) that an agent may change. Never one that
/// limits agents, lets something in, records the screen, or decides what Misty runs.
const AGENTS_TOO: &[&str] = &[
    "app.appearance.theme",
    "app.appearance.reduce_motion",
    "app.zoom",
    "app.diffs.layout",
    "app.diffs.wrap",
    "app.diffs.ignore_whitespace",
    "app.diffs.files_collapsed",
    "app.diffs.color_scheme",
    "app.git.writing_style",
    "app.git.templates",
    "app.git.review_guides",
    "app.git.draft",
    "app.git.filter",
    "app.git.sort",
    "app.git.merge",
    "app.git.refresh",
    "app.worktrees.start_from_remote",
    "app.worktrees.branch_prefix",
    "app.chat.side_thread_open_target",
    "app.startup.restore",
    "app.shortcuts.hints",
    "browser.pageZoom",
    "browser.viewport",
    "browser.appearance",
    "browser.searchEngine",
    "agents.default_engine",
    "agents.run_notifications",
    "agents.run_sounds",
];

/// Settings the app keeps outside that list, which `moreSettings.ts` reads and writes the way their own rows do.
const AGENTS_TOO_ELSEWHERE: &[&str] = &[
    "notices.do_not_disturb",
    "notices.quiet_hours",
    "notices.quiet_start",
    "notices.quiet_end",
    "notices.messages",
    "notices.badge",
    "notices.sound",
    "notices.tasks_given",
    "notices.task_due",
    "agents.keep_awake",
    "app.density",
    "app.fonts.interface",
    "app.fonts.code",
    "app.fonts.terminal",
    "app.fonts.terminal_size",
    "app.fonts.ligatures",
    "app.terminal.cursor",
    "app.terminal.cursor_blink",
    "app.tray_icon",
    "files.versions_limit",
];

/// Settings of the app's own list that only the owner changes, each for a reason.
#[cfg(test)]
const OWNER_ONLY: &[&str] = &[
    // What agents may spend and start, and whether they go on by themselves.
    "agents.resume_after_limit",
    "agents.nested_worker_max_depth",
    "agents.turn_token_cap",
    "agents.turn_cost_cap",
    // Who can reach this computer.
    "remote.allow_control",
    // Pictures of other windows, the key that takes one, and the sound that says so.
    "app.snap-shot.enabled",
    "app.snap-shot.sound",
    "app.snap-shot.modifier",
    // Security updates, and what starts with the computer.
    "app.updates.automatic",
    "app.startup.login",
    // A key could be moved to where the owner would press it without knowing.
    "app.shortcuts.bindings",
    // What the Browser remembers, and what it asks of websites by itself.
    "browser.sessionHistory",
    "browser.linkPreviews",
];

/// Every setting an agent may change.
pub fn writable_setting_allowlist() -> &'static [&'static str] {
    static ALL: LazyLock<Vec<&'static str>> =
        LazyLock::new(|| [AGENTS_TOO, AGENTS_TOO_ELSEWHERE].concat());
    &ALL
}

/// What a setting can be, for the agent. The app answers a wrong value with the right ones.
pub(crate) const SETTING_VALUES: &str =
    "What the setting takes: app_settings_get with the whole key says it.";

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Fails for a new setting: put it in one of the lists above.
    #[test]
    fn someone_decided_about_every_setting() {
        let definitions: Vec<serde_json::Value> = serde_json::from_str(include_str!(
            "../../../../../src/features/settings/device-preferences/definitions.json"
        ))
        .unwrap();
        let all: BTreeSet<&str> = definitions
            .iter()
            .map(|setting| setting["id"].as_str().unwrap())
            .collect();
        let agents: BTreeSet<&str> = AGENTS_TOO.iter().copied().collect();
        let owner: BTreeSet<&str> = OWNER_ONLY.iter().copied().collect();
        assert!(agents.is_disjoint(&owner), "a setting is in both lists");
        let decided: BTreeSet<&str> = agents.union(&owner).copied().collect();
        assert_eq!(decided, all);
    }

    #[test]
    fn a_setting_kept_elsewhere_has_a_name_of_its_own() {
        for key in AGENTS_TOO_ELSEWHERE {
            assert!(
                !AGENTS_TOO.contains(key) && !OWNER_ONLY.contains(key),
                "{key}"
            );
        }
    }
}
