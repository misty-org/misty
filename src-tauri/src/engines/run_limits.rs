use serde_json::Value;

use crate::config::mcp::MISTY_SERVER_NAME;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RunLimits {
    pub(crate) hosted: bool,
    pub(crate) web_off: bool,
}

impl RunLimits {
    pub(crate) fn of(body: &Value, parent: Option<&Value>) -> Self {
        let hosted = |body: &Value| body["hosted"].as_bool() == Some(true);
        let web_off = body["hub"]["skills"]
            .as_array()
            .is_some_and(|skills| !skills.iter().any(|skill| skill == "research"));
        Self {
            hosted: hosted(body) || parent.is_some_and(hosted),
            web_off,
        }
    }

    pub(crate) fn claude_args(&self) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        if self.hosted {
            args.push("--strict-mcp-config".into());
        }
        if self.web_off {
            args.extend(["--disallowedTools", "WebSearch", "WebFetch"].map(String::from));
        }
        args
    }

    pub(crate) fn codex_args(&self, servers: &[String]) -> Result<Vec<String>, String> {
        let mut values: Vec<String> = Vec::new();
        if self.hosted {
            values.extend(["features.apps=false".into(), "features.plugins=false".into()]);
            for name in others(servers) {
                if !bare_key(name) {
                    return Err(format!(
                        "Misty can't switch off your Codex server “{name}” for a teammate's run. Rename it with letters, numbers, - and _ only."
                    ));
                }
                values.push(format!("mcp_servers.{name}.enabled=false"));
            }
        }
        if self.web_off {
            values.push("web_search=\"disabled\"".into());
        }
        Ok(values
            .into_iter()
            .flat_map(|value| ["-c".to_string(), value])
            .collect())
    }

    pub(crate) fn grok_args(&self, servers: &[String]) -> Vec<String> {
        let mut args: Vec<String> = Vec::new();
        if self.hosted {
            for name in others(servers) {
                args.extend(["--deny".to_string(), format!("MCPTool({name}__*)")]);
            }
        }
        if self.web_off {
            args.push("--disable-web-search".into());
        }
        args
    }

    pub(crate) fn grok_env(&self) -> &'static [(&'static str, &'static str)] {
        if self.hosted {
            &[
                ("GROK_CLAUDE_MCPS_ENABLED", "false"),
                ("GROK_CURSOR_MCPS_ENABLED", "false"),
            ]
        } else {
            &[]
        }
    }

    pub(crate) fn antigravity_refusal(&self, servers: &[String]) -> Option<String> {
        (self.hosted && others(servers).next().is_some()).then(|| {
            "A teammate's run can't use Antigravity on this computer while it has MCP servers of its own, because Misty can't switch them off for one run.".to_string()
        })
    }
}

fn others(servers: &[String]) -> impl Iterator<Item = &String> {
    servers.iter().filter(|name| *name != MISTY_SERVER_NAME)
}

fn bare_key(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
#[path = "run_limits_tests.rs"]
mod tests;
