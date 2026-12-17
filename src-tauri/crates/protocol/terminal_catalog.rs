// IDs and executable aliases adapted from Orca's tui-agent-config.ts. See NOTICE.
// Keep the original five bincode discriminants in order. The remaining entries
// require a negotiated host capability and never select a structured provider.
macro_rules! terminal_agents {
    ($($variant:ident => $id:literal [$($bin:literal),+],)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum TerminalAgent {
            Claude, Codex, Agy, Grok, Gemini,
            $(#[serde(rename = $id)] $variant,)+
        }

        impl TerminalAgent {
            pub const CATALOG: &'static [Self] = &[$(Self::$variant,)+];

            pub fn is_catalog(self) -> bool {
                Self::CATALOG.contains(&self)
            }

            pub fn id(self) -> &'static str {
                match self {
                    Self::Claude => "claude",
                    Self::Codex => "codex",
                    Self::Agy => "agy",
                    Self::Grok => "grok",
                    Self::Gemini => "gemini",
                    $(Self::$variant => $id,)+
                }
            }

            pub fn executables(self) -> &'static [&'static str] {
                match self {
                    Self::Claude => &["claude"],
                    Self::Codex => &["codex"],
                    Self::Agy => &["agy"],
                    Self::Grok => &["grok"],
                    Self::Gemini => &["gemini"],
                    $(Self::$variant => &[$($bin),+],)+
                }
            }
        }
    };
}

terminal_agents! {
    Codebuddy => "codebuddy" ["codebuddy", "cbc"],
    Openclaude => "openclaude" ["openclaude"],
    Autohand => "autohand" ["autohand"],
    Ante => "ante" ["ante"],
    Trae => "trae" ["traecli"],
    Opencode => "opencode" ["opencode"],
    Opencode2 => "opencode2" ["opencode2"],
    MimoCode => "mimo-code" ["mimo"],
    MinimaxCode => "minimax-code" ["mcode"],
    Pi => "pi" ["pi"],
    Omp => "omp" ["omp"],
    PrimeAgent => "prime-agent" ["prime-agent"],
    Qoder => "qoder" ["qodercli", "qoder"],
    QoderCn => "qoder-cn" ["qoderclicn", "qodercn"],
    Aider => "aider" ["aider"],
    Goose => "goose" ["goose"],
    Amp => "amp" ["amp"],
    Kilo => "kilo" ["kilo"],
    Kiro => "kiro" ["kiro-cli"],
    Crush => "crush" ["crush"],
    Aug => "aug" ["auggie"],
    Cline => "cline" ["cline"],
    Freebuff => "freebuff" ["freebuff"],
    Codebuff => "codebuff" ["codebuff"],
    CommandCode => "command-code" ["command-code"],
    Continue => "continue" ["cn"],
    Cursor => "cursor" ["cursor-agent"],
    Droid => "droid" ["droid"],
    Kimi => "kimi" ["kimi", "kimi-code"],
    MistralVibe => "mistral-vibe" ["vibe", "mistral-vibe"],
    QwenCode => "qwen-code" ["qwen"],
    Rovo => "rovo" ["acli"],
    Hermes => "hermes" ["hermes"],
    Openclaw => "openclaw" ["openclaw"],
    Copilot => "copilot" ["copilot"],
    Muse => "muse" ["muse"],
    Dsh => "dsh" ["dsh-tui", "dst"],
    Zcode => "zcode" ["zcode"],
    Devin => "devin" ["devin"],
    Jcode => "jcode" ["jcode"],
    Reasonix => "reasonix" ["reasonix"],
    ClaudeAgentTeams => "claude-agent-teams" ["claude"],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_wire_ids_are_unique_and_append_only() {
        use TerminalAgent::*;
        let mut ids = std::collections::HashSet::new();
        let mut bins = std::collections::HashSet::new();
        for (index, engine) in [Claude, Codex, Agy, Grok, Gemini]
            .into_iter()
            .chain(TerminalAgent::CATALOG.iter().copied())
            .enumerate()
        {
            assert_eq!(engine.is_catalog(), index >= 5);
            assert!(ids.insert(engine.id()));
            assert_eq!(serde_json::to_value(engine).unwrap(), engine.id());
            let bytes = bincode::serde::encode_to_vec(engine, bincode::config::standard()).unwrap();
            assert_eq!(bytes, [index as u8]);
            for command in engine.executables() {
                assert!(bins.insert(command) || engine == ClaudeAgentTeams);
                assert!(command
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-'));
            }
        }
        for bad in [
            "--trust",
            "claude --teammate-mode auto",
            "cursor-agent",
            "codebuddy -y",
            "./amp",
        ] {
            assert!(serde_json::from_value::<TerminalAgent>(bad.into()).is_err());
        }
    }
}
