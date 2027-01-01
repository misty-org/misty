use std::ffi::OsString;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::engine::harness::Provider;
use crate::engine::providers;
use crate::engine::transport::CommandSpec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpFlavor {
    Generic,
    Grok,
    Agy,
    Gemini,
    #[serde(rename = "opencode")]
    OpenCode,
    Cursor,
    Kiro,
    Pi,
    Muse,
    Fx,
    Copilot,
    Droid,
    #[serde(rename = "qwen-code")]
    QwenCode,
    Kimi,
    Goose,
    Codebuddy,
    Omp,
    Cline,
    Kilo,
    Devin,
    Hermes,
    #[serde(rename = "aug")]
    Auggie,
    #[serde(rename = "mimo-code")]
    MimoCode,
    Dsh,
    #[serde(rename = "qoder-cn")]
    QoderCn,
    #[serde(rename = "opencode2")]
    OpenCode2,
    #[serde(rename = "crush")]
    Crush,
    #[serde(rename = "minimax-code")]
    MiniMaxCode,
    #[serde(rename = "ante")]
    Ante,
    #[serde(rename = "autohand")]
    Autohand,
    #[serde(rename = "command-code")]
    CommandCode,
    #[serde(rename = "mistral-vibe")]
    MistralVibe,
    #[serde(rename = "qoder")]
    Qoder,
    #[serde(rename = "amp")]
    Amp,
    #[serde(rename = "reasonix")]
    Reasonix,
    #[serde(rename = "openrouter")]
    OpenRouter,
    #[serde(rename = "huggingface")]
    HuggingFace,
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
    pub const GROK: Self = Self::Acp(AcpFlavor::Grok);
    pub const AGY: Self = Self::Acp(AcpFlavor::Agy);
    pub const GEMINI: Self = Self::Acp(AcpFlavor::Gemini);
    pub const OPENCODE: Self = Self::Acp(AcpFlavor::OpenCode);
    pub const CURSOR: Self = Self::Acp(AcpFlavor::Cursor);
    pub const KIRO: Self = Self::Acp(AcpFlavor::Kiro);
    pub const PI: Self = Self::Acp(AcpFlavor::Pi);
    pub const MUSE: Self = Self::Acp(AcpFlavor::Muse);
    pub const FX: Self = Self::Acp(AcpFlavor::Fx);
    pub const COPILOT: Self = Self::Acp(AcpFlavor::Copilot);
    pub const DROID: Self = Self::Acp(AcpFlavor::Droid);
    pub const QWEN_CODE: Self = Self::Acp(AcpFlavor::QwenCode);
    pub const KIMI: Self = Self::Acp(AcpFlavor::Kimi);
    pub const GOOSE: Self = Self::Acp(AcpFlavor::Goose);
    pub const CODEBUDDY: Self = Self::Acp(AcpFlavor::Codebuddy);
    pub const OMP: Self = Self::Acp(AcpFlavor::Omp);
    pub const CLINE: Self = Self::Acp(AcpFlavor::Cline);
    pub const KILO: Self = Self::Acp(AcpFlavor::Kilo);
    pub const DEVIN: Self = Self::Acp(AcpFlavor::Devin);
    pub const HERMES: Self = Self::Acp(AcpFlavor::Hermes);
    pub const AUGGIE: Self = Self::Acp(AcpFlavor::Auggie);
    pub const MIMO_CODE: Self = Self::Acp(AcpFlavor::MimoCode);
    pub const DSH: Self = Self::Acp(AcpFlavor::Dsh);
    pub const QODER_CN: Self = Self::Acp(AcpFlavor::QoderCn);
    pub const OPENCODE2: Self = Self::Acp(AcpFlavor::OpenCode2);
    pub const CRUSH: Self = Self::Acp(AcpFlavor::Crush);
    pub const MINIMAX_CODE: Self = Self::Acp(AcpFlavor::MiniMaxCode);
    pub const ANTE: Self = Self::Acp(AcpFlavor::Ante);
    pub const AUTOHAND: Self = Self::Acp(AcpFlavor::Autohand);
    pub const COMMAND_CODE: Self = Self::Acp(AcpFlavor::CommandCode);
    pub const MISTRAL_VIBE: Self = Self::Acp(AcpFlavor::MistralVibe);
    pub const QODER: Self = Self::Acp(AcpFlavor::Qoder);
    pub const AMP: Self = Self::Acp(AcpFlavor::Amp);
    pub const REASONIX: Self = Self::Acp(AcpFlavor::Reasonix);
    pub const OPENROUTER: Self = Self::Acp(AcpFlavor::OpenRouter);
    pub const HUGGINGFACE: Self = Self::Acp(AcpFlavor::HuggingFace);
    pub const ACP: Self = Self::Acp(AcpFlavor::Generic);

    pub const ALL: [Self; 39] = [
        Self::Claude,
        Self::Codex,
        Self::GROK,
        Self::AGY,
        Self::GEMINI,
        Self::OPENCODE,
        Self::CURSOR,
        Self::KIRO,
        Self::PI,
        Self::MUSE,
        Self::FX,
        Self::COPILOT,
        Self::DROID,
        Self::QWEN_CODE,
        Self::KIMI,
        Self::GOOSE,
        Self::CODEBUDDY,
        Self::OMP,
        Self::CLINE,
        Self::KILO,
        Self::DEVIN,
        Self::HERMES,
        Self::AUGGIE,
        Self::MIMO_CODE,
        Self::DSH,
        Self::QODER_CN,
        Self::OPENCODE2,
        Self::CRUSH,
        Self::MINIMAX_CODE,
        Self::ANTE,
        Self::AUTOHAND,
        Self::COMMAND_CODE,
        Self::MISTRAL_VIBE,
        Self::QODER,
        Self::AMP,
        Self::REASONIX,
        Self::OPENROUTER,
        Self::HUGGINGFACE,
        Self::ACP,
    ];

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

    pub fn command_spec(self, cwd: PathBuf, extra_args: &[OsString]) -> CommandSpec {
        CommandSpec {
            program: PathBuf::from(self.binary_name()),
            args: with_extra(self.default_args(), extra_args),
            env: Vec::new(),
            cwd,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let id = id.trim();
        Self::ALL
            .into_iter()
            .find(|kind| kind.id().eq_ignore_ascii_case(id))
    }

    /// Why this agent can't hold a chat in Misty, or `None` when it can. Its terminal still works.
    pub fn chat_problem(self) -> Option<&'static str> {
        self.provider().chat_problem()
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

    #[test]
    fn builds_valid_command_specs_for_all_engines() {
        let cwd = PathBuf::from("/tmp/workspace");
        for kind in EngineKind::ALL {
            let spec = kind.command_spec(cwd.clone(), &[OsString::from("--verbose")]);
            assert_eq!(spec.program, PathBuf::from(kind.binary_name()));
            assert_eq!(spec.cwd, cwd);
            assert!(spec.args.contains(&OsString::from("--verbose")));
            for default_arg in kind.default_args() {
                assert!(
                    spec.args.contains(&OsString::from(default_arg)),
                    "{kind:?} missing default arg {default_arg}"
                );
            }
        }
    }

    #[test]
    fn only_agents_misty_can_supervise_hold_a_chat() {
        let refused: Vec<&str> = EngineKind::ALL
            .into_iter()
            .filter(|kind| kind.chat_problem().is_some())
            .map(EngineKind::id)
            .collect();
        assert!(
            refused.is_empty(),
            "unexpected refused engines: {refused:?}"
        );
    }
}
