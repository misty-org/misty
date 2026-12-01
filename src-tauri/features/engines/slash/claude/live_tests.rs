use std::path::Path;

use super::super::{run, Context, Output};
use crate::engines::test_support::{scratch, Scratch};

mod tasks;

fn context(scratch: &Scratch, session: Option<&str>, args: &str) -> Context {
    scratch.context("claude", session, args)
}

fn local_session(folder: &Path) -> String {
    let output = std::process::Command::new("claude")
        .args(["-p", "/context", "--output-format", "json"])
        .current_dir(folder)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("claude runs");
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).expect("a JSON result");
    assert_eq!(
        result["num_turns"], 0,
        "a local command runs no turn: {result}"
    );
    assert_eq!(result["total_cost_usd"].as_f64(), Some(0.0), "{result}");
    result["session_id"]
        .as_str()
        .expect("a session id")
        .to_string()
}

async fn show(context: Context, name: &str) -> Result<Output, String> {
    let args = context.args.clone();
    let outcome = run(context, name).await;
    let shown = match &outcome {
        Ok(output) => serde_json::to_string_pretty(output).unwrap(),
        Err(error) => format!("ERROR: {error}"),
    };
    println!("\n===== /{name} {args}\n{shown}");
    outcome
}

const READ_ONLY: &[&str] = &[
    "status",
    "context",
    "memory",
    "hooks",
    "permissions",
    "sandbox",
    "skills",
    "plan",
    "help",
    "version",
    "doctor",
    "mcp",
    "tasks",
    "bashes",
];

#[tokio::test]
#[ignore = "runs the installed Claude Code CLI"]
async fn read_only_commands_without_a_session() {
    let scratch = scratch();
    let mut failed = Vec::new();
    for name in READ_ONLY {
        if show(context(&scratch, None, ""), name).await.is_err() {
            failed.push(*name);
        }
    }
    assert!(failed.is_empty(), "failed: {failed:?}");
}

#[tokio::test]
#[ignore = "runs the installed Claude Code CLI"]
async fn read_only_commands_in_a_session() {
    let scratch = scratch();
    let session = local_session(&scratch.folder);
    println!("session {session}");
    let mut failed = Vec::new();
    for name in READ_ONLY {
        if show(context(&scratch, Some(&session), ""), name)
            .await
            .is_err()
        {
            failed.push(*name);
        }
    }
    for (name, args) in [
        ("plan", "open"),
        ("plan", "add tests"),
        ("tasks", "stop nope"),
        ("tasks", "list everything"),
        ("mcp", "frobnicate"),
        ("mcp", "reconnect"),
        ("mcp", "reconnect no-such-server"),
    ] {
        let _ = show(context(&scratch, Some(&session), args), name).await;
    }
    assert!(failed.is_empty(), "failed: {failed:?}");
}

#[tokio::test]
#[ignore = "runs the installed Claude Code CLI"]
async fn rename_branch_and_fork_a_session() {
    let scratch = scratch();
    let session = local_session(&scratch.folder);
    println!("session {session}");
    let renamed = show(
        context(&scratch, Some(&session), "Live  test\nchat"),
        "rename",
    )
    .await
    .expect("rename");
    assert!(matches!(&renamed, Output::Rename { title } if title == "Live test chat"));
    let status = show(context(&scratch, Some(&session), ""), "status")
        .await
        .expect("status");
    let named = serde_json::to_string(&status).unwrap();
    assert!(
        named.contains("Live test chat"),
        "status should name the session"
    );

    let branched = show(context(&scratch, Some(&session), ""), "branch")
        .await
        .expect("branch");
    let Output::Fork {
        session: copy,
        title,
        prompt,
    } = &branched
    else {
        panic!("branch gives a fork");
    };
    assert_ne!(copy, &session);
    assert_eq!(title.as_deref(), Some("Live test chat (Branch)"));
    assert!(prompt.is_none());
    show(context(&scratch, Some(copy), ""), "status")
        .await
        .expect("the branch resumes");

    let named = show(context(&scratch, Some(&session), "Side path"), "branch")
        .await
        .expect("named branch");
    assert!(matches!(&named, Output::Fork { title: Some(title), .. } if title == "Side path"));

    let forked = show(context(&scratch, Some(&session), "write the tests"), "fork")
        .await
        .expect("fork");
    assert!(matches!(
        &forked,
        Output::Fork { prompt: Some(prompt), .. } if prompt == "write the tests"
    ));
    assert!(show(context(&scratch, Some(&session), ""), "fork")
        .await
        .is_err());
}
