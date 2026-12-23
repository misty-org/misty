import { useCallback, type ReactNode } from "react";
import { Columns2, FileDiff, FolderSearch, GitCommitHorizontal } from "lucide-react";
import {
  EmptyState,
  IconButton,
  SplitHandle,
  SplitPane,
  SplitPanes,
  TabStrip,
  WorkspaceEditorTabs,
} from "@misty/ui";
import { CodePlacesList } from "@/features/editor";
import type {
  EditorInlineFallbackRequest,
  EditorReviewTab,
  EditorSelectionContext,
  ProjectAccessClient,
  ProjectTarget,
} from "@/features/editor";
import { isHtmlFile, isMarkdownFile } from "@/features/agents/project_repository";
import { FileNameIcon } from "@/features/files";
import { AgentReviewFiles } from "./AgentReviewFiles";
import { FilePreview } from "./FilePreview";
import { documentKey } from "./workspace_drafts";
import { currentText } from "./workspace_edits";
import { isDataset, type EditorTabs, type EditorTarget } from "./editor_tabs";
import type { beginWorkspaceReview } from "./workspace_review";
import type { WorkspaceFileState } from "./use_workspace_file_state";

/**
 * Standalone code editor block supporting either a single code pane or a side-by-side split view
 * of two open files, plus optional closable Pierre diff review tabs (for commits and file diffs).
 */
export function WorkspaceCodeBlock({
  state,
  review,
  onRead,
  split = false,
  onToggleSplit,
  extraBarControls,
  reviewTabs,
  activeReviewId,
  onSelectReviewTab,
  onCloseReviewTab,
  renderReviewTab,
  onAskSelection,
  onInlineEditFallback,
  projectTarget,
  projectAccess,
  onOpenCommit,
}: {
  state: WorkspaceFileState;
  review?: typeof beginWorkspaceReview;
  onRead(path: string): void;
  split?: boolean;
  onToggleSplit?(): void;
  /** Optional controls appended at the end of the primary tab bar (e.g. Editor layout menu). */
  extraBarControls?: ReactNode;
  reviewTabs?: readonly EditorReviewTab[];
  activeReviewId?: string | null;
  onSelectReviewTab?(id: string | null): void;
  onCloseReviewTab?(id: string): void;
  renderReviewTab?(tab: EditorReviewTab): ReactNode;
  onAskSelection?(selection: EditorSelectionContext): void;
  onInlineEditFallback?(request: EditorInlineFallbackRequest): void;
  projectTarget?: ProjectTarget;
  projectAccess?: ProjectAccessClient;
  onOpenCommit?(sha: string): void;
}) {
  const canSave =
    !!state.pending.length &&
    !state.savingAll &&
    state.pending.every((path) => !state.drafts.get(documentKey(state.owner, path))?.saving);

  const activeReview =
    activeReviewId && reviewTabs ? reviewTabs.find((tab) => tab.id === activeReviewId) : undefined;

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
    const showReviewStrip = pane === "primary" && reviewTabs && reviewTabs.length > 0;

    return (
      <div
        className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
        onMouseDown={() => state.setFocusedSplit(pane)}
      >
        <div className="flex min-w-0 items-center border-b">
          <div className="flex min-w-0 flex-1 items-center overflow-hidden">
            {fileTabs.length > 0 ? (
              <div className="min-w-0 flex-1">
                <WorkspaceEditorTabs
                  active={pane === "primary" && activeReview ? "" : (active?.relative ?? "")}
                  files={fileTabs}
                  canReopen={!!tabs.closed.length}
                  canSave={canSave}
                  fileIcon={(label) => <FileNameIcon name={label} />}
                  onSelect={(id) => {
                    if (pane === "primary") onSelectReviewTab?.(null);
                    state.selectTab(pane, id);
                  }}
                  onPreview={(relative, preview) => {
                    if (pane === "primary") onSelectReviewTab?.(null);
                    state.openInSplit({ relative, preview }, pane);
                  }}
                  onTogglePin={(id) => state.moveSplitTab(pane, id)}
                  onReorder={(id, index) => state.moveSplitTab(pane, id, index)}
                  onClose={(id) => void state.close(id, pane)}
                  onCloseGroup={(keep) => state.closeGroup(keep, pane)}
                  onReopen={() => state.reopen(pane)}
                  onSaveAll={() => void state.saveAll()}
                  onCopy={(path, absolute) => void state.copyPath(path, absolute)}
                  onReveal={state.reveal}
                />
              </div>
            ) : null}
            {showReviewStrip ? (
              <TabStrip
                inline
                compact
                bordered={false}
                label="Diff review tabs"
                active={activeReview?.id ?? ""}
                tabs={reviewTabs.map((tab) => ({
                  id: tab.id,
                  label: tab.label,
                  icon:
                    tab.kind === "commit" ? (
                      <GitCommitHorizontal aria-hidden="true" />
                    ) : (
                      <FileDiff aria-hidden="true" />
                    ),
                  closeLabel: `Close ${tab.label}`,
                }))}
                onSelect={(id) => onSelectReviewTab?.(id)}
                onClose={(id) => onCloseReviewTab?.(id)}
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
                    if (split) state.leaveSplit();
                    else state.seedSplitFromPrimary();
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
        {pane === "primary" && activeReview && renderReviewTab ? (
          renderReviewTab(activeReview)
        ) : active ? (
          <FilePreview
            key={JSON.stringify([state.ownerKey, pane, state.revision, active.relative])}
            owner={state.owner}
            target={active}
            datasetViews={state.datasetViews}
            review={review}
            navigation={(pane === "secondary" ? state.secondary : state.primary).navigation}
            onSearchWorkspace={(query) => state.searchFiles.current?.(query)}
            onOpen={(next) => {
              if (pane === "primary") onSelectReviewTab?.(null);
              state.openInSplit(next, pane);
            }}
            onRead={onRead}
            onAskSelection={onAskSelection}
            onInlineEditFallback={onInlineEditFallback}
            projectTarget={projectTarget}
            projectAccess={projectAccess}
            onOpenCommit={onOpenCommit}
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

  const { owner } = state;
  const readText = useCallback((relative: string) => currentText(owner, relative), [owner]);
  const belowCode = (
    <>
      <CodePlacesList
        viewKey={documentKey(owner, "")}
        readText={readText}
        onOpen={(place) => {
          onSelectReviewTab?.(null);
          state.openInSplit(place, "primary");
        }}
      />
      <AgentReviewFiles
        owner={owner}
        active={activeReview ? undefined : state.primary.active?.relative}
        onOpen={(relative) => {
          onSelectReviewTab?.(null);
          state.openInSplit({ relative }, "primary");
        }}
      />
    </>
  );

  if (!split) {
    return (
      <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {renderPane("primary", state.primary.tabs, state.primary.active, true)}
        {belowCode}
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <SplitPanes direction="horizontal" className="min-h-0 min-w-0 flex-1 overflow-hidden">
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
      {belowCode}
    </div>
  );
}
