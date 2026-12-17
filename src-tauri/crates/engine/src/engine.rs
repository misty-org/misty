use std::ffi::OsString;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::transport::CommandSpec;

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
        }
    }

    pub fn default_args(self) -> &'static [&'static str] {
        match self {
            Self::Generic => &[],
            Self::Grok => &["acp"],
            Self::Agy => &["acp"],
            // Orca's gemini-acp-launch-spec.ts overrides any saved defaultApprovalMode.
            Self::Gemini => &["--acp", "--approval-mode", "default"],
            Self::OpenCode => &["acp"],
            Self::Cursor => &["acp"],
            Self::Kiro => &["acp"],
            Self::Pi => &["--mode", "acp"],
            Self::Muse => &["acp"],
            Self::Fx => &["acp"],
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
    pub const ACP: Self = Self::Acp(AcpFlavor::Generic);

    pub const ALL: [Self; 12] = [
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
        let mut args: Vec<OsString> = self
            .default_args()
            .iter()
            .map(OsString::from)
            .collect();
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
            "acp" => Some(Self::ACP),
            _ => None,
        }
    }

    pub fn is_acp(self) -> bool {
        matches!(self, Self::Acp(_))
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
        let pi = EngineKind::PI.command_spec(cwd, &[]);
        assert_eq!(pi.program, PathBuf::from("pi"));
        assert_eq!(
            pi.args,
            vec![OsString::from("--mode"), OsString::from("acp")]
        );
    }
}
