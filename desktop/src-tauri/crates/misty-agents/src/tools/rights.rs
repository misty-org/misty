//! What a permit calls the thing a tool does. The server gets the same answers in its generated table of tools.

use serde_json::Value;

use crate::tools::catalog::{ActionSafety, ActionSpec, FixedLimit, Permission};
use crate::tools::permits::{Page, READ};

/// The right behind a page's rule, which most tools need.
pub fn right_of_rule(page: Page, rule: &str) -> &'static str {
    match (page, rule) {
        (Page::Social, READ) => "messages.read",
        (Page::Social, _) => "channels.manage",
        (Page::Tasks, READ) => "tasks.read",
        (Page::Tasks, "organize") => "tasks.manage",
        (Page::Tasks, _) => "tasks.write",
        (Page::Library, READ) => "artifacts.read",
        (Page::Library, _) => "artifacts.write",
        (Page::Work, "run") => "workspaces.run",
        (Page::Work, "edit") => "workspaces.edit",
        (Page::Work, "push") => "workspaces.push",
        (Page::Work, _) => "workspaces.read",
        (Page::MyWork, "start_agents") => "agents.start",
        (Page::MyWork, "edit_files") => "files.write",
        (Page::MyWork, "commands") => "commands.run",
        (Page::MyWork, "worktrees") => "worktrees.change",
        (Page::MyWork, "push") => "git.push",
        (Page::MyWork, _) => "files.read",
        (Page::Bots, "ask_bots") => "bots.ask",
        (Page::Bots, "schedules") => "automations.change",
        (Page::Bots, "notes") => "bots.write",
        (Page::Bots, _) => "bots.read",
        (Page::Calendar, READ) => "calendar.read",
        (Page::Calendar, _) => "calendar.change",
        (Page::Memory, READ) => "memory.read",
        (Page::Memory, _) => "memory.forget",
        (Page::Hub, READ) => "hub.read",
        (Page::Hub, _) => "hub.change",
        (Page::Settings, READ) => "settings.read",
        (Page::Settings, _) => "settings.change",
    }
}

/// The right of a tool that needs another one than its page's rule, or has no page. None leaves it to the rule.
pub fn own_right(spec: &ActionSpec) -> Option<&'static str> {
    let named = match (spec.domain, spec.action) {
        ("spaces", "message_send" | "message_edit") => "messages.write",
        ("spaces", "react") => "messages.react",
        ("spaces", "pin") => "messages.pin",
        ("spaces", "mark_read") => "messages.read",
        ("spaces", "invite_create" | "invite_revoke") => "space.invite",
        ("spaces", "delete") => "space.delete",
        ("spaces", "rename") => "space.rename",
        ("spaces", "channel_archive") => "channels.archive",
        ("spaces", "message_delete") => "messages.manage",
        ("spaces", "member_remove") => "members.remove",
        ("spaces", "member_ban") => "members.ban",
        ("spaces", "member_timeout") => "members.timeout",
        ("spaces", "member_roles" | "role_save" | "role_delete") => "roles.manage",
        ("teams", "create") => "teams.create",
        (
            "teams",
            "task_comment_add" | "comment_edit" | "comment_delete" | "project_update_add",
        )
        | ("library", "comments_reply" | "comments_delete") => "comments.write",
        ("forge", "issue_create" | "issue_comment" | "pr_review") => "forge.write",
        ("forge", "pr_merge") => "git.push_main",
        ("files", "delete") => "files.delete",
        ("chats", _) | ("build", "list_threads") => "chats.read",
        ("memory", "remember") => "memory.write",
        ("bots", "delegate") => "agents.start",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named);
    }
    if spec.permission != Permission::None || spec.fixed_limit == FixedLimit::Never {
        return None;
    }
    let (looks, does) = match spec.domain {
        "spaces" => ("messages.read", "channels.manage"),
        "agents" | "orchestration" | "swarm" | "wake" => ("chats.read", "agents.start"),
        "browser" | "preview" => ("sites.read", "sites.use"),
        "computer" | "device" => ("apps.see", "apps.use"),
        "app" | "permissions" => ("settings.read", "apps.use"),
        "bots" => ("bots.read", "bots.change"),
        "build" | "proof" | "proposals" => ("files.read", "files.write"),
        "ports" | "terminals" => ("files.read", "commands.run"),
        "secrets" => ("secrets.use", "secrets.use"),
        _ => return None,
    };
    Some(if spec.safety == ActionSafety::Read {
        looks
    } else {
        does
    })
}

/// The right a call needs. None for what no agent does.
pub fn right_of(spec: &ActionSpec, params: &Value) -> Option<&'static str> {
    own_right(spec).or_else(|| {
        let need = spec.permission.evaluate(params)?;
        Some(right_of_rule(need.page, need.rule))
    })
}

/// Every right of a page's rules, for the server.
pub fn rule_rights() -> impl Iterator<Item = (Page, &'static str, &'static str)> {
    Page::ALL.into_iter().flat_map(|page| {
        let rules = page.groups().iter().copied();
        std::iter::once(READ)
            .chain(rules)
            .map(move |rule| (page, rule, right_of_rule(page, rule)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permits::{group_of, Group};
    use crate::tools::catalog::catalog;

    #[test]
    fn every_tool_has_a_right_the_permits_know() {
        for spec in catalog() {
            let (name, never) = (spec.full_name(), spec.fixed_limit == FixedLimit::Never);
            let right = right_of(spec, &Value::Null);
            assert!(never || right.is_some(), "{name} has no right");
            assert!(
                right.is_none_or(|right| group_of(right).is_some()),
                "{name}: {right:?}"
            );
        }
        for (page, rule, right) in rule_rights() {
            assert!(group_of(right).is_some(), "{page:?} {rule}: {right}");
        }
    }

    /// Planning allows only what looks, so a tool that only looks must never need more.
    #[test]
    fn what_only_looks_has_a_right_to_see() {
        for spec in catalog() {
            if spec.safety == ActionSafety::Read && spec.fixed_limit != FixedLimit::Never {
                let right = right_of(spec, &Value::Null).unwrap_or_default();
                assert_eq!(group_of(right), Some(Group::See), "{}", spec.full_name());
            }
        }
    }
}
