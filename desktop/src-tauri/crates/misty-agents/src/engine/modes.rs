use serde::{Deserialize, Serialize};

use crate::engine::capabilities::Capabilities;
use crate::engine::engine::EngineKind;
use crate::engine::providers;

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
        match id.trim() {
            "auto_judge" | "auto-judge" | "judge" => Some(Self::Auto),
            trimmed => Self::ALL.into_iter().find(|mode| mode.id() == trimmed),
        }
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

/// The agent's own name for accepting edits, if it lists such a mode.
pub fn accept_edits_id(acp_modes: &[String]) -> Option<&str> {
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
    let trust = providers::of(engine).trust(acp_modes);
    let plan = caps.planning.emits_proposed_plan;
    let full_access = sandboxed && trust.full_access;
    let mut offered = vec![MistyMode::Supervised];
    if trust.accept_edits {
        offered.push(MistyMode::AcceptEdits);
    }
    if trust.auto {
        offered.push(MistyMode::Auto);
    }
    if plan {
        offered.push(MistyMode::Plan);
    }
    if full_access {
        offered.push(MistyMode::FullAccess);
    }
    let default = if trust.accept_edits {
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
    let listed = if acp_modes.is_empty() {
        claude_reported
    } else {
        acp_modes
    };
    providers::of(engine).native_mode(mode, listed)
}

/// The mode of an agent that calls its modes by the usual names.
pub fn by_usual_name(mode: MistyMode, listed: &[String]) -> NativeMode {
    let id = match mode {
        MistyMode::Supervised => "default",
        MistyMode::AcceptEdits => accept_edits_id(listed).unwrap_or("accept-edits"),
        MistyMode::Auto => "auto",
        MistyMode::Plan => "plan",
        MistyMode::FullAccess => "full-access",
    };
    NativeMode::Acp {
        mode_id: Some(id.to_owned()),
    }
}

#[cfg(test)]
#[path = "modes_tests.rs"]
mod tests;
