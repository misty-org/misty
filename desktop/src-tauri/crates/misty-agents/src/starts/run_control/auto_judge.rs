//! Judge-backed Auto mode evaluator.
//!
//! Strict evaluation order (fail-closed):
//! 1. Hardcoded guardrails (SECURITY.md): payments, form submissions, permanent deletion,
//!    destructive commands, security/account changes, secrets/keychains/system folders,
//!    execution-defining & policy files, and private-data exfiltration. NEVER overridable by
//!    plain-language rules or the judge model.
//! 2. Compiled plain-language rules (personal + repo `.misty/auto-policy.md`, stricter wins):
//!    `Never allow` -> Deny, `Ask first` -> Ask, personal `Always allow` -> Allow.
//! 3. Judge model invocation (or Claude's built-in classifier when configured):
//!    invoked with no tools, strict JSON verdict, short timeout, ALWAYS failing closed to Ask.
//! 4. Every decision is persisted to `decision_log` with secrets redacted.

use super::auto_policy::{self, ClaudeReviewer};
use misty_core::storage::store::Store;

/// Whether Claude Code runs in Auto (judge) mode should pass Claude's own classifier flag
/// (`--permission-mode auto`) instead of routing through Misty's judge.
pub fn claude_uses_own_classifier(store: &Store, account: &str) -> bool {
    let (config, _) = auto_policy::load_config_and_personal(store, account);
    config.enabled && config.claude_reviewer == ClaudeReviewer::ClaudeClassifier
}
