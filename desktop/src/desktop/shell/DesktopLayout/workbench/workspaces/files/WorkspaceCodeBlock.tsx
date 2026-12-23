import type { ReactNode } from "react";
import { Columns2, FolderSearch } from "lucide-react";
import {
  EmptyState,
  IconButton,
  SplitHandle,
  SplitPane,
  SplitPanes,
  WorkspaceEditorTabs,
} from "@misty/ui";
import { isHtmlFile, isMarkdownFile } from "@/features/agents/project_repository";
import { FileNameIcon } from "@/features/files";
import { FilePreview } from "./FilePreview";
import { documentKey } from "./workspace_drafts";
import { isDataset, type EditorTabs, type EditorTarget } from "./editor_tabs";
import type { beginWorkspaceReview } from "./workspace_review";
import type { WorkspaceFileState } from "./use_workspace_file_state";

/**
 * Standalone code editor block supporting either a single code pane or a side-by-side split view
 * of two open files. Shared between Work and Editor; edits share one draft buffer per workspace.
 */
export function WorkspaceCodeBlock({
  state,
  review,
  onRead,
  split = false,
  onToggleSplit,
  extraBarControls,
  overrideContent,
}: {
  state: WorkspaceFileState;
  review?: typeof beginWorkspaceReview;
  onRead(path: string): void;
  split?: boolean;
  onToggleSplit?(): void;
  /** Optional controls appended at the end of the primary tab bar (e.g. Editor layout menu). */
  extraBarControls?: ReactNode;
  /** Optional center overlay content (e.g. an active Pierre diff review tab in Editor). */
  overrideContent?: ReactNode;
}) {
  const canSave =
    !!state.pending.length &&
    !state.savingAll &&
    state.pending.every((path) => !state.drafts.get(documentKey(state.owner, path))?.saving);

  const renderPane = (
    pane: "primary" | "secondary",
    tabs: EditorTabs,
    active: EditorTarget | undefined,
    showControls: boolean,
  ) => {
    const fileTabs = tabs.files.map((file) => ({
      ...file,
      markdown: isMarkdownFile(file.relative),
      html: isHtmlFile(file.relative),
      dataset: isDataset(file.relative),
      dirty: state.pending.includes(file.relative),
    }));

    return (
      <div
        className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
        onMouseDown={() => state.setFocusedSplit(pane)}
      >
        <div className="flex min-w-0 items-center">
          <div className="min-w-0 flex-1">
            {fileTabs.length > 0 ? (
              <WorkspaceEditorTabs
                active={active?.relative ?? ""}
                files={fileTabs}
                canReopen={!!tabs.closed.length}
                canSave={canSave}
                fileIcon={(label) => <FileNameIcon name={label} />}
                onSelect={(id) => state.selectTab(pane, id)}
                onPreview={(relative, preview) => state.openInSplit({ relative, preview }, pane)}
                onTogglePin={(id) => state.moveSplitTab(pane, id)}
                onReorder={(id, index) => state.moveSplitTab(pane, id, index)}
                onClose={(id) => void state.close(id, pane)}
                onCloseGroup={(keep) => state.closeGroup(keep, pane)}
                onReopen={() => state.reopen(pane)}
                onSaveAll={() => void state.saveAll()}
                onCopy={(path, absolute) => void state.copyPath(path, absolute)}
                onReveal={state.reveal}
              />
            ) : null}
          </div>
          {showControls && (onToggleSplit || extraBarControls) ? (
            <div className="flex shrink-0 items-center gap-1 pr-1.5">
              {onToggleSplit ? (
                <IconButton
                  label={split ? "Close split editor" : "Split editor right"}
                  aria-pressed={split}
                  onClick={() => {
                    if (!split) state.seedSplitFromPrimary();
                    onToggleSplit();
                  }}
                >
                  <Columns2 />
                </IconButton>
              ) : null}
              {extraBarControls}
            </div>
          ) : null}
        </div>
        {pane === "primary" && overrideContent ? (
          overrideContent
        ) : active ? (
          <FilePreview
            key={JSON.stringify([state.ownerKey, pane, state.revision, active.relative])}
            owner={state.owner}
            target={active}
            datasetViews={state.datasetViews}
            review={review}
            navigation={state.primary.navigation}
            onSearchWorkspace={(query) => state.searchFiles.current?.(query)}
            onOpen={(next) => state.openInSplit(next, pane)}
            onRead={onRead}
          />
        ) : (
          <EmptyState
            title="Open a file"
            icon={FolderSearch}
            line={
              pane === "secondary"
                ? "Click a file in the explorer to open it in this split."
                : "Choose a file in this workspace or search by name and path."
            }
            action={{ label: "Quick Open", onClick: state.quickOpen }}
          />
        )}
      </div>
    );
  };

  if (!split) {
    return renderPane("primary", state.primary.tabs, state.primary.active, true);
  }

  return (
    <SplitPanes direction="horizontal" className="h-full min-h-0 min-w-0 flex-1 overflow-hidden">
      <SplitPane
        id="code-split-primary"
        order={0}
        minSize={25}
        defaultSize={50}
        className="flex min-h-0 min-w-0 flex-col overflow-hidden"
      >
        {renderPane("primary", state.primary.tabs, state.primary.active, false)}
      </SplitPane>
      <SplitHandle seam direction="horizontal" label="Resize split editor" />
      <SplitPane
        id="code-split-secondary"
        order={1}
        minSize={25}
        defaultSize={50}
        className="flex min-h-0 min-w-0 flex-col overflow-hidden"
      >
        {renderPane("secondary", state.splitTabs, state.splitActive, true)}
      </SplitPane>
    </SplitPanes>
  );
}
