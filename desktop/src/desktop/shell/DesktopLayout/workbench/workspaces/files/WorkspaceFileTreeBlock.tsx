import { WorkspaceFileTree, type WorkspaceFileTreeProps } from "@misty/ui";
import { FileNameIcon } from "@/features/files";
import { useShortcutLabel } from "@/features/shortcuts";
import { handleExplorerFileDrop } from "./ExplorerTransferBar";
import type { WorkspaceFileState } from "./use_workspace_file_state";

/**
 * Standalone file tree block for a workspace, shared between Work (paired with code inside
 * `WorkspaceFiles`) and Editor (docked independently in any of the four areas).
 */
export function WorkspaceFileTreeBlock({
  state,
  name,
  root,
  commandsRef,
  selected,
  onOpen,
}: {
  state: WorkspaceFileState;
  name: string;
  root: string;
  commandsRef?: WorkspaceFileTreeProps["commandsRef"];
  selected?: string;
  onOpen?(relative: string): void;
}) {
  const shortcut = useShortcutLabel("workspace.quick_open");
  const activeSelection =
    selected ??
    (state.focusedSplit === "secondary"
      ? state.splitActive?.relative
      : state.primary.active?.relative);

  return (
    <div
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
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
        void handleExplorerFileDrop(event.dataTransfer, root, state.refreshCheckout);
      }}
    >
      <WorkspaceFileTree
        key={state.ownerKey}
        commandsRef={commandsRef}
        prepareAction={state.prepareAction}
        prepareMove={state.prepareMove}
        prepareBatch={state.prepareBatch}
        onUndoFile={state.available & 1 ? state.fileHistory.undoFileExplorer : undefined}
        onRedoFile={state.available & 2 ? state.fileHistory.redoFileExplorer : undefined}
        searchRef={state.searchFiles}
        sourceRevision={state.checkoutVersion}
        liveRevision={state.filesVersion}
        title={name}
        search={state.search}
        onCopyPath={(path, absolute, line) => void state.copyPath(path, absolute, line)}
        onReveal={state.reveal}
        selected={activeSelection}
        list={state.list}
        onOpen={(relative) => {
          if (onOpen) onOpen(relative);
          else state.openInSplit({ relative });
        }}
        fileIcon={(file) => <FileNameIcon name={file} />}
        onQuickOpen={state.quickOpen}
        shortcut={shortcut}
        onRefresh={() => state.setRevision((current) => current + 1)}
      />
    </div>
  );
}
