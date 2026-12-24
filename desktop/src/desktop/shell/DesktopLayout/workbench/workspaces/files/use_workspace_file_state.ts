import { useCallback, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { notify, type DatasetViews } from "@misty/ui";
import { useCheckoutUpdates, useLiveCheckout } from "@/shared/lib/checkout_updates";
import { revealWorktree, failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { useSearchDialog } from "@/desktop/shell/DesktopLayout/search/search_store";
import { confirmAction } from "@/shared/lib/confirm_action";
import { createFileHistory } from "./file_explorer_undo";
import { prepareExplorerMove } from "./file_explorer_move";
import { prepareExplorerBatch, useExplorerMutations } from "./use_explorer_mutations";
import { useWorkspaceSearch } from "./use_workspace_search";
import { useWorkspaceTabs } from "./use_workspace_tabs";
import {
  closeFiles,
  moveFile,
  openFile,
  type createEditorMemory,
  type EditorTabs,
  type EditorTarget,
} from "./editor_tabs";
import {
  discardFile,
  documentKey,
  pendingPaths,
  saveAllFiles,
  useWorkspaceDrafts,
  type EditorOwner,
} from "./workspace_drafts";
import type { Retarget } from "./editor_path_move";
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

const noPending: readonly string[] = [];

function splitEditorMemory(
  memory: ReturnType<typeof createEditorMemory>,
): ReturnType<typeof createEditorMemory> {
  return {
    read: (key) => ({ tabs: memory.read(key)?.split }),
    remember: (key, { tabs }) => {
      if (tabs) memory.remember(key, { split: tabs });
    },
  };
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
  const drafts = useWorkspaceDrafts((state) => state.drafts);
  const pending = useMemo(() => pendingPaths(drafts, owner), [drafts, owner]);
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
  // The second pane keeps its own tabs and place in each file, saved beside the first pane's.
  const splitMemory = useMemo(() => memory && splitEditorMemory(memory), [memory]);
  const secondary = useWorkspaceTabs(ownerKey, splitMemory, noPending);
  const { tabs: splitTabs, active: splitActive, setTabs: setSplitTabs } = secondary;
  const [focusedSplit, setFocusedSplit] = useState<"primary" | "secondary">("primary");

  const closeCleanTab = useCallback(
    (id: string) => {
      primary.setTabs((current) => closeFiles(current, new Set([id])));
      setSplitTabs((current) => closeFiles(current, new Set([id])));
    },
    [primary, setSplitTabs],
  );
  const { retarget: retargetPrimary } = primary;
  const { retarget: retargetSplit, open: openSplit } = secondary;
  const retarget = useCallback<Retarget>(
    (moves, remapped) => {
      retargetPrimary(moves, remapped);
      retargetSplit(moves, remapped);
    },
    [retargetPrimary, retargetSplit],
  );
  // Renaming or deleting checks every open file, whichever pane shows it.
  const everyTab = useMemo<EditorTabs>(
    () => ({
      ...primary.tabs,
      files: [
        ...primary.tabs.files,
        ...splitTabs.files.filter(
          (file) => !primary.tabs.files.some((other) => other.relative === file.relative),
        ),
      ],
    }),
    [primary.tabs, splitTabs.files],
  );

  const openInSplit = useCallback(
    (next: EditorTarget, split: "primary" | "secondary" = focusedSplit) => {
      if (split === "secondary") {
        openSplit(next);
      } else {
        primary.open(next);
      }
    },
    [focusedSplit, openSplit, primary],
  );

  const prepareAction = useExplorerMutations(
    owner,
    everyTab,
    primary.open,
    checkoutVersion,
    fileHistory,
    retarget,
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
  const { search, loadRecent } = useWorkspaceSearch(owner, openInSplit, history);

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
    async (id: string, pane: "primary" | "secondary" = "primary") => {
      // Only prompt to discard if the file isn't also open in the other split pane.
      const otherHasFile =
        pane === "primary"
          ? splitTabs.files.some((f) => f.relative === id)
          : primary.tabs.files.some((f) => f.relative === id);
      if (!otherHasFile) {
        if (!(await discard(id))) return;
        if (useWorkspaceDrafts.getState().drafts.has(documentKey(owner, id))) return;
      }
      if (pane === "secondary") {
        setSplitTabs((current) => closeFiles(current, new Set([id])));
      } else {
        primary.setTabs((current) => closeFiles(current, new Set([id])));
      }
    },
    [discard, owner, primary, setSplitTabs, splitTabs.files],
  );

  const closeGroup = useCallback(
    (keep?: string, pane: "primary" | "secondary" = "primary") => {
      const dirty = new Set(pendingPaths(useWorkspaceDrafts.getState().drafts, owner));
      const targetTabs = pane === "secondary" ? splitTabs : primary.tabs;
      const candidates = targetTabs.files.filter((file) => file.relative !== keep);
      const closable = candidates.filter((file) => !dirty.has(file.relative) && !file.pinned);
      if (closable.length < candidates.length)
        notify({ message: "Pinned files and unsaved edits stay open." });
      const remove = new Set(closable.map((file) => file.relative));
      if (pane === "secondary") setSplitTabs((current) => closeFiles(current, remove));
      else primary.setTabs((current) => closeFiles(current, remove));
    },
    [owner, primary, setSplitTabs, splitTabs],
  );

  const reopen = useCallback(
    (pane: "primary" | "secondary" = "primary") => {
      if (pane === "secondary") {
        if (splitTabs.closed[0]) openInSplit(splitTabs.closed[0], "secondary");
      } else if (primary.tabs.closed[0]) {
        primary.open(primary.tabs.closed[0]);
      }
    },
    [openInSplit, primary, splitTabs.closed],
  );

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

  const moveSplitTab = useCallback(
    (pane: "primary" | "secondary", id: string, index?: number) => {
      if (pane === "secondary") setSplitTabs((current) => moveFile(current, id, index));
      else primary.setTabs((current) => moveFile(current, id, index));
    },
    [primary, setSplitTabs],
  );

  const selectTab = useCallback(
    (pane: "primary" | "secondary", id: string) => {
      setFocusedSplit(pane);
      if (pane === "secondary") setSplitTabs((current) => ({ ...current, active: id }));
      else primary.setTabs((current) => ({ ...current, active: id }));
    },
    [primary, setSplitTabs],
  );

  const seedSplitFromPrimary = useCallback(() => {
    if (splitTabs.files.length > 0) return;
    const candidate =
      primary.tabs.files.find((f) => f.relative !== primary.active?.relative) ?? primary.active;
    if (candidate) openSplit(candidate);
  }, [openSplit, primary.active, primary.tabs.files, splitTabs.files.length]);

  // Closing the second pane must not hide a file with unsaved edits.
  const leaveSplit = useCallback(() => {
    setFocusedSplit("primary");
    const dirty = new Set(pendingPaths(useWorkspaceDrafts.getState().drafts, owner));
    const stranded = splitTabs.files.filter((file) => dirty.has(file.relative));
    if (!stranded.length) return;
    primary.setTabs((current) => {
      const missing = stranded.filter(
        (file) => !current.files.some((open) => open.relative === file.relative),
      );
      const next = missing.reduce<EditorTabs>((tabs, file) => openFile(tabs, file), current);
      return { ...next, active: current.active ?? next.active };
    });
  }, [owner, primary, splitTabs.files]);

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
    secondary,
    splitTabs,
    splitActive,
    focusedSplit,
    setFocusedSplit,
    openInSplit,
    seedSplitFromPrimary,
    leaveSplit,
    moveSplitTab,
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
