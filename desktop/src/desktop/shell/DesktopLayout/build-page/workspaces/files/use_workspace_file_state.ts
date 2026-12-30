import { useCallback, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { notify, type DatasetViews } from "@misty/ui";
import { useCheckoutUpdates, useLiveCheckout } from "@/shared/lib/checkout_updates";
import { revealWorktree, failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";
import { useSearchDialog } from "@/desktop/shell/DesktopLayout/search/search_store";
import { confirmAction } from "@/shared/lib/confirm_action";
import { createFileHistory } from "./file_explorer_undo";
import { prepareExplorerMove } from "./file_explorer_move";
import { prepareExplorerBatch, useExplorerMutations } from "./use_explorer_mutations";
import { useWorkspaceSearch } from "./use_workspace_search";
import { useWorkspaceTabs } from "./use_workspace_tabs";
import { closeFiles, moveFile, type createEditorMemory } from "./editor_tabs";
import {
  discardFile,
  documentKey,
  pendingPaths,
  saveAllFiles,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";
import { listWorkspaceDirectory, workspaceAbsolutePath, type FileTarget } from "./workspace_files";

export interface UseWorkspaceFileStateArgs {
  scope: string;
  workspaceId: string;
  viewId: string;
  account: string;
  root: string;
  memory?: ReturnType<typeof createEditorMemory>;
  history?: { recent(): readonly string[]; clearRecent(): void };
  target?: FileTarget;
}

export function useWorkspaceFileState({
  scope,
  workspaceId,
  viewId,
  account,
  root,
  memory,
  history,
  target,
}: UseWorkspaceFileStateArgs) {
  const owner = useMemo<EditorOwner>(
    () => ({ scope, workspaceId, viewId, account, root }),
    [scope, workspaceId, viewId, account, root],
  );
  const pendingKey = useWorkspaceDrafts((state) => pendingPaths(state.drafts, owner).join("\0"));
  const anySaving = useWorkspaceDrafts((state) => {
    for (const draft of state.drafts.values()) {
      if (
        draft.saving &&
        documentKey(draft.owner, draft.relative) === documentKey(owner, draft.relative)
      ) {
        return true;
      }
    }
    return false;
  });
  void anySaving;
  const pending = useMemo(() => (pendingKey ? pendingKey.split("\0") : []), [pendingKey]);
  const drafts = useWorkspaceDrafts.getState().drafts;
  const list = useCallback((relative: string) => listWorkspaceDirectory(owner, relative), [owner]);
  const [revision, setRevision] = useState(0);
  const [checkoutVersion, setCheckoutVersion] = useState(0);
  const refreshCheckout = useCallback(() => {
    setCheckoutVersion((value) => value + 1);
    setRevision((value) => value + 1);
  }, []);
  useCheckoutUpdates(root, refreshCheckout);
  // Lists the open folders again in place. `checkoutVersion` would start the whole tree over.
  const [filesVersion, setFilesVersion] = useState(0);
  useLiveCheckout(
    root,
    useCallback(() => setFilesVersion((value) => value + 1), []),
  );

  const { ownerKey, datasetViews, fileHistory } = useMemo(
    () => ({
      ownerKey: documentKey(owner, ""),
      datasetViews: new Map() as DatasetViews,
      fileHistory: createFileHistory(),
    }),
    [owner],
  );

  const primary = useWorkspaceTabs(ownerKey, memory, pending, target);
  const closeCleanTab = useCallback(
    (id: string) => primary.setTabs((current) => closeFiles(current, new Set([id]))),
    [primary],
  );

  const prepareAction = useExplorerMutations(
    owner,
    primary.tabs,
    primary.open,
    checkoutVersion,
    fileHistory,
    primary.retarget,
    closeCleanTab,
  );
  const prepareMove = useMemo(
    () => prepareExplorerMove(owner, checkoutVersion, fileHistory),
    [owner, checkoutVersion, fileHistory],
  );
  const prepareBatch = useMemo(
    () => prepareExplorerBatch(owner, checkoutVersion, fileHistory, primary.open),
    [owner, checkoutVersion, fileHistory, primary.open],
  );
  const available = useSyncExternalStore(fileHistory.subscribe, fileHistory.snapshot);
  const [savingAll, setSavingAll] = useState(false);
  const searchFiles = useRef<((query: string) => void) | null>(null);
  const { search, loadRecent } = useWorkspaceSearch(owner, primary.open, history);

  const discard = useCallback(
    async (id: string) => {
      const previous = useWorkspaceDrafts.getState().drafts.get(documentKey(owner, id));
      if (!previous) return true;
      if (
        previous.saving ||
        !(await confirmAction(
          "Discard your unsaved edits to " + id + "? This cannot be undone.",
          "Discard changes?",
        ))
      )
        return false;
      if (useWorkspaceDrafts.getState().drafts.get(documentKey(owner, id)) !== previous)
        return false;
      return discardFile(owner, id);
    },
    [owner],
  );

  const close = useCallback(
    async (id: string) => {
      if (!(await discard(id))) return;
      if (useWorkspaceDrafts.getState().drafts.has(documentKey(owner, id))) return;
      closeCleanTab(id);
    },
    [closeCleanTab, discard, owner],
  );

  const closeGroup = useCallback(
    (keep?: string) => {
      const dirty = new Set(pendingPaths(useWorkspaceDrafts.getState().drafts, owner));
      const candidates = primary.tabs.files.filter((file) => file.relative !== keep);
      const closable = candidates.filter((file) => !dirty.has(file.relative) && !file.pinned);
      if (closable.length < candidates.length)
        notify({ message: "Pinned files and unsaved edits stay open." });
      const remove = new Set(closable.map((file) => file.relative));
      primary.setTabs((current) => closeFiles(current, remove));
    },
    [owner, primary],
  );

  const reopen = useCallback(() => {
    if (primary.tabs.closed[0]) primary.open(primary.tabs.closed[0]);
  }, [primary]);

  const saveAll = useCallback(async () => {
    setSavingAll(true);
    try {
      const failed = await saveAllFiles(owner);
      if (failed.length)
        notify({
          tone: "error",
          message: "Couldn’t save " + failed.join(", ") + ". Your edits are preserved.",
        });
    } finally {
      setSavingAll(false);
    }
  }, [owner]);

  const quickOpen = useCallback(() => useSearchDialog.getState().setOpen(true, "~"), []);

  const reveal = useCallback(
    (path: string) =>
      void revealWorktree(account, workspaceAbsolutePath(owner, path)).catch((error) =>
        notify({ tone: "error", message: failureText(error) }),
      ),
    [account, owner],
  );

  const copyPath = useCallback(
    async (path: string, absolute = false, line?: number) => {
      try {
        const value = absolute ? workspaceAbsolutePath(owner, path) : path;
        await navigator.clipboard.writeText(line ? value + ":" + line : value);
        notify({
          message: line
            ? "Copied path and line."
            : absolute
              ? "Copied path."
              : "Copied relative path.",
        });
      } catch {
        notify({ message: "Couldn’t copy path.", tone: "error" });
      }
    },
    [owner],
  );

  const moveTab = useCallback(
    (id: string, index?: number) => primary.setTabs((current) => moveFile(current, id, index)),
    [primary],
  );

  const selectTab = useCallback(
    (id: string) => primary.setTabs((current) => ({ ...current, active: id })),
    [primary],
  );

  return {
    owner,
    ownerKey,
    drafts,
    pending,
    list,
    revision,
    setRevision,
    checkoutVersion,
    filesVersion,
    refreshCheckout,
    datasetViews,
    fileHistory,
    available,
    primary,
    moveTab,
    selectTab,
    prepareAction,
    prepareMove,
    prepareBatch,
    savingAll,
    searchFiles,
    search,
    loadRecent,
    discard,
    close,
    closeGroup,
    reopen,
    saveAll,
    quickOpen,
    reveal,
    copyPath,
  };
}

export type WorkspaceFileState = ReturnType<typeof useWorkspaceFileState>;
