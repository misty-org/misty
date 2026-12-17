//! First-party SDK registration is window-local. Discovery and the physical
//! call both require the original run owner and the currently active window.
use super::{registry, Route, Source};
use serde_json::{json, Value};

pub(crate) struct SdkStandby {
    pub(crate) tools: Vec<Value>,
    label: String,
}

impl SdkStandby {
    pub(crate) fn route(&self, internal: &str, input: &Value) -> Option<Route> {
        let domain = internal.strip_prefix("app.misty.")?;
        let tool = self.tools.iter().find(|tool| tool["name"] == domain)?;
        if domain != "help" {
            let action = crate::engines::domain_router::sdk_action(input);
            if action.is_empty()
                || !tool["inputSchema"]["properties"]["action"]["enum"]
                    .as_array()?
                    .iter()
                    .any(|allowed| allowed == action)
            {
                return None;
            }
        }
        Some(Route {
            webview: self.label.clone(),
            instance: String::new(),
        })
    }
}

pub(crate) fn run_standby(
    run_id: &str,
    account: &str,
    context: &Value,
    active: impl Fn(&str, &str, &str) -> bool,
) -> Option<SdkStandby> {
    let space = context["spaceId"].as_str()?;
    if account.trim().is_empty()
        || context["runId"] != run_id
        || context["account"] != account
        || matches!(space.trim(), "" | "personal" | "none")
    {
        return None;
    }
    let window = context["sdkWindowLabel"]
        .as_str()
        .filter(|value| !value.is_empty())
        .or_else(|| context["windowLabel"].as_str())?;
    // Don't hold the registry lock across window checks. An older run with no
    // label can only use a single unambiguous same-account standby.
    let candidates: Vec<_> = registry()
        .values()
        .filter_map(|entry| {
            let Source::Standby { webview } = &entry.source else {
                return None;
            };
            (entry.app_id == "misty"
                && entry.space_id.as_deref() == Some(space)
                && !entry.tools.is_empty()
                && (window.is_empty() || webview == window))
                .then(|| (webview.clone(), entry.tools.clone()))
        })
        .collect();
    let mut matching = candidates
        .into_iter()
        .filter(|(label, _)| active(label, account, space));
    let (label, tools) = matching.next()?;
    if matching.next().is_some() {
        return None;
    }
    Some(SdkStandby {
        label,
        tools: tools
            .into_iter()
            .map(|tool| {
                json!({
                    "name": tool.original,
                    "description": tool.description,
                    "inputSchema": tool.schema,
                    "annotations": { "readOnlyHint": tool.read_only },
                })
            })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::mcp::{live_tools, register_standby, unregister_standby};

    #[test]
    fn discovery_and_invocation_share_one_exact_live_owner() {
        let ctx =
            json!({"runId":"r", "spaceId":"sdk-scoped", "account":"a", "windowLabel":"sdk-one"});
        let find = |context: &Value| {
            run_standby("r", "a", context, |label, account, space| {
                label != "sdk-foreign" && account == "a" && space == "sdk-scoped"
            })
        };
        for (label, space, action) in [
            ("sdk-one", Some("sdk-scoped"), "read"),
            ("sdk-two", Some("sdk-scoped"), "write"),
            ("sdk-other", Some("sdk-other"), "delete"),
            ("sdk-foreign", Some("sdk-scoped"), "update"),
            ("sdk-any", None, "search"),
        ] {
            let tools =
                [json!({"name":"docs", "inputSchema":{"properties":{"action":{"enum":[action]}}}})];
            register_standby(label, "misty", space, &tools).unwrap();
        }
        let scoped = find(&ctx).unwrap();
        assert_eq!(
            scoped.tools[0]["inputSchema"]["properties"]["action"]["enum"],
            json!(["read"])
        );
        let pick = |action| scoped.route("app.misty.docs", &json!({"action":action}));
        assert_eq!(pick(" read ").unwrap().webview, "sdk-one");
        assert!(pick("write").is_none());
        assert!(live_tools("misty", Some("sdk-scoped")).is_none());
        for (key, value) in [
            ("account", "different"),
            ("runId", "other"),
            ("spaceId", ""),
            ("spaceId", "personal"),
            ("windowLabel", "sdk-foreign"),
            ("windowLabel", "sdk-other"),
            ("windowLabel", ""),
        ] {
            let mut wrong = ctx.clone();
            wrong[key] = json!(value);
            assert!(find(&wrong).is_none());
        }
        unregister_standby("sdk-one", "misty");
        assert!(find(&ctx).is_none());
        let mut legacy = ctx;
        legacy["windowLabel"] = json!("");
        assert_eq!(find(&legacy).unwrap().label, "sdk-two");
        for label in ["sdk-two", "sdk-other", "sdk-foreign", "sdk-any"] {
            unregister_standby(label, "misty");
        }
    }
}
