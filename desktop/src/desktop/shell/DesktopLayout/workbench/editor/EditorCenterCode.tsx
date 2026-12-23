import type { ReactNode } from "react";
import type { CommitGraphEntry } from "@misty/ui";
import {
  EditorDiffTab,
  type EditorInlineFallbackRequest,
  type EditorReviewTab,
  type EditorSelectionContext,
  type ProjectAccessClient,
  type ProjectTarget,
} from "@/features/editor";
import { beginWorkspaceReview } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_review";
import type { WorkspaceFileState } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/use_workspace_file_state";
import { WorkspaceCodeBlock } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/WorkspaceCodeBlock";

export function EditorCenterCode({
  hasFolder,
  fileState,
  onRead,
  split,
  onToggleSplit,
  toolbarMenu,
  reviewTabs,
  activeReviewId,
  onSelectReviewTab,
  onCloseReviewTab,
  onAskSelection,
  onInlineEditFallback,
  projectTarget,
  projectAccess,
  onOpenCommitBySha,
  onExplainCommit,
  unlinkedFallback,
}: {
  hasFolder: boolean;
  fileState: WorkspaceFileState;
  onRead(path: string): void;
  split: boolean;
  onToggleSplit(): void;
  toolbarMenu: ReactNode;
  reviewTabs: readonly EditorReviewTab[];
  activeReviewId: string | null;
  onSelectReviewTab(id: string | null): void;
  onCloseReviewTab(id: string): void;
  onAskSelection(selection: EditorSelectionContext): void;
  onInlineEditFallback(request: EditorInlineFallbackRequest): void;
  projectTarget?: ProjectTarget;
  projectAccess?: ProjectAccessClient;
  onOpenCommitBySha(sha: string): void;
  onExplainCommit(commit: CommitGraphEntry): void;
  unlinkedFallback: ReactNode;
}) {
  if (!hasFolder) {
    return (
      <div className="flex h-full min-h-0 flex-1 flex-col">
        <div className="flex justify-end p-1.5">{toolbarMenu}</div>
        <div className="flex min-h-0 flex-1 items-center justify-center">{unlinkedFallback}</div>
      </div>
    );
  }
  return (
    <WorkspaceCodeBlock
      state={fileState}
      review={beginWorkspaceReview}
      onRead={onRead}
      split={split}
      onToggleSplit={onToggleSplit}
      extraBarControls={toolbarMenu}
      reviewTabs={reviewTabs}
      activeReviewId={activeReviewId}
      onSelectReviewTab={onSelectReviewTab}
      onCloseReviewTab={onCloseReviewTab}
      onAskSelection={onAskSelection}
      onInlineEditFallback={onInlineEditFallback}
      projectTarget={projectTarget}
      projectAccess={projectAccess}
      onOpenCommit={onOpenCommitBySha}
      renderReviewTab={(tab) =>
        projectAccess ? (
          <EditorDiffTab
            tab={tab}
            access={projectAccess}
            onSelectCommit={onOpenCommitBySha}
            onOpenFile={(path) => {
              onSelectReviewTab(null);
              fileState.openInSplit({ relative: path }, "primary");
            }}
            onExplainCommit={onExplainCommit}
          />
        ) : null
      }
    />
  );
}
