import { FolderSearch } from "lucide-react";
import { EmptyState, WorkspaceEditorTabs } from "@misty-ui/desktop";
import { isHtmlFile, isMarkdownFile } from "@/features/agents/projectRepository";
import { FileNameIcon } from "@/features/file-access";
import { AgentReviewFiles } from "./AgentReviewFiles";
import { FilePreview } from "./FilePreview";
import { documentKey } from "./workspaceDrafts";
import { isDataset } from "./editorTabs";
import type { beginWorkspaceReview } from "./workspaceReview";
import type { WorkspaceFileState } from "./useWorkspaceFileState";

/** The open files as tabs, the one being read, and the files an agent changed under it. */
export function WorkspaceCodeBlock({
  state,
  review,
  onRead,
}: {
  state: WorkspaceFileState;
  review?: typeof beginWorkspaceReview;
  onRead(path: string): void;
}) {
  const { owner } = state;
  const { tabs, active, open, navigation } = state.primary;
  const canSave =
    !!state.pending.length &&
    !state.savingAll &&
    state.pending.every((path) => !state.drafts.get(documentKey(owner, path))?.saving);
  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {tabs.files.length ? (
        <div className="min-w-0 border-b">
          <WorkspaceEditorTabs
            active={active?.relative ?? ""}
            files={tabs.files.map((file) => ({
              ...file,
              markdown: isMarkdownFile(file.relative),
              html: isHtmlFile(file.relative),
              dataset: isDataset(file.relative),
              dirty: state.pending.includes(file.relative),
            }))}
            canReopen={!!tabs.closed.length}
            canSave={canSave}
            fileIcon={(label) => <FileNameIcon name={label} />}
            onSelect={state.selectTab}
            onPreview={(relative, preview) => open({ relative, preview })}
            onTogglePin={(id) => state.moveTab(id)}
            onReorder={state.moveTab}
            onClose={(id) => void state.close(id)}
            onCloseGroup={state.closeGroup}
            onReopen={state.reopen}
            onSaveAll={() => void state.saveAll()}
            onCopy={(path, absolute) => void state.copyPath(path, absolute)}
            onReveal={state.reveal}
          />
        </div>
      ) : null}
      {active ? (
        <FilePreview
          key={JSON.stringify([state.ownerKey, state.revision, active.relative])}
          owner={owner}
          target={active}
          datasetViews={state.datasetViews}
          review={review}
          navigation={navigation}
          onSearchWorkspace={(query) => state.searchFiles.current?.(query)}
          onOpen={open}
          onRead={onRead}
        />
      ) : (
        <EmptyState
          title="Open a file"
          icon={FolderSearch}
          line="Choose a file in this workspace or search by name and path."
          action={{ label: "Quick Open", onClick: state.quickOpen }}
        />
      )}
      <AgentReviewFiles
        owner={owner}
        active={active?.relative}
        onOpen={(relative) => open({ relative })}
      />
    </div>
  );
}
