//! GitHub GraphQL via a pinned CLI host. Never expose the raw provider error.
use super::*;
use serde_json::json;
const ERROR: &str = UNAVAILABLE;
pub(super) async fn execute(query: &str, variables: Value) -> Result<Value, String> {
    let input =
        serde_json::to_vec(&json!({"query":query,"variables":variables})).map_err(|_| ERROR)?;
    let raw = cli_with_input(
        "gh",
        &["api", "--hostname", "github.com", "graphql", "--input", "-"],
        &neutral_dir()?,
        Some(input),
    )
    .await
    .map_err(|_| ERROR)?;
    envelope(&raw)
}
fn envelope(raw: &str) -> Result<Value, String> {
    let mut body: Value = serde_json::from_str(raw).map_err(|_| ERROR)?;
    if !body["data"].is_object()
        || (!body["errors"].is_null() && !body["errors"].as_array().is_some_and(Vec::is_empty))
    {
        return Err(ERROR.into());
    }
    Ok(body["data"].take())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_partial_graphql_results_and_redacts_server_errors() {
        for raw in [
            r#"{"data":{"owner":{}},"errors":[{"message":"private"}]}"#,
            r#"{"errors":[]}"#,
            "private",
        ] {
            assert_eq!(envelope(raw).unwrap_err(), ERROR);
        }
        assert_eq!(
            envelope(r#"{"data":{"id":"expected"}}"#).unwrap()["id"],
            "expected"
        );
    }
}
