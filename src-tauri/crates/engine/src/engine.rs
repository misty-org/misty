use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcpFlavor {
    Generic,
    Grok,
    Agy,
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
    pub const ACP: Self = Self::Acp(AcpFlavor::Generic);

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Acp(AcpFlavor::Grok) => "grok",
            Self::Acp(AcpFlavor::Agy) => "agy",
            Self::Acp(AcpFlavor::Generic) => "acp",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id.trim() {
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "grok" => Some(Self::GROK),
            "agy" => Some(Self::AGY),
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
        for kind in [
            EngineKind::Claude,
            EngineKind::Codex,
            EngineKind::GROK,
            EngineKind::AGY,
            EngineKind::ACP,
        ] {
            assert_eq!(EngineKind::from_id(kind.id()), Some(kind));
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
        let value = serde_json::to_value(EngineKind::Claude).unwrap();
        assert_eq!(value, serde_json::json!({ "engine": "claude" }));
        let back: EngineKind = serde_json::from_value(value).unwrap();
        assert_eq!(back, EngineKind::Claude);
    }
}
