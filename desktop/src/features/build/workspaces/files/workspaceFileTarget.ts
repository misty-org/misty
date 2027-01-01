import { useEditorHistory } from "./editorHistory";
import { confirmAction } from "@shared/lib/confirmAction";
import { documentKey, discardFile, useWorkspaceDrafts, pendingPaths } from "./workspaceDrafts";
import { useCallback, useLayoutEffect, useMemo, useRef, useState } from "react";
import { create } from "zustand";
import { useWhileWorkspaceViewFocused, useWorkspaceViewId } from "@app/windows";
import { focusFileOpener } from "@features/agents/toolHost";
import type { FileTarget, WorkspaceRoot } from "./workspaceFilesHelpers";

type WorkspaceAction = "agent" | "review";
interface FileSource extends WorkspaceRoot {
  run?(action: WorkspaceAction): void;
  scope: string;
  id: string;
  viewId: string;
  recent(): readonly string[];
  open(target?: FileTarget): void;
}
export const useFileTarget = create<{ source?: FileSource }>(() => ({}));

function pathInside(root: string, path: string) {
  const folder = root.replaceAll("\\", "/").replace(/\/+$/, "") + "/";
  const file = path.replaceAll("\\", "/");
  return file.startsWith(folder) ? file.slice(folder.length) : undefined;
}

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
  const viewId = useWorkspaceViewId() ?? tabId;
  const edits = useWorkspaceDrafts((state) => state.drafts);
  const unavailable = [...edits.values()].filter(
    ({ owner }) =>
      owner.scope === scope &&
      owner.account === account &&
      owner.workspaceId === id &&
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
      account && root && viewId && history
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
    [account, scope, root, id, viewId, browse, history],
  );
  const takeFocus = useMemo(
    () =>
      source &&
      (() => {
        useFileTarget.setState({ source });
        // A file link in this workspace's chat or terminal opens in its own editor.
        const release = focusFileOpener((path, line) => {
          const relative = pathInside(source.root, path);
          if (!relative) return false;
          source.open({ relative, line });
          return true;
        });
        return () => {
          release();
          if (useFileTarget.getState().source === source)
            useFileTarget.setState({ source: undefined });
        };
      }),
    [source],
  );
  useWhileWorkspaceViewFocused(takeFocus);
  return {
    viewId,
    history,
    source,
    owner,
    unavailable,
    pending: !!pending,
    discardUnavailable,
    request: root && request?.root === root ? request : restore,
    browse,
    close: () => setRequest(undefined),
  };
}
