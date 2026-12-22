import { EditorTabCommands } from "./EditorTabCommands";
import { ExplorerTransferBar, handleExplorerFileDrop } from "./ExplorerTransferBar";
import { FilePreview } from "./FilePreview";
import { FileGitChanges } from "./FileGitChanges";
import { createFileHistory } from "./file_explorer_undo";
import { prepareExplorerMove } from "./file_explorer_move";
import { prepareExplorerBatch, useExplorerMutations } from "./use_explorer_mutations";
import type { beginWorkspaceReview } from "./workspace_review";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { revealWorktree, failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { useWorkspaceSearch } from "./use_workspace_search";
import { confirmAction } from "@/shared/lib/confirm_action";
import {
  useWorkspaceDrafts,
  documentKey,
  pendingPaths,
  discardFile,
  saveAllFiles,
} from "./workspace_drafts";
import { isDataset, type createEditorMemory, moveFile, closeFiles } from "./editor_tabs";
import { useWorkspaceTabs } from "./use_workspace_tabs";
import { PanelsTopLeft, Copy, FolderSearch, RotateCcw, Undo2 } from "lucide-react";
import { useCallback, useMemo, useState, useRef, useSyncExternalStore } from "react";
import {
  Button,
  EmptyState,
  IconButton,
  Separator,
  SplitPanes,
  SplitPane,
  SplitHandle,
  WorkspaceEditorTabs,
  type DatasetViews,
  WorkspaceCursorHistory,
  WorkspaceRecentFiles,
  Text,
  WorkspaceFileTree,
  type WorkspaceFileTreeProps,
  notify,
} from "@misty/ui";
import { isHtmlFile, isMarkdownFile } from "@/features/agents/project_repository";
import { FileNameIcon } from "@/features/files";
import { useShortcutLabel } from "@/features/shortcuts";
import { useSearchDialog } from "@/desktop/shell/DesktopLayout/search/search_store";
import {
  listWorkspaceDirectory,
  workspaceMatches,
  type FileTarget,
  workspaceAbsolutePath,
} from "./workspace_files";

export function WorkspaceFiles({
  commandsRef,
  git,
  scope,
  workspaceId,
  viewId,
  account,
  root,
  name,
  memory,
  review,
  history,
  target,
  onRead,
  stacked = false,
  onClose,
}: {
  commandsRef?: WorkspaceFileTreeProps["commandsRef"];
  git?: boolean;
  scope: string;
  workspaceId: string;
  viewId: string;
  account: string;
  root: string;
  name: string;
  memory?: ReturnType<typeof createEditorMemory>;
  review?: typeof beginWorkspaceReview;
  history?: { recent(): readonly string[]; clearRecent(): void };
  target?: FileTarget;
  onRead(path: string): void;
  /** The explorer under the editor, for a narrow panel. */
  stacked?: boolean;
  onClose?(): void;
}) {
  const owner = useMemo(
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
  // Filters, sorting and manual delimiter choices stay in this view only.
  const { ownerKey, datasetViews, fileHistory } = useMemo(
    () => ({
      ownerKey: documentKey(owner, ""),
      datasetViews: new Map() as DatasetViews,
      fileHistory: createFileHistory(),
    }),
    [owner],
  );
  const { tabs, setTabs, retarget, open, active, navigation, canBack, canForward, explorerWidth } =
    useWorkspaceTabs(ownerKey, memory, pending, target);
  const closeCleanTab = useCallback(
    (id: string) => setTabs((current) => closeFiles(current, new Set([id]))),
    [setTabs],
  );
  const prepareAction = useExplorerMutations(
    owner,
    tabs,
    open,
    checkoutVersion,
    fileHistory,
    retarget,
    closeCleanTab,
  );
  const available = useSyncExternalStore(fileHistory.subscribe, fileHistory.snapshot);
  const [savingAll, setSavingAll] = useState(false);
  const editor = useRef<HTMLDivElement>(null);
  const searchFiles = useRef<((query: string) => void) | null>(null);
  const shortcut = useShortcutLabel("workspace.quick_open");
  const { search, loadRecent } = useWorkspaceSearch(owner, open, history);
  const discard = async (id: string) => {
    const previous = drafts.get(documentKey(owner, id));
    if (!previous) return true;
    if (
      previous.saving ||
      !(await confirmAction(
        "Discard your unsaved edits to " + id + "? This cannot be undone.",
        "Discard changes?",
      ))
    )
      return false;
    if (useWorkspaceDrafts.getState().drafts.get(documentKey(owner, id)) !== previous) return false;
    return discardFile(owner, id);
  };
  const close = async (id: string) => {
    if (!(await discard(id))) return;
    if (useWorkspaceDrafts.getState().drafts.has(documentKey(owner, id))) return;
    setTabs((current) => closeFiles(current, new Set([id])));
  };
  const closeGroup = (keep?: string) => {
    const dirty = new Set(pendingPaths(useWorkspaceDrafts.getState().drafts, owner));
    const candidates = tabs.files.filter((file) => file.relative !== keep);
    const closable = candidates.filter((file) => !dirty.has(file.relative) && !file.pinned);
    if (closable.length < candidates.length)
      notify({ message: "Pinned files and unsaved edits stay open." });
    setTabs((current) => closeFiles(current, new Set(closable.map((file) => file.relative))));
  };
  const reopen = () => tabs.closed[0] && open(tabs.closed[0]);
  const saveAll = async () => {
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
  };
  const back = () => {
    if (!pending.length) return onClose?.();
    open({ relative: pending[0] });
    notify({ message: "Save or discard your edits before leaving these files." });
  };
  const quickOpen = () => useSearchDialog.getState().setOpen(true, "~");
  const reveal = (path: string) =>
    void revealWorktree(account, workspaceAbsolutePath(owner, path)).catch((error) =>
      notify({ tone: "error", message: failureText(error) }),
    );
  const copyPath = async (path: string, absolute = false, line?: number) => {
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
  };
  return (
    <div
      ref={editor}
      className="flex min-h-0 min-w-0 flex-1 flex-col"
      onDragOver={(event) => {
        if (
          event.dataTransfer.types.includes("Files") ||
          event.dataTransfer.types.includes("text/uri-list")
        ) {
          event.preventDefault();
        }
      }}
      onDrop={(event) => {
        if (
          !event.dataTransfer.types.includes("Files") &&
          !event.dataTransfer.types.includes("text/uri-list")
        )
          return;
        event.preventDefault();
        void handleExplorerFileDrop(event.dataTransfer, root, refreshCheckout);
      }}
    >
      {commandsRef && tabs.files.length > 0 && (
        <EditorTabCommands owner={owner} anchor={editor} closeGroup={closeGroup} />
      )}
      <div className="flex min-w-0 items-center gap-2 p-1.5">
        {onClose && (
          <Button variant="quiet" icon={PanelsTopLeft} onClick={back}>
            Back to workspace
          </Button>
        )}
        <WorkspaceCursorHistory
          canBack={canBack}
          canForward={canForward}
          onNavigate={navigation.navigate}
        />
        <Text size="meta" tone="muted" full className="min-w-0 flex-1">
          {active?.relative ?? name}
        </Text>
        {git && active && (
          <FileGitChanges
            key={JSON.stringify([ownerKey, active.relative, checkoutVersion])}
            owner={owner}
            path={active.relative}
            dirty={pending.includes(active.relative)}
          />
        )}
        {history && (
          <WorkspaceRecentFiles
            key={checkoutVersion}
            load={loadRecent}
            match={(query, paths) => workspaceMatches(query, paths, paths)}
            onOpen={open}
            onClear={history.clearRecent}
            fileIcon={(name) => <FileNameIcon name={name} />}
          />
        )}
        {!active && tabs.closed.length > 0 && (
          <IconButton label="Reopen closed file" onClick={reopen}>
            <RotateCcw />
          </IconButton>
        )}
        {active && pending.includes(active.relative) && (
          <IconButton
            label="Discard file changes"
            onClick={() => {
              void discard(active.relative).then((done) => {
                if (done) setRevision((value) => value + 1);
              });
            }}
          >
            <Undo2 />
          </IconButton>
        )}
        {active && (
          <IconButton label="Copy relative path" onClick={() => void copyPath(active.relative)}>
            <Copy />
          </IconButton>
        )}
        <ExplorerTransferBar
          scope={scope}
          sourceRoot={root}
          defaultPath={active?.relative}
          onDone={refreshCheckout}
        />
      </div>
      <Separator />
      <SplitPanes
        direction={stacked ? "vertical" : "horizontal"}
        className="min-h-0 min-w-0 flex-1 overflow-hidden"
        onLayout={([, width]) => {
          if (!stacked && width >= 20 && width <= 55)
            memory?.remember(ownerKey, { explorerWidth: width });
        }}
      >
        <SplitPane
          defaultSize={stacked ? 55 : 100 - explorerWidth}
          minSize={36}
          className="flex min-h-0 min-w-0 flex-col overflow-hidden"
        >
          {active ? (
            <>
              <WorkspaceEditorTabs
                active={active.relative}
                files={tabs.files.map((file) => ({
                  ...file,
                  markdown: isMarkdownFile(file.relative),
                  html: isHtmlFile(file.relative),
                  dataset: isDataset(file.relative),
                  dirty: pending.includes(file.relative),
                }))}
                canReopen={!!tabs.closed.length}
                canSave={
                  !!pending.length &&
                  !savingAll &&
                  pending.every((path) => !drafts.get(documentKey(owner, path))?.saving)
                }
                fileIcon={(label) => <FileNameIcon name={label} />}
                onSelect={(id) => setTabs((current) => ({ ...current, active: id }))}
                onPreview={(relative, preview) => open({ relative, preview })}
                onTogglePin={(id) => setTabs((current) => moveFile(current, id))}
                onReorder={(id, index) => setTabs((current) => moveFile(current, id, index))}
                onClose={close}
                onCloseGroup={closeGroup}
                onReopen={reopen}
                onSaveAll={() => void saveAll()}
                onCopy={(path, absolute) => void copyPath(path, absolute)}
                onReveal={reveal}
              />
              <FilePreview
                key={JSON.stringify([ownerKey, revision, active.relative])}
                owner={owner}
                target={active}
                datasetViews={datasetViews}
                review={review}
                navigation={navigation}
                onSearchWorkspace={(query) => searchFiles.current?.(query)}
                onOpen={open}
                onRead={onRead}
              />
            </>
          ) : (
            <EmptyState
              title="Open a file"
              icon={FolderSearch}
              line="Choose a file in this workspace or search by name and path."
              action={{ label: "Quick Open", onClick: quickOpen }}
            />
          )}
        </SplitPane>
        <SplitHandle
          direction={stacked ? "vertical" : "horizontal"}
          seam
          label="Resize file explorer"
        />
        <SplitPane
          defaultSize={stacked ? 45 : explorerWidth}
          minSize={20}
          maxSize={stacked ? 64 : 55}
          className="flex min-h-0 min-w-0 flex-col overflow-hidden"
        >
          <WorkspaceFileTree
            key={ownerKey}
            commandsRef={commandsRef}
            prepareAction={prepareAction}
            prepareMove={prepareExplorerMove(owner, checkoutVersion, fileHistory)}
            prepareBatch={prepareExplorerBatch(owner, checkoutVersion, fileHistory, open)}
            onUndoFile={available & 1 ? fileHistory.undoFileExplorer : undefined}
            onRedoFile={available & 2 ? fileHistory.redoFileExplorer : undefined}
            searchRef={searchFiles}
            sourceRevision={checkoutVersion}
            title={name}
            search={search}
            onCopyPath={(path, absolute, line) => void copyPath(path, absolute, line)}
            onReveal={reveal}
            selected={active?.relative}
            list={list}
            onOpen={(relative) => open({ relative })}
            fileIcon={(file) => <FileNameIcon name={file} />}
            onQuickOpen={quickOpen}
            shortcut={shortcut}
            onRefresh={() => setRevision((current) => current + 1)}
          />
        </SplitPane>
      </SplitPanes>
    </div>
  );
}
