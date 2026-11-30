use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    Native,
    Covered,
    Absent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Concepts {
    pub fork_at_turn: Support,
    pub helpers: Support,
    pub task_list: Support,
    pub plan: Support,
    pub rewind: Support,
}

impl Concepts {
    pub const BASE: Self = Self {
        fork_at_turn: Support::Covered,
        helpers: Support::Absent,
        task_list: Support::Absent,
        plan: Support::Absent,
        rewind: Support::Covered,
    };

    pub const ACP: Self = Self {
        task_list: Support::Native,
        ..Self::BASE
    };
}

pub(crate) fn of(engine: &str) -> Option<Concepts> {
    super::engine_by_id(engine).map(|engine| engine.concepts())
}

#[tauri::command]
pub async fn engine_concepts(webview: tauri::Webview, engine: String) -> Result<Concepts, String> {
    super::commands::person_window(&webview)?;
    of(engine.trim()).ok_or_else(|| "That engine has no adapter.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_engine_names_each_concept() {
        let claude = of("claude").unwrap();
        assert_eq!(claude.task_list, Support::Native);
        assert_eq!(claude.plan, Support::Native);
        assert_eq!(claude.fork_at_turn, Support::Covered);
        let codex = of("codex").unwrap();
        assert_eq!(codex.fork_at_turn, Support::Native);
        assert_eq!(codex.helpers, Support::Native);
        for engine in [
            "agy", "grok", "kimi", "gemini", "qwen", "hermes", "minimax", "qoder",
        ] {
            assert_eq!(of(engine).unwrap().task_list, Support::Native, "{engine}");
        }
        assert_eq!(of("grok").unwrap().helpers, Support::Native);
        assert_eq!(of("grok").unwrap().plan, Support::Native);
        assert_eq!(of("agy").unwrap().helpers, Support::Native);
        assert!(of("nobody").is_none());
        let shown = serde_json::to_value(claude).unwrap();
        assert_eq!(shown["fork_at_turn"], "covered");
        assert_eq!(shown["helpers"], "native");
    }
}
