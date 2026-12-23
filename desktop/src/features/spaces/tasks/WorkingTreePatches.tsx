import { CombinedDiffViewer, EmptyState, PaneLoading, SkippedConflictNotice } from "@misty/ui";
import type { GitPatchDiff, WorkingDiffScope } from "@/features/agents/project_repository";
import { FileNameIcon } from "@/features/files";
import { useDiffDisplay } from "@/features/settings/diff_display";

export function WorkingTreePatches({
  shownFiles,
  loading,
  repoLabel,
  defaultBranch,
  scope,
  selected,
  count,
  filtered,
  failed,
  skipped,
  onReviewConflicts,
}: {
  shownFiles: GitPatchDiff["files"];
  loading: boolean;
  repoLabel: string;
  defaultBranch: string;
  scope: WorkingDiffScope;
  selected: string | null;
  count: number;
  filtered: boolean;
  failed: boolean;
  skipped: number;
  onReviewConflicts(): void;
}) {
  const display = useDiffDisplay();
  const visible = selected ? 1 : count - skipped;
  const missing = Math.max(0, visible - shownFiles.length);
  const label = visible === 1 ? "1 file changed" : `${visible} files changed`;
  const notice = skipped > 0 && (
    <SkippedConflictNotice count={skipped} onReview={onReviewConflicts} />
  );
  if (notice && !visible) return notice;
  return (
    <>
      {notice}
      <CombinedDiffViewer
        files={shownFiles}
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
    </>
  );
}
