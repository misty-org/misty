import { useEditorHistory } from "./editor_history";
import { confirmAction } from "@/shared/lib/confirm_action";
import { documentKey, discardFile, useWorkspaceDrafts, pendingPaths } from "./workspace_drafts";
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import { useWorkspaceViewFocused, useWorkspaceViewId } from "@/features/app-windows";
import type { FileTarget, WorkspaceRoot } from "./workspace_files";

type WorkspaceAction = "agent" | "terminal" | "review";
interface FileSource extends WorkspaceRoot {
  run?(action: WorkspaceAction): void;
  scope: string;
  id: string;
  viewId: string;
  recent(): readonly string[];
  open(target?: FileTarget): void;
}
export const useFileTarget = create<{ source?: FileSource }>(() => ({}));

export function useWorkspaceFileTarget(
  scope: string,
  id: string,
  account: string,
  root: string | undefined,
  tabId?: string,
  onAction?: (action: WorkspaceAction) => void,
) {
  const handle = useRef(onAction);
  useLayoutEffect(() => {
    handle.current = onAction;
  });
  const focused = useWorkspaceViewFocused();
  const viewId = useWorkspaceViewId() ?? tabId;
  const edits = useWorkspaceDrafts((state) => state.drafts);
  const unavailable = [...edits.values()].filter(
    ({ owner }) =>
      owner.scope === scope &&
      owner.account === account &&
      owner.workspaceId === id &&
      owner.viewId === viewId &&
      owner.root !== root,
  );
  const discardUnavailable = async () => {
    if (
      !(await confirmAction(
        "Reconnect the original folder to keep your edits. Discarding them cannot be undone.",
        "Discard unsaved file edits?",
      ))
    )
      return;
    const latest = useWorkspaceDrafts.getState().drafts;
    if (
      unavailable.some(
        (draft) => draft.saving || latest.get(documentKey(draft.owner, draft.relative)) !== draft,
      )
    )
      return;
    for (const draft of unavailable) discardFile(draft.owner, draft.relative);
  };
  const [pending] =
    root && viewId ? pendingPaths(edits, { scope, workspaceId: id, viewId, account, root }) : [];
  const restore = useMemo(
    () => (pending && root ? { root, target: { relative: pending } } : undefined),
    [pending, root],
  );
  const owner = useMemo(
    () =>
      root && viewId && account ? { scope, workspaceId: id, viewId, account, root } : undefined,
    [scope, id, viewId, account, root],
  );
  const [request, setRequest] = useState<{ root: string; target?: FileTarget }>();
  const history = useEditorHistory(owner, !!(root && (request?.root === root || restore)));
  useLayoutEffect(() => {
    if (restore && request?.root !== restore.root) setRequest(restore);
  }, [request, restore]);
  const browse = useCallback(
    (target?: FileTarget) => {
      if (root) setRequest({ root, target });
    },
    [root],
  );
  const source = useMemo<FileSource | undefined>(
    () =>
      focused && account && root && viewId && history
        ? {
            account,
            scope,
            root,
            id,
            viewId,
            open: browse,
            run: (action) => handle.current?.(action),
            recent: history.recent,
          }
        : undefined,
    [account, scope, root, id, viewId, focused, browse, history],
  );
  useLayoutEffect(() => {
    if (!source) return;
    useFileTarget.setState({ source });
    return () => {
      if (useFileTarget.getState().source === source) useFileTarget.setState({ source: undefined });
    };
  }, [source]);
  return {
    viewId,
    history,
    source,
    owner,
    focused,
    unavailable,
    pending: !!pending,
    discardUnavailable,
    request: root && request?.root === root ? request : restore,
    browse,
    close: () => setRequest(undefined),
  };
}
