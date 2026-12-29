use serde::{Deserialize, Serialize};

use crate::engine::acp::consent;
use crate::engine::capabilities::Capabilities;
use crate::engine::engine::{AcpFlavor, EngineKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuntimeMode {
    Supervised,
    AcceptEdits,
    Auto,
    FullAccess,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InteractionMode {
    Default,
    Plan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MistyMode {
    Supervised,
    AcceptEdits,
    Auto,
    Plan,
    FullAccess,
}

impl MistyMode {
    pub const ALL: [MistyMode; 5] = [
        MistyMode::Supervised,
        MistyMode::AcceptEdits,
        MistyMode::Auto,
        MistyMode::Plan,
        MistyMode::FullAccess,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Supervised => "supervised",
            Self::AcceptEdits => "accept-edits",
            Self::Auto => "auto",
            Self::Plan => "plan",
            Self::FullAccess => "full-access",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Supervised => "Supervised",
            Self::AcceptEdits => "Accept edits",
            Self::Auto => "Auto",
            Self::Plan => "Plan",
            Self::FullAccess => "Full access",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id.trim())
    }

    pub fn runtime(self) -> RuntimeMode {
        match self {
            Self::Supervised | Self::Plan => RuntimeMode::Supervised,
            Self::AcceptEdits => RuntimeMode::AcceptEdits,
            Self::Auto => RuntimeMode::Auto,
            Self::FullAccess => RuntimeMode::FullAccess,
        }
    }

    pub fn interaction(self) -> InteractionMode {
        match self {
            Self::Plan => InteractionMode::Plan,
            _ => InteractionMode::Default,
        }
    }

    pub fn of(runtime: RuntimeMode, interaction: InteractionMode) -> Self {
        match (interaction, runtime) {
            (InteractionMode::Plan, _) => Self::Plan,
            (InteractionMode::Default, RuntimeMode::Supervised) => Self::Supervised,
            (InteractionMode::Default, RuntimeMode::AcceptEdits) => Self::AcceptEdits,
            (InteractionMode::Default, RuntimeMode::Auto) => Self::Auto,
            (InteractionMode::Default, RuntimeMode::FullAccess) => Self::FullAccess,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeSupport {
    pub offered: Vec<MistyMode>,
    pub default: MistyMode,
}

impl ModeSupport {
    pub fn offers(&self, mode: MistyMode) -> bool {
        self.offered.contains(&mode)
    }

    pub fn resolve(&self, wanted: Option<MistyMode>) -> MistyMode {
        match wanted {
            Some(mode) if self.offers(mode) => mode,
            Some(_) => MistyMode::Supervised,
            None => self.default,
        }
    }
}

const ACP_ACCEPT_EDITS_IDS: [&str; 2] = ["accept-edits", "acceptEdits"];

fn acp_accept_edits_id(acp_modes: &[String]) -> Option<&str> {
    acp_modes
        .iter()
        .map(String::as_str)
        .find(|id| ACP_ACCEPT_EDITS_IDS.contains(id))
}

pub fn support(
    engine: EngineKind,
    caps: &Capabilities,
    sandboxed: bool,
    acp_modes: &[String],
) -> ModeSupport {
    let accept_edits = match engine {
        EngineKind::Claude
        | EngineKind::Codex
        | EngineKind::Acp(
            AcpFlavor::Agy
            | AcpFlavor::OpenCode
            | AcpFlavor::Cursor
            | AcpFlavor::Kiro
            | AcpFlavor::Pi
            | AcpFlavor::Muse
            | AcpFlavor::Fx,
        ) => true,
        EngineKind::Acp(AcpFlavor::Grok | AcpFlavor::Gemini) => false,
        EngineKind::Acp(AcpFlavor::Generic) => acp_accept_edits_id(acp_modes).is_some(),
        // They ask before each edit, and Misty answers for the ones inside the folder.
        EngineKind::Acp(_) => true,
    };
    let auto_mode = match engine {
        EngineKind::Claude
        | EngineKind::Codex
        | EngineKind::Acp(
            AcpFlavor::Agy
            | AcpFlavor::OpenCode
            | AcpFlavor::Cursor
            | AcpFlavor::Kiro
            | AcpFlavor::Muse
            | AcpFlavor::Fx,
        ) => true,
        EngineKind::Acp(AcpFlavor::Grok | AcpFlavor::Gemini) => false,
        EngineKind::Acp(AcpFlavor::Generic) => acp_modes.iter().any(|id| id == "auto"),
        EngineKind::Acp(flavor) => consent::has_auto(flavor),
    };
    let plan = caps.planning.emits_proposed_plan && engine != EngineKind::GEMINI;
    let full_access = sandboxed
        && !matches!(
            engine,
            EngineKind::Acp(AcpFlavor::Generic | AcpFlavor::Gemini)
        );
    let mut offered = vec![MistyMode::Supervised];
    if accept_edits {
        offered.push(MistyMode::AcceptEdits);
    }
    if auto_mode {
        offered.push(MistyMode::Auto);
    }
    if plan {
        offered.push(MistyMode::Plan);
    }
    if full_access {
        offered.push(MistyMode::FullAccess);
    }
    let default = if accept_edits {
        MistyMode::AcceptEdits
    } else {
        MistyMode::Supervised
    };
    ModeSupport { offered, default }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "engine",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum NativeMode {
    Claude {
        permission_mode: String,
        skip_permissions: bool,
    },
    Codex {
        approval_policy: String,
        sandbox: String,
        plan: bool,
    },
    Grok {
        always_approve: bool,
        plan: bool,
    },
    Agy {
        mode_id: String,
        sandbox: bool,
    },
    Acp {
        mode_id: Option<String>,
    },
    /// Kiro's modes pick an agent. What it may do alone is its separate Autopilot switch.
    Kiro {
        autopilot: bool,
    },
    /// Misty starts these agents asking, and sets `value` on the ones that have a setting for it.
    Asking {
        asks: bool,
        value: Option<String>,
    },
}

/// fx names its automatic review `auto`, and `code` in older versions.
fn fx_auto_id(acp_modes: &[String]) -> &'static str {
    let has = |wanted: &str| acp_modes.iter().any(|id| id == wanted);
    if has("code") && !has("auto") {
        "code"
    } else {
        "auto"
    }
}

pub fn claude_supervised_value(reported: &[String]) -> &'static str {
    if reported.is_empty() || reported.iter().any(|id| id == "manual") {
        "manual"
    } else {
        "default"
    }
}

pub fn native(
    engine: EngineKind,
    mode: MistyMode,
    support: &ModeSupport,
    acp_modes: &[String],
    claude_reported: &[String],
) -> Option<NativeMode> {
    if !support.offers(mode) {
        return None;
    }
    let owned = |text: &str| text.to_owned();
    Some(match engine {
        EngineKind::Claude => {
            let permission_mode = match mode {
                MistyMode::Supervised => claude_supervised_value(claude_reported),
                MistyMode::AcceptEdits => "acceptEdits",
                MistyMode::Auto => "auto",
                MistyMode::Plan => "plan",
                MistyMode::FullAccess => "bypassPermissions",
            };
            NativeMode::Claude {
                permission_mode: owned(permission_mode),
                skip_permissions: mode == MistyMode::FullAccess,
            }
        }
        EngineKind::Codex => {
            let (approval, sandbox) = match mode {
                MistyMode::Supervised => ("untrusted", "read-only"),
                MistyMode::AcceptEdits | MistyMode::Plan => ("untrusted", "workspace-write"),
                MistyMode::Auto => ("on-request", "workspace-write"),
                MistyMode::FullAccess => ("never", "workspace-write"),
            };
            NativeMode::Codex {
                approval_policy: owned(approval),
                sandbox: owned(sandbox),
                plan: mode == MistyMode::Plan,
            }
        }
        EngineKind::Acp(AcpFlavor::Grok) => NativeMode::Grok {
            always_approve: mode == MistyMode::FullAccess,
            plan: mode == MistyMode::Plan,
        },
        EngineKind::Acp(AcpFlavor::Gemini) if mode == MistyMode::Supervised => NativeMode::Acp {
            mode_id: Some(owned("default")),
        },
        EngineKind::Acp(AcpFlavor::Gemini) => return None,
        EngineKind::Acp(AcpFlavor::Agy) => {
            let id = match mode {
                MistyMode::Supervised => "default",
                MistyMode::AcceptEdits => "accept-edits",
                MistyMode::Auto => "auto",
                MistyMode::Plan => "plan",
                MistyMode::FullAccess => "auto",
            };
            NativeMode::Agy {
                mode_id: owned(id),
                sandbox: mode == MistyMode::FullAccess,
            }
        }
        EngineKind::Acp(AcpFlavor::Kiro) => NativeMode::Kiro {
            autopilot: mode == MistyMode::FullAccess,
        },
        EngineKind::Acp(AcpFlavor::Fx) => NativeMode::Acp {
            mode_id: Some(owned(match mode {
                MistyMode::Supervised | MistyMode::AcceptEdits | MistyMode::Plan => "ask",
                MistyMode::Auto => fx_auto_id(acp_modes),
                MistyMode::FullAccess => "full-access",
            })),
        },
        EngineKind::Acp(AcpFlavor::OpenCode | AcpFlavor::Cursor | AcpFlavor::Muse) => {
            NativeMode::Acp {
                mode_id: match mode {
                    MistyMode::Supervised => Some(owned("default")),
                    MistyMode::AcceptEdits => Some(
                        acp_accept_edits_id(acp_modes)
                            .unwrap_or("accept-edits")
                            .to_owned(),
                    ),
                    MistyMode::Auto => Some(owned("auto")),
                    MistyMode::Plan => Some(owned("plan")),
                    MistyMode::FullAccess => Some(owned("full-access")),
                },
            }
        }
        EngineKind::Acp(AcpFlavor::Generic) => NativeMode::Acp {
            mode_id: match mode {
                MistyMode::AcceptEdits => acp_accept_edits_id(acp_modes).map(owned),
                MistyMode::Auto => Some(owned("auto")),
                MistyMode::Plan => Some(owned("plan")),
                _ => None,
            },
        },
        EngineKind::Acp(flavor) => NativeMode::Asking {
            asks: mode != MistyMode::FullAccess,
            value: consent::value(flavor, mode).map(owned),
        },
    })
}

fn legacy_permission(value: &str) -> Option<MistyMode> {
    match value {
        "ask" | "manual" => Some(MistyMode::Supervised),
        "auto" => Some(MistyMode::Auto),
        "accept-edits" => Some(MistyMode::AcceptEdits),
        "plan" => Some(MistyMode::Plan),
        "bypass" => Some(MistyMode::FullAccess),
        _ => None,
    }
}

fn legacy_engine_mode(engine: EngineKind, value: &str) -> Option<MistyMode> {
    use MistyMode::*;
    match (engine, value) {
        (_, "plan") => Some(Plan),
        (EngineKind::Claude, "default" | "manual") => Some(Supervised),
        (EngineKind::Claude, "acceptEdits") => Some(AcceptEdits),
        (EngineKind::Claude, "bypassPermissions") => Some(FullAccess),
        (EngineKind::Codex, "read-only") => Some(Supervised),
        (EngineKind::Codex, "default") => Some(AcceptEdits),
        (EngineKind::Acp(AcpFlavor::Grok), "default" | "ask") => Some(Supervised),
        (EngineKind::Acp(AcpFlavor::Grok), "always-approve") => Some(FullAccess),
        (EngineKind::Acp(AcpFlavor::Agy), "default") => Some(Supervised),
        (EngineKind::Acp(AcpFlavor::Agy), "accept-edits") => Some(AcceptEdits),
        (EngineKind::Acp(AcpFlavor::Agy), "auto") => Some(Auto),
        (EngineKind::Acp(_), "default") => Some(Supervised),
        (EngineKind::Acp(_), "accept-edits" | "acceptEdits") => Some(AcceptEdits),
        _ => None,
    }
}

pub fn migrate_saved(
    engine: EngineKind,
    engine_mode: Option<&str>,
    permission_mode: Option<&str>,
) -> Option<MistyMode> {
    let engine_mode = engine_mode.map(str::trim).filter(|value| !value.is_empty());
    let permission_mode = permission_mode
        .map(str::trim)
        .filter(|value| !value.is_empty());
    engine_mode
        .and_then(|value| MistyMode::from_id(value).or_else(|| legacy_engine_mode(engine, value)))
        .or_else(|| {
            permission_mode
                .and_then(|value| MistyMode::from_id(value).or_else(|| legacy_permission(value)))
        })
}

#[cfg(test)]
#[path = "modes_tests.rs"]
mod tests;
