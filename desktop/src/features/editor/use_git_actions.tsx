import { useState, type ReactNode } from "react";
import { notify } from "@misty/ui";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { GitActionPreviewDialog } from "./GitActionPreviewDialog";
import { gitActionWords, runGitAction, type GitActionRequest } from "./git_actions";
import type {
  ProjectAccessClient,
  ProjectGitMutationResult,
  ProjectGitRecoveryPoint,
} from "./project_access";

function reason(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

export interface GitActions {
  busy: boolean;
  /** Shows what an action will do, then runs it once the person agrees. */
  ask(request: GitActionRequest): void;
  /** Runs something that needs no preview. Every view reads the checkout again, even after a failure. */
  run(
    work: () => Promise<{ said: string; result?: ProjectGitMutationResult }>,
    options?: { changesFiles?: boolean },
  ): Promise<boolean>;
  dialog: ReactNode;
}

/** Previews, runs and undoes Git actions for one checkout. */
export function useGitActions({
  access,
  root,
  hasPendingEdits,
}: {
  access: ProjectAccessClient;
  root: string;
  hasPendingEdits?(): boolean;
}): GitActions {
  const [busy, setBusy] = useState(false);
  const [request, setRequest] = useState<GitActionRequest | null>(null);

  const run: GitActions["run"] = async (work, options) => {
    if (options?.changesFiles && hasPendingEdits?.()) {
      notify({ message: "Save or discard open editor changes first." });
      return false;
    }
    setBusy(true);
    try {
      const { said, result } = await work();
      announce(said, result);
      return true;
    } catch (error) {
      notify({ tone: "error", message: reason(error) });
      return false;
    } finally {
      // A failed action may still have changed something.
      checkoutChanged(root);
      setBusy(false);
    }
  };

  const undo = async (point: ProjectGitRecoveryPoint) => {
    const preview = { kind: "undo", id: point.id } as const;
    try {
      const shown = await access.gitPreviewAction(preview);
      // Things moved on since, so the person should see what Undo means now.
      if (shown.blocked || shown.token) setRequest({ preview });
      else await run(() => runGitAction(access, { preview }), shown);
    } catch (error) {
      notify({ tone: "error", message: reason(error) });
    }
  };

  const announce = (said: string, result?: ProjectGitMutationResult) => {
    const point = result?.recoveryPoint;
    notify({
      message: said,
      action: point ? { label: "Undo", onSelect: () => void undo(point) } : undefined,
    });
  };

  return {
    busy,
    ask: setRequest,
    run,
    dialog: (
      <GitActionPreviewDialog
        access={access}
        request={request}
        busy={busy}
        onChange={setRequest}
        onClose={() => setRequest(null)}
        onConfirm={({ token, changesFiles }) => {
          if (!request) return;
          void run(() => runGitAction(access, request, token), {
            changesFiles: changesFiles || gitActionWords(request.preview).changesFiles,
          }).then((ok) => {
            if (ok) setRequest(null);
          });
        }}
      />
    ),
  };
}
