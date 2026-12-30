import { useState } from "react";
import { Pencil } from "lucide-react";
import {
  Button,
  CombinedDiffViewer,
  EmptyState,
  PaneLoading,
  SkippedConflictNotice,
  Text,
} from "@misty/ui";
import type { GitPatchDiff, WorkingDiffScope } from "@/features/agents/project_repository";
import { FileNameIcon } from "@/features/file-access";
import { useDiffDisplay } from "@/features/settings/diff_display";
import { InlineDiffEditor } from "@/features/agents/tool_host";
import { ReviewDraftButtons, useReviewDraftController } from "./ReviewDraftButtons";
import { formatWorkingDiffDraft, type ReviewDraftMode } from "./review_draft_prompts";
import { useFileSteps } from "./use_file_steps";
import { useWorkingReview } from "./use_working_review";
import { WorkingReviewBar } from "./WorkingReviewBar";

export function WorkingTreePatches({
  shownFiles,
  loading,
  checkout,
  spaceId,
  branch,
  repoLabel,
  defaultBranch,
  scope,
  selected,
  count,
  filtered,
  failed,
  skipped,
  onReviewConflicts,
  account,
  conversationId,
}: {
  shownFiles: GitPatchDiff["files"];
  loading: boolean;
  checkout?: string;
  spaceId?: string;
  branch?: string;
  repoLabel: string;
  defaultBranch: string;
  scope: WorkingDiffScope;
  selected: string | null;
  count: number;
  filtered: boolean;
  failed: boolean;
  skipped: number;
  onReviewConflicts(): void;
  account?: string;
  conversationId?: string;
}) {
  const display = useDiffDisplay();
  const [editingPath, setEditingPath] = useState<string | null>(null);
  const reviewDraft = useReviewDraftController({
    spaceId,
    checkout,
    repoLabel,
    branch,
  });
  const files = useFileSteps();
  const review = useWorkingReview({ account, checkout, scope, files: shownFiles });
  const visible = selected ? 1 : count - skipped;
  const missing = Math.max(0, visible - shownFiles.length);
  const label = visible === 1 ? "1 file changed" : `${visible} files changed`;
  const notice = skipped > 0 && (
    <SkippedConflictNotice count={skipped} onReview={onReviewConflicts} />
  );
  if (notice && !visible) return notice;

  const startDiffDraft = (mode: ReviewDraftMode) => {
    if (!shownFiles.length) return;
    const item = selected || `${shownFiles.length} changed files`;
    reviewDraft.start({
      mode,
      title: mode === "quote" ? `Quote ${item}` : `Send ${item} to agent`,
      prompt: formatWorkingDiffDraft(shownFiles, repoLabel, selected, mode),
    });
  };

  const editableRelative = selected || (shownFiles.length === 1 ? shownFiles[0]!.path : null);
  const fullEditablePath =
    checkout && editableRelative
      ? `${checkout.replace(/[\\/]+$/, "")}/${editableRelative.replace(/^\/+/, "")}`
      : null;

  return (
    <>
      {notice}
      {(reviewDraft.canDraft || fullEditablePath) && shownFiles.length > 0 ? (
        <div className="flex shrink-0 items-center justify-between gap-2 border-b px-3 py-1.5">
          <Text size="meta" tone="muted" full className="min-w-0 flex-1">
            {selected ??
              `${shownFiles.length} ${shownFiles.length === 1 ? "file" : "files"} in view`}
          </Text>
          <div className="flex items-center gap-1.5">
            {fullEditablePath && editableRelative ? (
              <Button
                variant={editingPath === fullEditablePath ? "primary" : "quiet"}
                size="sm"
                icon={Pencil}
                onClick={() =>
                  setEditingPath((cur) => (cur === fullEditablePath ? null : fullEditablePath))
                }
              >
                {editingPath === fullEditablePath ? "Close editor" : "Edit inline"}
              </Button>
            ) : null}
            {reviewDraft.canDraft ? (
              <ReviewDraftButtons
                itemLabel={selected ? `diff of ${selected}` : "visible changes"}
                disabled={loading}
                onQuote={() => startDiffDraft("quote")}
                onSend={() => startDiffDraft("send")}
              />
            ) : null}
          </div>
        </div>
      ) : null}
      {editingPath && editableRelative ? (
        <InlineDiffEditor
          key={editingPath}
          filePath={editingPath}
          displayPath={editableRelative}
          rootPath={checkout}
          onClose={() => setEditingPath(null)}
        />
      ) : null}
      {reviewDraft.dialog}
      <WorkingReviewBar review={review} conversationId={conversationId} draft={reviewDraft} />
      <div ref={files} className="contents">
        <CombinedDiffViewer
          files={shownFiles}
          review={review.controls}
          {...display}
          missing={missing}
          summary={repoLabel ? `${label} in ${repoLabel}` : label}
          renderIcon={(name) => <FileNameIcon name={name} />}
          placeholder={
            loading ? (
              <PaneLoading label="Loading diff" />
            ) : failed ? (
              <EmptyState title="Diff unavailable" />
            ) : !shownFiles.length && missing > 0 ? (
              <EmptyState
                title="No text preview available"
                explain
                line={
                  selected ??
                  "Select a file to inspect its status. Large or binary files may not have a text diff."
                }
              />
            ) : !shownFiles.length ? (
              <EmptyState
                title={filtered ? "No matching changes" : "No changes to review"}
                line={
                  filtered
                    ? undefined
                    : scope === "base"
                      ? `Your branch matches ${defaultBranch || "the default branch"}.`
                      : "Edit or stage files in your local checkout to inspect diffs and commit here."
                }
              />
            ) : undefined
          }
        />
      </div>
    </>
  );
}
