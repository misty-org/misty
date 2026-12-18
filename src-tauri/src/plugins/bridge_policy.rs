use serde_json::Value;

use super::frames::FrameSurface;

pub const MAX_EXTERNAL_URL_LEN: usize = 8192;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodPolicy {
    pub capability: Option<&'static str>,
    pub allow_panel: bool,
    pub allow_editor: bool,
    pub allow_worker: bool,
    pub user_activation: bool,
}

const fn all_surfaces(capability: Option<&'static str>) -> MethodPolicy {
    MethodPolicy {
        capability,
        allow_panel: true,
        allow_editor: true,
        allow_worker: true,
        user_activation: false,
    }
}

const fn frames_only(capability: Option<&'static str>, user_activation: bool) -> MethodPolicy {
    MethodPolicy {
        capability,
        allow_panel: true,
        allow_editor: true,
        allow_worker: false,
        user_activation,
    }
}

const fn worker_only(capability: Option<&'static str>) -> MethodPolicy {
    MethodPolicy {
        capability,
        allow_panel: false,
        allow_editor: false,
        allow_worker: true,
        user_activation: false,
    }
}

/// Complete Orca Plugin Host API 1.10 policy table (42 methods).
pub const HOST_API_METHODS: &[(&str, MethodPolicy)] = &[
    // Core (15)
    ("workspace.readContext", all_surfaces(Some("workspace:read"))),
    ("terminal.sendText", worker_only(Some("terminal:send"))),
    ("notifications.show", all_surfaces(Some("notifications:show"))),
    ("storage.get", all_surfaces(Some("storage:own"))),
    ("storage.set", all_surfaces(Some("storage:own"))),
    ("storage.delete", all_surfaces(Some("storage:own"))),
    ("storage.keys", all_surfaces(Some("storage:own"))),
    ("secrets.get", all_surfaces(Some("secrets:own"))),
    ("secrets.set", all_surfaces(Some("secrets:own"))),
    ("secrets.delete", all_surfaces(Some("secrets:own"))),
    ("secrets.protection", all_surfaces(Some("secrets:own"))),
    ("settings.get", all_surfaces(Some("settings:own"))),
    ("settings.set", all_surfaces(Some("settings:own"))),
    ("shell.openExternal", frames_only(None, true)),
    ("files.saveAs", frames_only(None, true)),
    // Panel bridge (3)
    ("plugin.request", frames_only(None, false)),
    ("agents.list", all_surfaces(Some("agent:read"))),
    ("events.subscribe", frames_only(None, false)),
    // Editor typography (1)
    ("editor.readTypography", all_surfaces(None)),
    // Workspace / project / editor / command actions (9)
    ("workspace.list", worker_only(Some("workspace:read"))),
    ("project.list", worker_only(Some("workspace:read"))),
    ("workspace.open", worker_only(Some("workspace:write"))),
    ("workspace.rename", worker_only(Some("workspace:write"))),
    ("terminal.create", worker_only(Some("terminal:send"))),
    ("terminal.read", worker_only(Some("terminal:read"))),
    ("agent.launch", worker_only(Some("agent:launch"))),
    ("editor.open", worker_only(Some("workspace:write"))),
    ("commands.run", worker_only(Some("workspace:write"))),
    // Workspace create & agent resume (2)
    ("workspace.create", worker_only(Some("workspace:create"))),
    ("agent.resume", worker_only(Some("agent:launch"))),
    // Project visibility (1)
    ("project.setHidden", worker_only(Some("workspace:write"))),
    // Terminal actions (3)
    ("terminal.list", worker_only(Some("workspace:read"))),
    ("terminal.focus", worker_only(Some("workspace:write"))),
    ("terminal.close", worker_only(Some("terminal:send"))),
    // Automation (4)
    ("automation.list", worker_only(Some("automation:read"))),
    ("automation.create", worker_only(Some("automation:write"))),
    ("automation.update", worker_only(Some("automation:write"))),
    ("automation.delete", worker_only(Some("automation:write"))),
    // Agent history (1)
    ("agent.listSessions", worker_only(Some("history:read"))),
    // Status bar & appearance (3)
    ("statusBar.update", worker_only(None)),
    ("appearance.read", worker_only(Some("appearance:write"))),
    ("appearance.apply", worker_only(Some("appearance:write"))),
];

pub fn method_policy(method: &str) -> Option<MethodPolicy> {
    HOST_API_METHODS
        .iter()
        .find_map(|(name, policy)| (*name == method).then_some(*policy))
}

pub fn surface_allowed(policy: MethodPolicy, surface: FrameSurface) -> bool {
    match surface {
        FrameSurface::Panel => policy.allow_panel,
        FrameSurface::Editor => policy.allow_editor,
        FrameSurface::Worker => policy.allow_worker,
    }
}

pub fn is_valid_external_url(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_EXTERNAL_URL_LEN {
        return false;
    }
    let Ok(parsed) = url::Url::parse(raw) else {
        return false;
    };
    matches!(parsed.scheme(), "https" | "http" | "mailto")
}

pub fn is_allowed_guest_event(event: &str) -> bool {
    if event.is_empty() || event.len() > 128 || event.chars().any(char::is_whitespace) {
        return false;
    }
    matches!(event, "ready" | "pong")
        || event.starts_with("ui.")
        || event.starts_with("editor.")
        || event.starts_with("plugin.")
}

pub fn authorize_call(
    surface: FrameSurface,
    method: &str,
    params: &Value,
    has_user_activation: bool,
    has_capability: impl Fn(&str) -> bool,
) -> Result<MethodPolicy, (&'static str, String)> {
    let Some(policy) = method_policy(method) else {
        return Err(("unknown_method", format!("Unknown plugin host method '{method}'.")));
    };
    if !surface_allowed(policy, surface) {
        return Err((
            "not_permitted",
            format!(
                "Method '{method}' is not available on the '{}' surface.",
                surface.as_str()
            ),
        ));
    }
    if policy.user_activation && !has_user_activation {
        return Err((
            "not_permitted",
            format!("Method '{method}' requires a fresh user gesture."),
        ));
    }
    if method == "shell.openExternal" {
        let Some(target) = params.get("url").and_then(Value::as_str) else {
            return Err((
                "invalid_params",
                "shell.openExternal requires a url string.".to_owned(),
            ));
        };
        if !is_valid_external_url(target) {
            return Err((
                "invalid_params",
                "Only http:, https:, and mailto: URLs up to 8192 bytes are permitted.".to_owned(),
            ));
        }
    }
    if let Some(cap) = policy.capability {
        if !has_capability(cap) {
            return Err((
                "capability_denied",
                format!("Method '{method}' requires granted capability '{cap}'."),
            ));
        }
    }
    Ok(policy)
}
