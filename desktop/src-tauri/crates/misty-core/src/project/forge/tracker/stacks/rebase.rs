//! Stage every layer before one atomic lease-checked push. No local branch, index, remote or
//! credential file is modified.
use super::*;
use crate::project::forge::Caller;
use crate::project::{
    git::{Git, Run},
    git_address::checked_branch,
};
use std::collections::HashSet;
mod access;
#[cfg(test)]
mod tests;

const FAILED: &str = "Couldn’t prepare the rebase. Check the branch heads and GitHub access.";
const REFRESH: &str = "Check the branches on GitHub before trying to rebase again.";

fn open_layers(stack: &Stack) -> Result<&[Layer], String> {
    let start = stack
        .layers
        .iter()
        .position(|l| l.state != "merged")
        .ok_or(CHANGED)?;
    let mut names = HashSet::from([checked_branch(&stack.base)?]);
    let open = &stack.layers[start..];
    for layer in open {
        if layer.state != "open"
            || !names.insert(checked_branch(&layer.head_branch)?)
            || !wire::valid_head(&layer.head_sha)
        {
            return Err(CHANGED.into());
        }
    }
    Ok(open)
}

fn command<'a>(git: &'a Git, dir: &Path) -> Run<'a> {
    let cmd = git
        .in_dir(dir)
        .with_repo_programs()
        .timeout(Duration::from_secs(120))
        .args([
            "-c",
            "user.name=Misty",
            "-c",
            "user.email=noreply@misty.invalid",
            "-c",
            "http.followRedirects=false",
            "-c",
            "credential.helper=",
            "-c",
            "credential.https://github.com.helper=!gh auth git-credential",
        ]);
    #[cfg(test)]
    let cmd = cmd.args(["-c", "protocol.file.allow=always"]);
    cmd
}

fn stage(dir: &Path, remote: &str, stack: &Stack) -> Result<Vec<String>, String> {
    let open = open_layers(stack)?;
    let git = Git::find().map_err(|_| FAILED)?.isolated();
    let run = |args: &[&str]| {
        command(&git, dir)
            .args(args)
            .run()
            .map(|out| out.text())
            .map_err(|_| FAILED.to_owned())
    };
    run(&["init", "--quiet", "--template="])?;
    run(&["remote", "add", "origin", remote])?;
    let specs = std::iter::once(stack.base.as_str())
        .chain(open.iter().map(|l| l.head_branch.as_str()))
        .map(|branch| format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"));
    command(&git, dir)
        .network()
        .args(["fetch", "--quiet", "--no-tags", "origin"])
        .args(specs)
        .run()
        .map_err(|_| FAILED)?;
    let tip = |branch: &str| {
        run(&[
            "rev-parse",
            "--verify",
            &format!("refs/remotes/origin/{branch}"),
        ])
    };
    let mut parent_new = tip(&stack.base)?;
    for layer in open {
        if tip(&layer.head_branch)? != layer.head_sha {
            return Err(CHANGED.into());
        }
    }
    // After a squash, the old merged head might still be an ancestor of
    // the first open layer even though it is no longer in the base history.
    let ancestor = |sha: &str| match command(&git, dir)
        .args(["merge-base", "--is-ancestor", sha, &open[0].head_sha])
        .run()
    {
        Ok(_) => Ok(true),
        Err(error) if error.exited_with(1) => Ok(false),
        // A prior squash followed by a successful cascade can make the
        // merged layer unreachable on a fresh fetch. Use the actual fork.
        _ if git2::Repository::open(dir)
            .and_then(|r| r.find_commit(git2::Oid::from_str(sha)?).map(|_| ()))
            .is_err_and(|e| e.code() == git2::ErrorCode::NotFound) =>
        {
            Ok(false)
        }
        _ => Err(CHANGED.to_owned()),
    };
    let mut parent_old = match stack.layers[..stack.layers.len() - open.len()].last() {
        Some(layer) if wire::valid_head(&layer.head_sha) && ancestor(&layer.head_sha)? => {
            layer.head_sha.clone()
        }
        _ => run(&["merge-base", &parent_new, &open[0].head_sha])?,
    };
    let mut leases = Vec::new();
    let mut changes = Vec::new();
    for layer in open {
        run(&["checkout", "--quiet", "--detach", &layer.head_sha])?;
        if run(&["rebase", "--quiet", "--onto", &parent_new, &parent_old]).is_err() {
            let _ = run(&["rebase", "--abort"]);
            return Err(format!(
                "Couldn’t rebase #{}. No remote branches changed.",
                layer.number
            ));
        }
        let rebased = run(&["rev-parse", "HEAD"])?;
        if !wire::valid_head(&rebased) {
            return Err(FAILED.into());
        }
        if rebased != layer.head_sha {
            let name = format!("refs/heads/{}", layer.head_branch);
            leases.push(format!("--force-with-lease={name}:{}", layer.head_sha));
            changes.push(format!("{rebased}:{name}"));
        }
        parent_old = layer.head_sha.clone();
        parent_new = rebased;
    }
    if changes.is_empty() {
        return Ok(vec![]);
    }
    let mut args = vec!["push".to_owned(), "--quiet".into(), "--atomic".into()];
    args.extend(leases);
    args.push("origin".into());
    args.extend(changes);
    Ok(args)
}

async fn prepare(dir: &Path, remote: &str, stack: &Stack) -> Result<Vec<String>, String> {
    let (dir, remote, stack) = (dir.to_owned(), remote.to_owned(), stack.clone());
    tokio::task::spawn_blocking(move || stage(&dir, &remote, &stack))
        .await
        .map_err(|_| FAILED)?
}

async fn publish(dir: &Path, args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Ok(());
    }
    let (dir, args) = (dir.to_owned(), args.to_vec());
    tokio::task::spawn_blocking(move || {
        let git = Git::find().map_err(|_| FAILED)?.isolated();
        command(&git, &dir)
            .network()
            .args(args)
            .run()
            .map_err(|_| REFRESH)?;
        Ok(())
    })
    .await
    .map_err(|_| REFRESH)?
}

pub async fn repo_pr_stack_rebase<C: Caller>(
    caller: &C,
    target: Target,
    expected: Stack,
) -> Result<String, String> {
    let before = scope(caller, &target).await?;
    let _guard = CheckoutGuard::acquire(&before.0)?;
    let top = expected.layers.last().ok_or(CHANGED)?;
    if top.number != target.number || top.head_sha != target.head_sha {
        return Err(CHANGED.into());
    }
    let repo = before.1.strip_prefix("github.com/").ok_or(CHANGED)?;
    let verify = || async {
        let snapshot = inspect(&before.1, target.number, Some(&target.head_sha)).await?;
        if snapshot.stack.as_ref() != Some(&expected) || snapshot.armed != Some(false) {
            return Err(CHANGED.to_owned());
        }
        let base = access::verify(repo, &expected).await?;
        if scope(caller, &target).await? != before {
            return Err(CHANGED.to_owned());
        }
        Ok(base)
    };
    let prior = verify().await?;
    let folder = tempfile::Builder::new()
        .prefix("misty-stack-")
        .tempdir()
        .map_err(|_| FAILED)?;
    let args = prepare(
        folder.path(),
        &format!("https://github.com/{repo}.git"),
        &expected,
    )
    .await?;
    let staged_base = git2::Repository::open(folder.path())
        .and_then(|r| r.refname_to_id(&format!("refs/remotes/origin/{}", expected.base)))
        .map_err(|_| CHANGED)?;
    if staged_base.to_string() != prior || verify().await? != prior {
        return Err(CHANGED.into());
    }
    if args.is_empty() {
        return Ok("unchanged".into());
    }
    publish(folder.path(), &args).await?;
    Ok("rebased".into())
}
