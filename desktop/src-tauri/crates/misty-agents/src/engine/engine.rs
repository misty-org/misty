use std::ffi::OsString;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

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
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::Generic => "acp",
            Self::Grok => "grok",
            Self::Agy => "agy",
            Self::Gemini => "gemini",
            Self::OpenCode => "opencode",
            Self::Cursor => "cursor-agent",
            Self::Kiro => "kiro-cli",
            Self::Pi => "pi",
            Self::Muse => "muse",
            Self::Fx => "fx",
            Self::Copilot => "copilot",
            Self::Droid => "droid",
            Self::QwenCode => "qwen",
            Self::Kimi => "kimi",
            Self::Goose => "goose",
            Self::Codebuddy => "codebuddy",
            Self::Omp => "omp",
            Self::Cline => "cline",
            Self::Kilo => "kilo",
            Self::Devin => "devin",
            Self::Hermes => "hermes",
            Self::Auggie => "auggie",
            Self::MimoCode => "mimo",
            Self::Dsh => "dsh",
            Self::QoderCn => "qoderclicn",
            Self::OpenCode2 => "opencode2",
            Self::Crush => "crush",
            Self::MiniMaxCode => "mcode",
            Self::Ante => "ante-acp",
            Self::Autohand => "autohand",
            Self::CommandCode => "command-code",
            Self::MistralVibe => "vibe-acp",
            Self::Qoder => "qodercli",
            Self::Amp => "amp",
            Self::Reasonix => "reasonix",
            Self::OpenRouter => "opencode",
            Self::HuggingFace => "opencode",
        }
    }

    pub fn default_args(self) -> &'static [&'static str] {
        match self {
            Self::Generic => &[],
            Self::Grok => &["acp"],
            Self::Agy => &["acp"],
            Self::Gemini => &["--acp", "--approval-mode", "default"],
            Self::OpenCode => &["acp"],
            Self::Cursor => &["acp"],
            // Kiro's default server speaks an older protocol, so its current one is asked for.
            Self::Kiro => &["acp", "--agent-engine=v3", "--auth-method=cli"],
            Self::Pi => &["--mode", "rpc"],
            Self::Muse => &[],
            Self::Fx => &["acp"],
            Self::Copilot => &["--acp"],
            Self::Droid => &["exec", "--output-format", "acp"],
            Self::QwenCode => &["--acp"],
            Self::Kimi => &["acp"],
            Self::Goose => &["acp"],
            Self::Codebuddy => &["--acp"],
            Self::Omp => &["acp"],
            Self::Cline => &["--acp"],
            Self::Kilo => &["acp"],
            // A shared background process would keep the environment of whoever started it.
            Self::Devin => &["acp", "--process-model", "in-process"],
            Self::Hermes => &["acp"],
            Self::Auggie => &["--acp"],
            Self::MimoCode => &["acp"],
            Self::Dsh => &["--profile", "acp"],
            Self::QoderCn => &["--acp"],
            Self::OpenCode2 => &["acp"],
            Self::Crush => &["acp"],
            Self::MiniMaxCode => &["acp"],
            Self::Ante => &[],
            Self::Autohand => &["--acp"],
            Self::CommandCode => &["acp"],
            Self::MistralVibe => &[],
            Self::Qoder => &["--acp"],
            Self::Amp => &["--execute", "--stream-json"],
            Self::Reasonix => &["acp"],
            Self::OpenRouter => &["acp"],
            Self::HuggingFace => &["acp"],
        }
    }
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

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Acp(AcpFlavor::Grok) => "grok",
            Self::Acp(AcpFlavor::Agy) => "agy",
            Self::Acp(AcpFlavor::Gemini) => "gemini",
            Self::Acp(AcpFlavor::OpenCode) => "opencode",
            Self::Acp(AcpFlavor::Cursor) => "cursor",
            Self::Acp(AcpFlavor::Kiro) => "kiro",
            Self::Acp(AcpFlavor::Pi) => "pi",
            Self::Acp(AcpFlavor::Muse) => "muse",
            Self::Acp(AcpFlavor::Fx) => "fx",
            Self::Acp(AcpFlavor::Copilot) => "copilot",
            Self::Acp(AcpFlavor::Droid) => "droid",
            Self::Acp(AcpFlavor::QwenCode) => "qwen-code",
            Self::Acp(AcpFlavor::Kimi) => "kimi",
            Self::Acp(AcpFlavor::Goose) => "goose",
            Self::Acp(AcpFlavor::Codebuddy) => "codebuddy",
            Self::Acp(AcpFlavor::Omp) => "omp",
            Self::Acp(AcpFlavor::Cline) => "cline",
            Self::Acp(AcpFlavor::Kilo) => "kilo",
            Self::Acp(AcpFlavor::Devin) => "devin",
            Self::Acp(AcpFlavor::Hermes) => "hermes",
            Self::Acp(AcpFlavor::Auggie) => "aug",
            Self::Acp(AcpFlavor::MimoCode) => "mimo-code",
            Self::Acp(AcpFlavor::Dsh) => "dsh",
            Self::Acp(AcpFlavor::QoderCn) => "qoder-cn",
            Self::Acp(AcpFlavor::OpenCode2) => "opencode2",
            Self::Acp(AcpFlavor::Crush) => "crush",
            Self::Acp(AcpFlavor::MiniMaxCode) => "minimax-code",
            Self::Acp(AcpFlavor::Ante) => "ante",
            Self::Acp(AcpFlavor::Autohand) => "autohand",
            Self::Acp(AcpFlavor::CommandCode) => "command-code",
            Self::Acp(AcpFlavor::MistralVibe) => "mistral-vibe",
            Self::Acp(AcpFlavor::Qoder) => "qoder",
            Self::Acp(AcpFlavor::Amp) => "amp",
            Self::Acp(AcpFlavor::Reasonix) => "reasonix",
            Self::Acp(AcpFlavor::OpenRouter) => "openrouter",
            Self::Acp(AcpFlavor::HuggingFace) => "huggingface",
            Self::Acp(AcpFlavor::Generic) => "acp",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Acp(AcpFlavor::Grok) => "Grok Build",
            Self::Acp(AcpFlavor::Agy) => "Antigravity",
            Self::Acp(AcpFlavor::Gemini) => "Gemini CLI",
            Self::Acp(AcpFlavor::OpenCode) => "OpenCode",
            Self::Acp(AcpFlavor::Cursor) => "Cursor",
            Self::Acp(AcpFlavor::Kiro) => "Kiro",
            Self::Acp(AcpFlavor::Pi) => "Pi",
            Self::Acp(AcpFlavor::Muse) => "Muse",
            Self::Acp(AcpFlavor::Fx) => "fx",
            Self::Acp(AcpFlavor::Copilot) => "GitHub Copilot",
            Self::Acp(AcpFlavor::Droid) => "Droid",
            Self::Acp(AcpFlavor::QwenCode) => "Qwen Code",
            Self::Acp(AcpFlavor::Kimi) => "Kimi",
            Self::Acp(AcpFlavor::Goose) => "Goose",
            Self::Acp(AcpFlavor::Codebuddy) => "CodeBuddy",
            Self::Acp(AcpFlavor::Omp) => "OMP",
            Self::Acp(AcpFlavor::Cline) => "Cline",
            Self::Acp(AcpFlavor::Kilo) => "Kilocode",
            Self::Acp(AcpFlavor::Devin) => "Devin",
            Self::Acp(AcpFlavor::Hermes) => "Hermes",
            Self::Acp(AcpFlavor::Auggie) => "Auggie",
            Self::Acp(AcpFlavor::MimoCode) => "MiMo Code",
            Self::Acp(AcpFlavor::Dsh) => "DeepSeek Harness",
            Self::Acp(AcpFlavor::QoderCn) => "Qoder CLI China",
            Self::Acp(AcpFlavor::OpenCode2) => "OpenCode 2",
            Self::Acp(AcpFlavor::Crush) => "Crush",
            Self::Acp(AcpFlavor::MiniMaxCode) => "MiniMax Code",
            Self::Acp(AcpFlavor::Ante) => "Ante",
            Self::Acp(AcpFlavor::Autohand) => "Autohand Code",
            Self::Acp(AcpFlavor::CommandCode) => "Command Code",
            Self::Acp(AcpFlavor::MistralVibe) => "Mistral Vibe",
            Self::Acp(AcpFlavor::Qoder) => "Qoder CLI",
            Self::Acp(AcpFlavor::Amp) => "Amp",
            Self::Acp(AcpFlavor::Reasonix) => "Reasonix",
            Self::Acp(AcpFlavor::OpenRouter) => "OpenRouter",
            Self::Acp(AcpFlavor::HuggingFace) => "Hugging Face",
            Self::Acp(AcpFlavor::Generic) => "ACP",
        }
    }

    pub fn binary_name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Acp(flavor) => flavor.binary_name(),
        }
    }

    pub fn default_args(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &[],
            Self::Codex => &["app-server"],
            Self::Acp(flavor) => flavor.default_args(),
        }
    }

    pub fn command_spec(self, cwd: PathBuf, extra_args: &[OsString]) -> CommandSpec {
        let mut args: Vec<OsString> = self.default_args().iter().map(OsString::from).collect();
        for arg in extra_args {
            if !args.contains(arg) {
                args.push(arg.clone());
            }
        }
        CommandSpec {
            program: PathBuf::from(self.binary_name()),
            args,
            env: Vec::new(),
            cwd,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim().to_ascii_lowercase().as_str() {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "grok" => Some(Self::GROK),
            "agy" => Some(Self::AGY),
            "gemini" => Some(Self::GEMINI),
            "opencode" => Some(Self::OPENCODE),
            "cursor" => Some(Self::CURSOR),
            "kiro" => Some(Self::KIRO),
            "pi" => Some(Self::PI),
            "muse" => Some(Self::MUSE),
            "fx" => Some(Self::FX),
            "copilot" => Some(Self::COPILOT),
            "droid" => Some(Self::DROID),
            "qwen-code" => Some(Self::QWEN_CODE),
            "kimi" => Some(Self::KIMI),
            "goose" => Some(Self::GOOSE),
            "codebuddy" => Some(Self::CODEBUDDY),
            "omp" => Some(Self::OMP),
            "cline" => Some(Self::CLINE),
            "kilo" => Some(Self::KILO),
            "devin" => Some(Self::DEVIN),
            "hermes" => Some(Self::HERMES),
            "aug" => Some(Self::AUGGIE),
            "mimo-code" => Some(Self::MIMO_CODE),
            "dsh" => Some(Self::DSH),
            "qoder-cn" => Some(Self::QODER_CN),
            "opencode2" => Some(Self::OPENCODE2),
            "crush" => Some(Self::CRUSH),
            "minimax-code" => Some(Self::MINIMAX_CODE),
            "ante" => Some(Self::ANTE),
            "autohand" => Some(Self::AUTOHAND),
            "command-code" => Some(Self::COMMAND_CODE),
            "mistral-vibe" => Some(Self::MISTRAL_VIBE),
            "qoder" => Some(Self::QODER),
            "amp" => Some(Self::AMP),
            "reasonix" => Some(Self::REASONIX),
            "openrouter" => Some(Self::OPENROUTER),
            "huggingface" => Some(Self::HUGGINGFACE),
            "acp" => Some(Self::ACP),
            _ => None,
        }
    }

    /// Why this agent can't hold a chat in Misty, or `None` when it can. Its terminal still works.
    pub fn chat_problem(self) -> Option<&'static str> {
        match self {
            Self::MUSE => Some(
                "Muse has no way for Misty to run it as a chat. Open it in a terminal instead.",
            ),
            _ => None,
        }
    }

    /// Whether the agent can be made to ask before every edit and command. Hermes runs commands it
    /// finds harmless without asking, and MiniMax Code edits files in its folder. Neither has a
    /// setting that changes this.
    pub fn asks_first(self) -> bool {
        self.does_unasked().is_none()
    }

    /// What the agent does without asking even in its strictest mode, to follow its name.
    pub fn does_unasked(self) -> Option<&'static str> {
        match self {
            Self::HERMES => Some("runs some commands"),
            Self::MINIMAX_CODE => Some("edits files in its folder"),
            _ => None,
        }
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
        assert_eq!(refused, ["muse"]);
    }
}
