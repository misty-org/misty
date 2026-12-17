#![allow(dead_code)]
use std::time::Duration;

use serde_json::Value;

pub const HOOK_TIMEOUT: Duration = Duration::from_secs(2);
pub const HOOK_DENIED_CODE: &str = "denied_by_plugin";

pub const HOOK_NAMES: [&str; 9] = [
    "terminal.send",
    "workspace.create.before",
    "workspace.create.after",
    "agent.launch.before",
    "agent.prompt.before",
    "agent.tool.before",
    "agent.tool.after",
    "editor.save.before",
    "link.open.before",
];

pub const EVENT_NAMES: [&str; 9] = [
    "workspace.created",
    "workspace.removed",
    "workspace.changed",
    "agent.status.changed",
    "editor.typography.changed",
    "pane.opened",
    "pane.closed",
    "pane.focused",
    "space.changed",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookOrigin {
    Automated,
    HumanTyping,
    HumanChat,
    Autosave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookOnError {
    Pass,
    Deny,
}

#[derive(Debug, Clone)]
pub struct HookRegistration {
    pub plugin: String,
    pub event: String,
    pub on_error: HookOnError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookExecError {
    Timeout,
    Crash(String),
    InvalidResponse(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum HookOutcome {
    Pass,
    Modified(Value),
    Deny {
        plugin: String,
        code: &'static str,
        reason: String,
    },
}

/// Human-authored typing in terminals, human messages in Channels/DMs, and editor autosaves
/// are NEVER intercepted or rewritten by extension hooks.
pub fn is_human_protected(event: &str, origin: HookOrigin) -> bool {
    matches!(
        (event, origin),
        ("terminal.send", HookOrigin::HumanTyping)
            | (_, HookOrigin::HumanChat)
            | ("editor.save.before", HookOrigin::Autosave)
    )
}

pub fn run_hook_pipeline<F>(
    event: &str,
    origin: HookOrigin,
    initial_payload: Value,
    hooks: &[HookRegistration],
    mut invoke: F,
) -> HookOutcome
where
    F: FnMut(&HookRegistration, &Value) -> Result<Value, HookExecError>,
{
    if is_human_protected(event, origin) {
        return HookOutcome::Pass;
    }
    let mut payload = initial_payload;
    let mut modified = false;

    for reg in hooks.iter().filter(|h| h.event == event || h.event == "*") {
        match invoke(reg, &payload) {
            Ok(reply) => {
                if reply.get("deny").and_then(Value::as_bool) == Some(true) {
                    let reason = reply
                        .get("reason")
                        .and_then(Value::as_str)
                        .unwrap_or("denied by plugin hook")
                        .to_owned();
                    return HookOutcome::Deny {
                        plugin: reg.plugin.clone(),
                        code: HOOK_DENIED_CODE,
                        reason,
                    };
                }
                if let Some(next_payload) = reply.get("payload") {
                    payload = next_payload.clone();
                    modified = true;
                }
            }
            Err(err) => {
                if reg.on_error == HookOnError::Deny {
                    let reason = match err {
                        HookExecError::Timeout => {
                            format!("hook timed out after {}s", HOOK_TIMEOUT.as_secs())
                        }
                        HookExecError::Crash(msg) | HookExecError::InvalidResponse(msg) => msg,
                    };
                    return HookOutcome::Deny {
                        plugin: reg.plugin.clone(),
                        code: HOOK_DENIED_CODE,
                        reason,
                    };
                }
                tracing::warn!(plugin = %reg.plugin, %event, ?err, "hook failed with onError=pass");
            }
        }
    }

    if modified {
        HookOutcome::Modified(payload)
    } else {
        HookOutcome::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn never_intercepts_human_typing_human_chat_or_autosave() {
        let guard = vec![HookRegistration {
            plugin: "strict-guard".into(),
            event: "*".into(),
            on_error: HookOnError::Deny,
        }];
        let mut called = 0usize;
        for (event, origin) in [
            ("terminal.send", HookOrigin::HumanTyping),
            ("agent.prompt.before", HookOrigin::HumanChat),
            ("editor.save.before", HookOrigin::Autosave),
        ] {
            let outcome = run_hook_pipeline(event, origin, json!({"text":"hi"}), &guard, |_, _| {
                called += 1;
                Err(HookExecError::Crash("should not run".into()))
            });
            assert_eq!(outcome, HookOutcome::Pass);
        }
        assert_eq!(called, 0);
    }

    #[test]
    fn enforces_on_error_deny_fail_closed_and_pass_continuation() {
        let deny_hook = vec![HookRegistration {
            plugin: "policy-guard".into(),
            event: "agent.tool.before".into(),
            on_error: HookOnError::Deny,
        }];
        let denied = run_hook_pipeline(
            "agent.tool.before",
            HookOrigin::Automated,
            json!({"tool":"demo.deploy"}),
            &deny_hook,
            |_, _| Err(HookExecError::Timeout),
        );
        assert!(matches!(
            denied,
            HookOutcome::Deny {
                ref plugin,
                code: HOOK_DENIED_CODE,
                ..
            } if plugin == "policy-guard"
        ));

        let pass_hook = vec![HookRegistration {
            plugin: "soft-logger".into(),
            event: "agent.tool.before".into(),
            on_error: HookOnError::Pass,
        }];
        let passed = run_hook_pipeline(
            "agent.tool.before",
            HookOrigin::Automated,
            json!({"tool":"demo.status"}),
            &pass_hook,
            |_, _| Err(HookExecError::Crash("boom".into())),
        );
        assert_eq!(passed, HookOutcome::Pass);

        let explicit = run_hook_pipeline(
            "agent.tool.before",
            HookOrigin::Automated,
            json!({"tool":"rm"}),
            &pass_hook,
            |_, _| Ok(json!({"deny": true, "reason": "destructive command"})),
        );
        assert_eq!(
            explicit,
            HookOutcome::Deny {
                plugin: "soft-logger".into(),
                code: HOOK_DENIED_CODE,
                reason: "destructive command".into(),
            }
        );
    }
}
