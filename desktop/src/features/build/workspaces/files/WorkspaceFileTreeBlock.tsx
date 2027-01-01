import { WorkspaceFileTree, type WorkspaceFileTreeProps } from "@misty-ui/desktop";
import { FileNameIcon } from "@features/files/access";
import { useShortcutLabel } from "@features/settings/shortcuts";
import { handleExplorerFileDrop } from "./ExplorerTransferBar";
import type { WorkspaceFileState } from "./useWorkspaceFileState";

/**
 * Standalone file tree block for a workspace, shared between Work (paired with code inside
 * `WorkspaceFiles`) and Editor (docked independently in any of the four areas).
 */
export function WorkspaceFileTreeBlock({
  state,
  name,
  root,
  commandsRef,
}: {
  state: WorkspaceFileState;
  name: string;
  root: string;
  commandsRef?: WorkspaceFileTreeProps["commandsRef"];
}) {
  const shortcut = useShortcutLabel("workspace.quick_open");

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
        selected={state.primary.active?.relative}
        list={state.list}
        onOpen={(relative) => state.primary.open({ relative })}
        fileIcon={(file) => <FileNameIcon name={file} />}
        onQuickOpen={state.quickOpen}
        shortcut={shortcut}
        onRefresh={() => state.setRevision((current) => current + 1)}
      />
    </div>
  );
}
