use std::ffi::OsString;

use serde::{Deserialize, Serialize};

use crate::engine::harness::Provider;
use crate::engine::providers;

/// Each agent once: its flavor, its `EngineKind` by name, and how it is saved.
macro_rules! acp_agents {
    ($($flavor:ident $name:ident $saved:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum AcpFlavor {
            $(#[serde(rename = $saved)] $flavor,)*
        }

        impl EngineKind {
            $(pub const $name: Self = Self::Acp(AcpFlavor::$flavor);)*

            pub const ALL: [Self; 2 + [$($saved),*].len()] =
                [Self::Claude, Self::Codex, $(Self::$name),*];
        }
    };
}

acp_agents! {
    Grok GROK "grok",
    Agy AGY "agy",
    Gemini GEMINI "gemini",
    OpenCode OPENCODE "opencode",
    Cursor CURSOR "cursor",
    Kiro KIRO "kiro",
    Pi PI "pi",
    Muse MUSE "muse",
    Fx FX "fx",
    Copilot COPILOT "copilot",
    Droid DROID "droid",
    QwenCode QWEN_CODE "qwen-code",
    Kimi KIMI "kimi",
    Goose GOOSE "goose",
    Codebuddy CODEBUDDY "codebuddy",
    Omp OMP "omp",
    Cline CLINE "cline",
    Kilo KILO "kilo",
    Devin DEVIN "devin",
    Hermes HERMES "hermes",
    Auggie AUGGIE "aug",
    MimoCode MIMO_CODE "mimo-code",
    Dsh DSH "dsh",
    QoderCn QODER_CN "qoder-cn",
    OpenCode2 OPENCODE2 "opencode2",
    Crush CRUSH "crush",
    MiniMaxCode MINIMAX_CODE "minimax-code",
    Ante ANTE "ante",
    Autohand AUTOHAND "autohand",
    CommandCode COMMAND_CODE "command-code",
    MistralVibe MISTRAL_VIBE "mistral-vibe",
    Qoder QODER "qoder",
    Amp AMP "amp",
    Reasonix REASONIX "reasonix",
    OpenRouter OPENROUTER "openrouter",
    HuggingFace HUGGINGFACE "huggingface",
    Generic ACP "generic",
}

impl AcpFlavor {
    pub fn default_args(self) -> &'static [&'static str] {
        EngineKind::Acp(self).default_args()
    }
}

/// What a program is always started with, and what is added this time.
pub fn with_extra(usual: &[&str], extra: &[OsString]) -> Vec<OsString> {
    let mut args: Vec<OsString> = usual.iter().map(OsString::from).collect();
    for arg in extra {
        if !args.contains(arg) {
            args.push(arg.clone());
        }
    }
    args
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "engine", content = "flavor", rename_all = "snake_case")]
pub enum EngineKind {
    Claude,
    Codex,
    Acp(AcpFlavor),
}

impl EngineKind {
    fn provider(self) -> &'static dyn Provider {
        providers::of(self)
    }

    pub fn id(self) -> &'static str {
        self.provider().id()
    }

    pub fn display_name(self) -> &'static str {
        self.provider().name()
    }

    pub fn binary_name(self) -> &'static str {
        self.provider().binary()
    }

    pub fn default_args(self) -> &'static [&'static str] {
        self.provider().args()
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim();
        Self::ALL
            .into_iter()
            .find(|kind| kind.id().eq_ignore_ascii_case(id))
    }

    /// Whether the agent can be made to ask before every edit and command. Some do a few things alone and have no
    /// setting that changes it.
    pub fn asks_first(self) -> bool {
        self.does_unasked().is_none()
    }

    /// What the agent does without asking even in its strictest mode, to follow its name.
    pub fn does_unasked(self) -> Option<&'static str> {
        self.provider().does_unasked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        for kind in EngineKind::ALL {
            assert_eq!(EngineKind::from_id(kind.id()), Some(kind));
            assert!(!kind.display_name().is_empty());
            assert!(!kind.binary_name().is_empty());
        }
        assert_eq!(EngineKind::from_id("misty"), None);
    }

    #[test]
    fn serializes_with_flavor() {
        let value = serde_json::to_value(EngineKind::GROK).unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "engine": "acp", "flavor": "grok" })
        );
        let value = serde_json::to_value(EngineKind::OPENCODE).unwrap();
        assert_eq!(
            value,
            serde_json::json!({ "engine": "acp", "flavor": "opencode" })
        );
        let value = serde_json::to_value(EngineKind::Claude).unwrap();
        assert_eq!(value, serde_json::json!({ "engine": "claude" }));
        let back: EngineKind = serde_json::from_value(value).unwrap();
        assert_eq!(back, EngineKind::Claude);

        for kind in EngineKind::ALL {
            let serialized = serde_json::to_value(kind).unwrap();
            let round_tripped: EngineKind = serde_json::from_value(serialized).unwrap();
            assert_eq!(round_tripped, kind);
        }
    }
}
