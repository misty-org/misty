// Freeze each proposed operation at approval time. Display summaries may be
// shortened and timeline items can change. Incomplete actions stay deny-only.
use crate::engine::approvals::RequestKind;
use crate::engine::items::{FileChangeDetail, FileChangeKind, ItemBody};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_REVIEW_BYTES: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ApprovalAction {
    Command {
        command: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    FileChange {
        changes: Vec<ReviewChange>,
    },
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ReviewChange {
    Add {
        path: String,
        diff: String,
    },
    Update {
        path: String,
        diff: String,
    },
    Delete {
        path: String,
        diff: String,
    },
    Move {
        path: String,
        move_to: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        diff: Option<String>,
    },
    Write {
        path: String,
        after: String,
    },
    Edit {
        path: String,
        before: String,
        after: String,
        replace_all: bool,
    },
}

fn nonempty(s: &str) -> bool {
    !s.trim().is_empty() && !s.contains('\0')
}

impl ReviewChange {
    fn valid(&self) -> bool {
        match self {
            Self::Add { path, diff }
            | Self::Update { path, diff }
            | Self::Delete { path, diff } => nonempty(path) && nonempty(diff),
            Self::Move {
                path,
                move_to,
                diff,
            } => {
                nonempty(path)
                    && nonempty(move_to)
                    && !diff.as_deref().is_some_and(|d| d.contains('\0'))
            }
            Self::Write { path, after } => nonempty(path) && !after.contains('\0'),
            Self::Edit {
                path,
                before,
                after,
                ..
            } => nonempty(path) && !before.contains('\0') && !after.contains('\0'),
        }
    }
    fn patch(change: &FileChangeDetail) -> Option<Self> {
        let path = change.path.clone();
        let diff = change.diff.clone();
        Some(match change.kind {
            FileChangeKind::Add => Self::Add { path, diff: diff? },
            FileChangeKind::Update => Self::Update { path, diff: diff? },
            FileChangeKind::Delete => Self::Delete { path, diff: diff? },
            FileChangeKind::Move => Self::Move {
                path,
                move_to: change.move_to.clone()?,
                diff,
            },
            FileChangeKind::Unknown => return None,
        })
    }
    fn edit(path: &str, input: &Value) -> Option<Self> {
        Some(Self::Edit {
            path: path.to_owned(),
            before: input["old_string"].as_str()?.to_owned(),
            after: input["new_string"].as_str()?.to_owned(),
            replace_all: match input.get("replace_all") {
                Some(v) => v.as_bool()?,
                None => false,
            },
        })
    }
}

impl ApprovalAction {
    pub fn reviewable(&self, kind: RequestKind) -> bool {
        let matches = match (kind, self) {
            (RequestKind::Command, Self::Command { command, cwd }) => {
                nonempty(command) && cwd.as_deref().is_none_or(nonempty)
            }
            (RequestKind::FileChange, Self::FileChange { changes }) => {
                !changes.is_empty() && changes.iter().all(ReviewChange::valid)
            }
            _ => false,
        };
        matches && serde_json::to_vec(self).is_ok_and(|raw| raw.len() <= MAX_REVIEW_BYTES)
    }
    fn checked(action: Option<Self>, kind: RequestKind) -> Self {
        action
            .filter(|a| a.reviewable(kind))
            .unwrap_or(Self::Unavailable)
    }
    pub(crate) fn claude(tool: &str, input: &Value, kind: RequestKind) -> Self {
        let parse = || -> Option<Self> {
            if tool == "Bash" {
                if ["dangerouslyDisableSandbox", "run_in_background"]
                    .iter()
                    .any(|key| input.get(*key).is_some_and(|value| value != false))
                {
                    return None;
                }
                return Some(Self::Command {
                    command: input["command"].as_str()?.into(),
                    cwd: None,
                });
            }
            let path = input["file_path"].as_str()?;
            let changes = match tool {
                "Write" => vec![ReviewChange::Write {
                    path: path.into(),
                    after: input["content"].as_str()?.into(),
                }],
                "Edit" => vec![ReviewChange::edit(path, input)?],
                "MultiEdit" => {
                    let edits = input["edits"].as_array()?;
                    if edits.len().saturating_mul(path.len().saturating_add(1)) > MAX_REVIEW_BYTES {
                        return None;
                    }
                    edits
                        .iter()
                        .map(|edit| ReviewChange::edit(path, edit))
                        .collect::<Option<Vec<_>>>()?
                }
                _ => return None,
            };
            Some(Self::FileChange { changes })
        };
        Self::checked(parse(), kind)
    }
    pub(crate) fn codex(kind: RequestKind, params: &Value, target: Option<&ItemBody>) -> Self {
        let parse = || -> Option<Self> {
            match kind {
                RequestKind::Command => {
                    if !params["additionalPermissions"].is_null()
                        || !params["networkApprovalContext"].is_null()
                        || (!params["kind"].is_null() && params["kind"] != "command")
                        || (!params["availableDecisions"].is_null()
                            && !params["availableDecisions"]
                                .as_array()?
                                .iter()
                                .any(|v| v == "accept"))
                    {
                        return None;
                    }
                    let (target_command, target_cwd) = match target {
                        Some(ItemBody::Command { command, cwd, .. }) => (
                            Some(command.as_str()).filter(|v| !v.is_empty()),
                            cwd.as_deref(),
                        ),
                        None => (None, None),
                        _ => return None,
                    };
                    let resolve = |key: &str, expected: Option<&str>| -> Option<Option<String>> {
                        let value = match params.get(key) {
                            Some(v) if !v.is_null() => Some(v.as_str()?),
                            _ => None,
                        };
                        if matches!((value,expected),(Some(a),Some(b)) if a!=b) {
                            return None;
                        }
                        Some(value.or(expected).map(str::to_owned))
                    };
                    Some(Self::Command {
                        command: resolve("command", target_command)??,
                        cwd: resolve("cwd", target_cwd)?,
                    })
                }
                RequestKind::FileChange if params["grantRoot"].is_null() => {
                    let ItemBody::FileChange { changes, .. } = target? else {
                        return None;
                    };
                    Some(Self::FileChange {
                        changes: changes
                            .iter()
                            .map(ReviewChange::patch)
                            .collect::<Option<Vec<_>>>()?,
                    })
                }
                _ => None,
            }
        };
        Self::checked(parse(), kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn review_never_truncates_the_end_of_a_command() {
        let cmd = format!("{}\necho end", "a".repeat(800));
        let action = ApprovalAction::claude("Bash", &json!({"command":cmd}), RequestKind::Command);
        assert_eq!(
            serde_json::to_value(action).unwrap(),
            json!({"type":"command","command":cmd})
        );
        for value in [
            json!({"command":"x".repeat(MAX_REVIEW_BYTES)}),
            json!({"command":"x","dangerouslyDisableSandbox":true}),
            json!({"command":"x","run_in_background":true}),
            json!({"command":"   "}),
            json!({"command":"a\0b"}),
        ] {
            assert_eq!(
                ApprovalAction::claude("Bash", &value, RequestKind::Command),
                ApprovalAction::Unavailable
            );
        }
    }

    #[test]
    fn edit_includes_both_exact_sides_and_replace_all_scope() {
        let input = json!({"file_path":"a","old_string":" x\n","new_string":"","replace_all":true});
        let action = ApprovalAction::claude("Edit", &input, RequestKind::FileChange);
        assert_eq!(
            serde_json::to_value(action).unwrap(),
            json!({
                "type":"file_change","changes":[{"path":"a","kind":"edit","before":" x\n","after":"","replaceAll":true}]
            })
        );
        let missing = json!({"file_path":"a","edits":[input,{"old_string":"a"}]});
        assert_eq!(
            ApprovalAction::claude("MultiEdit", &missing, RequestKind::FileChange),
            ApprovalAction::Unavailable
        );
    }

    #[test]
    fn codex_rejects_ambiguous_commands_and_broader_permissions() {
        let target = ItemBody::Command {
            command: "ls".into(),
            cwd: Some("/project".into()),
            output: None,
            output_truncated: false,
            exit_code: None,
            failed_output: false,
        };
        let action = ApprovalAction::codex(RequestKind::Command, &json!({}), Some(&target));
        assert_eq!(
            serde_json::to_value(action).unwrap(),
            json!({"type":"command","command":"ls","cwd":"/project"})
        );
        for params in [
            json!({"command":"other"}),
            json!({"command":"ls","cwd":"/other"}),
            json!({"additionalPermissions":{"network":true}}),
            json!({"kind":"writeStdin"}),
            json!({"networkApprovalContext":{"host":"localhost"}}),
            json!({"availableDecisions":["cancel"]}),
        ] {
            assert_eq!(
                ApprovalAction::codex(RequestKind::Command, &params, Some(&target)),
                ApprovalAction::Unavailable
            );
        }
        assert_eq!(
            ApprovalAction::codex(RequestKind::Command, &json!({}), None),
            ApprovalAction::Unavailable
        );
    }

    #[test]
    fn codex_file_review_requires_every_operation_and_respects_moves() {
        let mut body = ItemBody::FileChange {
            path: "a".into(),
            additions: None,
            deletions: None,
            diff: None,
            changes: vec![
                FileChangeDetail {
                    path: "a".into(),
                    kind: FileChangeKind::Move,
                    move_to: Some("b".into()),
                    diff: None,
                },
                FileChangeDetail {
                    path: "c".into(),
                    kind: FileChangeKind::Update,
                    move_to: None,
                    diff: Some("-x\n+y\n".into()),
                },
            ],
        };
        let review = |params: &Value, target: &ItemBody| {
            ApprovalAction::codex(RequestKind::FileChange, params, Some(target))
        };
        let action = review(&json!({}), &body);
        assert_eq!(
            serde_json::to_value(action).unwrap(),
            json!({"type":"file_change","changes":[
                {"path":"a","kind":"move","moveTo":"b"},
                {"path":"c","kind":"update","diff":"-x\n+y\n"},
            ]})
        );
        assert_eq!(
            review(&json!({"grantRoot":"/"}), &body),
            ApprovalAction::Unavailable
        );
        if let ItemBody::FileChange { changes, .. } = &mut body {
            changes[1].diff = None;
        }
        assert_eq!(review(&json!({}), &body), ApprovalAction::Unavailable);
        assert_eq!(
            ApprovalAction::codex(RequestKind::FileChange, &json!({}), None),
            ApprovalAction::Unavailable
        );
    }
}
