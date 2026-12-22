use super::*;

#[derive(Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextCategory {
    pub name: String,
    pub tokens: u64,
    pub kind: String,
}

#[derive(Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBreakdown {
    pub model: String,
    pub used: u64,
    pub window: u64,
    pub auto_compact_at: Option<u64>,
    pub categories: Vec<ContextCategory>,
}

pub(super) fn breakdown(answer: &Value) -> ContextBreakdown {
    let number = |key: &str| answer.get(key).and_then(Value::as_u64).unwrap_or(0);
    let auto_compact_at = (answer.get("isAutoCompactEnabled").and_then(Value::as_bool)
        == Some(true))
    .then(|| answer.get("autoCompactThreshold").and_then(Value::as_u64))
    .flatten();
    ContextBreakdown {
        model: field(answer, "model"),
        used: number("totalTokens"),
        window: number("maxTokens"),
        auto_compact_at,
        categories: list(answer, "categories")
            .iter()
            .map(|category| ContextCategory {
                name: field(category, "name"),
                tokens: category.get("tokens").and_then(Value::as_u64).unwrap_or(0),
                kind: match field(category, "kind").as_str() {
                    "" => "used".to_string(),
                    kind => kind.to_string(),
                },
            })
            .filter(|category| !category.name.is_empty())
            .collect(),
    }
}

