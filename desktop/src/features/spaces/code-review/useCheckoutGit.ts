import { useState } from "react";
import { notify, useConfirmDelete } from "@misty-ui/desktop";
import { formatForgeError } from "@misty/work/git/forgeWords";
import {
  commitChoice,
  committedBeforePushFailed,
  discardWords,
  stagedLine,
} from "@misty/work/git/workingTree";
import { checkoutChanged } from "@/shared/lib/checkoutUpdates";
import { repositoryForgeAPI, type WorkingDiffScope } from "@/features/agents/projectRepository";
import type { useWorkingTree } from "./useWorkingTree";

/** Staging, discarding, committing and pushing in one checkout, one at a time. */
export function useCheckoutGit({
  checkout,
  parentCheckout,
  status,
  scope,
  query,
  loading,
  hasConflicts,
}: {
  checkout: string;
  /** The checkout a submodule belongs to, or the same one. */
  parentCheckout: string;
  scope: WorkingDiffScope;
  query: string;
} & Pick<ReturnType<typeof useWorkingTree>, "status" | "loading" | "hasConflicts">) {
  const [commitMessage, setCommitMessage] = useState("");
  const [pushError, setPushError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const { confirm, dialog } = useConfirmDelete();

  const notifyCheckoutChanged = () => {
    checkoutChanged(checkout);
    if (checkout !== parentCheckout) {
      checkoutChanged(parentCheckout);
    }
  };

  const runGit = async (work: () => Promise<unknown>, successMessage: string) => {
    if (busy) return;
    setBusy(true);
    try {
      await work();
      notify({ message: successMessage });
      notifyCheckoutChanged();
    } catch (cause) {
      notify({
        message: formatForgeError(cause, "Git operation failed."),
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const pushBranch = () =>
    runGit(async () => {
      await repositoryForgeAPI.push(checkout);
      setPushError(undefined);
    }, "Pushed branch.");
  const commit = commitChoice(status, scope, query);
  const canPrepareCommit = commit.possible && !loading && !busy;
  const canCommit = !hasConflicts && canPrepareCommit && !!commitMessage.trim();
  const handleCommit = async (push: boolean) => {
    if (!canCommit) return;
    setBusy(true);
    try {
      await repositoryForgeAPI.commitAndPush(
        checkout,
        commitMessage.trim(),
        push,
        commit.selection,
      );
      setCommitMessage("");
      notify({ message: push ? "Committed and pushed." : "Committed changes." });
      if (push) setPushError(undefined);
    } catch (cause) {
      const detail = committedBeforePushFailed(cause);
      if (detail) {
        setCommitMessage("");
        setPushError(detail);
      } else {
        notify({ message: formatForgeError(cause, "Commit failed."), tone: "error" });
      }
    } finally {
      // A failed hook may have left the staged set changed as well.
      notifyCheckoutChanged();
      setBusy(false);
    }
  };

  const discardFile = async (path: string, untracked: boolean) => {
    const words = discardWords(path, untracked);
    const ok = await confirm({
      title: words.title,
      what: words.what,
      confirmLabel: words.confirm,
    });
    if (!ok) return;
    await runGit(() => repositoryForgeAPI.discard(checkout, path, untracked), words.done);
  };

  const stage = (paths: string[], undo = false) => {
    if (!paths.length || busy || loading) return;
    const action = undo ? repositoryForgeAPI.unstage : repositoryForgeAPI.stage;
    void runGit(() => action(checkout, paths), stagedLine(paths, undo));
  };
  return {
    busy,
    runGit,
    commit,
    commitMessage,
    setCommitMessage,
    canPrepareCommit,
    canCommit,
    handleCommit,
    pushBranch,
    pushError,
    setPushError,
    stage,
    discardFile,
    dialog,
  };
}
