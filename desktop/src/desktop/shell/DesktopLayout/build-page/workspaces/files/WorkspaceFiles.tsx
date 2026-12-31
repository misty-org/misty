import { useRef } from "react";
import { Copy, PanelsTopLeft, RotateCcw, SquareArrowOutUpRight, Undo2 } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuItem,
  MenuTrigger,
  Separator,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Text,
  WorkspaceCursorHistory,
  WorkspaceRecentFiles,
  type WorkspaceFileTreeProps,
  notify,
} from "@misty-ui/desktop";
import { FileNameIcon } from "@/features/file-access";
import { openPathInEditor, useInstalledEditors } from "@/features/agents/toolHost";
import { workspaceAbsolutePath } from "./workspaceFilesHelpers";
import { EditorTabCommands } from "./EditorTabCommands";
import { ExplorerTransferBar, handleExplorerFileDrop } from "./ExplorerTransferBar";
import { FileGitChanges } from "./FileGitChanges";
import { WorkspaceCodeBlock } from "./WorkspaceCodeBlock";
import { WorkspaceFileTreeBlock } from "./WorkspaceFileTreeBlock";
import type { createEditorMemory } from "./editorTabs";
import { useWorkspaceFileState } from "./useWorkspaceFileState";
import { workspaceMatches, type FileTarget } from "./workspaceFilesHelpers";
import type { beginWorkspaceReview } from "./workspaceReview";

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
  const state = useWorkspaceFileState({
    scope,
    workspaceId,
    viewId,
    account,
    root,
    memory,
    history,
    target,
  });
  const editor = useRef<HTMLDivElement>(null);
  const installedEditors = useInstalledEditors();
  const { active, tabs, navigation, canBack, canForward, explorerWidth } = state.primary;

  const back = () => {
    if (!state.pending.length) return onClose?.();
    state.primary.open({ relative: state.pending[0] });
    notify({ message: "Save or discard your edits before leaving these files." });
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
        void handleExplorerFileDrop(event.dataTransfer, root, state.refreshCheckout);
      }}
    >
      {commandsRef && tabs.files.length > 0 && (
        <EditorTabCommands owner={state.owner} anchor={editor} closeGroup={state.closeGroup} />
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
            key={JSON.stringify([state.ownerKey, active.relative, state.checkoutVersion])}
            owner={state.owner}
            path={active.relative}
            dirty={state.pending.includes(active.relative)}
          />
        )}
        {history && (
          <WorkspaceRecentFiles
            key={state.checkoutVersion}
            load={state.loadRecent}
            match={(query, paths) => workspaceMatches(query, paths, paths)}
            onOpen={state.primary.open}
            onClear={history.clearRecent}
            fileIcon={(fileName) => <FileNameIcon name={fileName} />}
          />
        )}
        {!active && tabs.closed.length > 0 && (
          <IconButton label="Reopen closed file" onClick={() => state.reopen()}>
            <RotateCcw />
          </IconButton>
        )}
        {active && state.pending.includes(active.relative) && (
          <IconButton
            label="Discard file changes"
            onClick={() => {
              void state.discard(active.relative).then((done) => {
                if (done) state.setRevision((value) => value + 1);
              });
            }}
          >
            <Undo2 />
          </IconButton>
        )}
        {active && (
          <IconButton
            label="Copy relative path"
            onClick={() => void state.copyPath(active.relative)}
          >
            <Copy />
          </IconButton>
        )}
        {installedEditors.length > 0 && (
          <DropdownMenu>
            <MenuTrigger
              iconOnly
              icon={SquareArrowOutUpRight}
              label={active ? `Open ${active.relative} in editor` : "Open folder in editor"}
            />
            <DropdownMenuContent align="end">
              {installedEditors.map((item) => (
                <MenuItem
                  key={item.value}
                  label={item.label}
                  onSelect={() => {
                    const targetPath = active
                      ? workspaceAbsolutePath(state.owner, active.relative)
                      : root;
                    void openPathInEditor(account, targetPath, item.value).catch((cause) =>
                      notify({
                        tone: "error",
                        message:
                          cause instanceof Error
                            ? cause.message
                            : `Couldn't open in ${item.label}.`,
                      }),
                    );
                  }}
                />
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        )}
        <ExplorerTransferBar
          scope={scope}
          sourceRoot={root}
          defaultPath={active?.relative}
          onDone={state.refreshCheckout}
        />
      </div>
      <Separator />
      <SplitPanes
        direction={stacked ? "vertical" : "horizontal"}
        className="min-h-0 min-w-0 flex-1 overflow-hidden"
        onLayout={([, width]) => {
          if (!stacked && width >= 20 && width <= 55)
            memory?.remember(state.ownerKey, { explorerWidth: width });
        }}
      >
        <SplitPane
          defaultSize={stacked ? 55 : 100 - explorerWidth}
          minSize={36}
          className="flex min-h-0 min-w-0 flex-col overflow-hidden"
        >
          <WorkspaceCodeBlock state={state} review={review} onRead={onRead} />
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
          <WorkspaceFileTreeBlock state={state} name={name} root={root} commandsRef={commandsRef} />
        </SplitPane>
      </SplitPanes>
    </div>
  );
}
