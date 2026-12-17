// Adapted from Orca's git/worktrees/checkout/commit-actions and operation-run-identity.
// MIT, Lovecast Inc. Render confirmations for immutable snapshots only.
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import {
  GitCommitActionDialog,
  GitSequencerBar,
  notify,
  type GitCommitActions,
  type GitCommitActionDialogProps,
} from "@misty/ui";
import {
  repositoryCommitAPI,
  type GitCommitState,
  type GitCommitChange,
} from "@/features/agents/project_repository";
import { checkoutChanged, useCheckoutUpdates } from "@/shared/lib/checkout_updates";

type Review = {
  expected: GitCommitState;
  action: GitCommitActionDialogProps["action"];
  sha: string;
  subject?: string;
};

const results = {
  branchCreated: "Created a local branch. Your checkout is unchanged.",
  applied: "Commit created locally.",
  conflict: "Resolve the conflicts in Changes, then return to history.",
  empty: "There were no changes to apply.",
  aborted: "Git operation aborted.",
};

// The parent is keyed by account, Space and checkout. A late result can
// refresh its own history, but cannot confirm an action in a different one.
export function useCommitActions(account: string, folder: string) {
  const [state, setState] = useState<GitCommitState>();
  const [review, setReview] = useState<Review>();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string>();
  const request = useRef<symbol | undefined>(undefined);
  const busy = useRef(false);
  const mounted = useRef(false);
  const refresh = useCallback(() => {
    const current = Symbol();
    request.current = current;
    if (!account || !folder) return;
    void repositoryCommitAPI.state({ account, folder }).then(
      (value) => {
        if (current === request.current) setState(value);
      },
      () => {
        if (current === request.current) setState(undefined);
      },
    );
  }, [account, folder]);
  useCheckoutUpdates(folder, refresh);
  useLayoutEffect(() => {
    mounted.current = true;
    refresh();
    window.addEventListener("focus", refresh);
    return () => {
      mounted.current = false;
      request.current = undefined;
      window.removeEventListener("focus", refresh);
    };
  }, [refresh]);
  const open = (action: Review["action"], commit: { sha: string; subject?: string }) => {
    if (!state || busy.current || !mounted.current) return;
    setReview({ expected: state, action, sha: commit.sha, subject: commit.subject });
    setError(undefined);
  };
  const apply = async (name?: string) => {
    if (!review || busy.current || !mounted.current) return;
    const { action, sha, expected } = review;
    if (action === "branch" && !name?.trim()) return;
    const change: GitCommitChange =
      action === "branch"
        ? { action, sha, name: name!.trim() }
        : action === "continue" || action === "abort"
          ? { action }
          : { action, sha };
    busy.current = true;
    setPending(true);
    setError(undefined);
    try {
      const outcome = await repositoryCommitAPI.apply({ account, folder }, expected, change);
      if (mounted.current) {
        setReview(undefined);
        notify({ message: results[outcome] });
      }
    } catch (reason) {
      if (mounted.current) setError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      busy.current = false;
      if (mounted.current) setPending(false);
      checkoutChanged(folder);
    }
  };
  const paused = state?.paused;
  const actions: GitCommitActions =
    state && !paused
      ? {
          onCherryPick: (commit) => open("cherryPick", commit),
          onRevert: (commit) => open("revert", commit),
          onCreateBranch: (commit) => open("branch", commit),
        }
      : {};
  return {
    actions,
    refresh,
    bar: paused && (
      <GitSequencerBar
        operation={paused.operation}
        sha={paused.sha}
        canContinue={paused.canContinue}
        onContinue={() => open("continue", paused)}
        onAbort={() => open("abort", paused)}
      />
    ),
    dialog: review && (
      <GitCommitActionDialog
        action={review.action}
        sha={review.sha}
        subject={review.subject}
        branch={review.expected.branch ?? "Detached HEAD " + review.expected.head.slice(0, 8)}
        pending={pending}
        error={error}
        onConfirm={(name) => void apply(name)}
        onClose={() => {
          if (!busy.current) setReview(undefined);
        }}
      />
    ),
  };
}
