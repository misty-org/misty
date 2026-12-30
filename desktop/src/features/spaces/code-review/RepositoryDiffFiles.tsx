import { useEffect, useMemo, useState } from "react";
import {
  CombinedDiffViewer,
  EmptyState,
  ErrorState,
  OptionSelect,
  PaneLoading,
  Text,
  notify,
  type DiffDisplay,
  type PRLineDraft,
} from "@misty/ui";
import { formatForgeError } from "@misty/work/git/forge_words";
import { FileNameIcon } from "@/features/file-access";
import {
  repositoryForgeAPI,
  type ForgePullRequest,
  type GitPatchDiff,
} from "@/features/agents/project_repository";
import type { createCommitCompareReads } from "./git_history_commit_compare";
import { usePrivateNotes, type useReviewNotebook } from "./use_review_notebook";
import { PrivateDiffNotes } from "./PrivateDiffNotes";
import { useReviewViewKey } from "./review_view_key";
import type { ThreadDrafts } from "./inline_review_threads";
import { PullRequestDiscussions } from "./PullRequestDiscussions";
import { pullRequestScope } from "./pull_request_scope";
import { useDiffTour } from "./use_diff_tour";
import { WorkDraftDialog } from "@/features/spaces/tasks/WorkDraftDialog";
import { useFileReview } from "./use_file_review";
import { useFileSteps } from "./use_file_steps";
import { formatMultilineCommentBody } from "./gitlab_inline_review";
import { GitLabBatchReviewBar } from "./GitLabBatchReviewBar";
import { ReviewDraftButtons, useReviewDraftController } from "./ReviewDraftButtons";
import {
  formatPullRequestFileDraft,
  formatPullRequestFilesSummaryDraft,
  type ReviewDraftMode,
} from "./review_draft_prompts";

type Props = {
  spaceId?: string;
  repoLabel?: string;
  remote?: string | null;
  checkout: string;
  notebook?: ReturnType<typeof useReviewNotebook>;
  threadDrafts?: ThreadDrafts;
  parentNumber?: number;
  compareKey?: string;
  readCompare?: ReturnType<typeof createCommitCompareReads>;
  display: DiffDisplay;
  onActive?(active: boolean): void;
} & ({ pr: ForgePullRequest; sha?: never } | { sha: string; pr?: never });

// Keyed by commit or PR head. Layout survives navigation, but a different
// revision must never show the previous patch, folded paths or a late error.
export function RepositoryDiffFiles({
  spaceId,
  repoLabel,
  remote,
  checkout,
  notebook,
  threadDrafts,
  pr,
  sha,
  parentNumber,
  compareKey,
  readCompare,
  display,
  onActive,
}: Props) {
  const [diff, setDiff] = useState<GitPatchDiff | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [selectedFile, setSelectedFile] = useState("__all__");
  const files = useFileSteps();
  const number = pr?.number;
  const kind = pr ? "pull request" : "commit";
  const failure = `Couldn't load ${kind} diff`;
  const reviewDraft = useReviewDraftController({
    spaceId,
    checkout,
    repoLabel,
    branch: pr?.headRef,
    onActive,
  });
  const viewStateKey = useReviewViewKey(
    { spaceId, checkout, pr, sha, compareKey, parentNumber },
    diff,
  );
  const scope = useMemo(() => {
    if (!pr || !remote || !["open", "opened"].includes(pr.state.toLowerCase())) return;
    return pullRequestScope(pr, checkout, remote, spaceId, false);
  }, [pr, checkout, remote, spaceId]);
  const gitlab = scope?.gitlab ? scope : undefined;
  const headSha = gitlab?.target.headSha ?? pr?.headSha;
  const review = useFileReview(checkout, pr, diff, gitlab);
  const [batchMode, setBatchMode] = useState(false);
  const [pendingDrafts, setPendingDrafts] = useState<PRLineDraft[]>([]);
  const [submittingBatch, setSubmittingBatch] = useState(false);
  const tour = useDiffTour({ notebook, pr, scope, snapshot: review.guideSnapshot, diff });
  const notes = usePrivateNotes(notebook, checkout, pr, review.snapshot, diff);
  const enabled = !!(threadDrafts && headSha && (gitlab || pr?.state.toLowerCase() === "open"));
  const baseControls =
    notes && review.controls
      ? {
          ...review.controls,
          comments: [...review.controls.comments, ...notes.items],
          onKeepPrivate: notes.keep,
        }
      : review.controls;
  const controls =
    baseControls && batchMode && review.controls?.onCommentBatch
      ? {
          ...baseControls,
          onComment: async (draft: PRLineDraft) => {
            const body = formatMultilineCommentBody(draft.body, draft.startLine, draft.line);
            setPendingDrafts((prev) => [...prev, { ...draft, body }]);
          },
        }
      : baseControls;
  const submitBatch = async () => {
    if (!review.controls?.onCommentBatch || submittingBatch || pendingDrafts.length === 0) return;
    setSubmittingBatch(true);
    try {
      const result = await review.controls.onCommentBatch(pendingDrafts);
      setPendingDrafts(result.failed.map((item) => item.draft));
    } catch (cause) {
      notify({
        tone: "error",
        message: cause instanceof Error ? cause.message : "Could not submit review batch.",
      });
    } finally {
      setSubmittingBatch(false);
    }
  };
  useEffect(() => {
    let cancelled = false;
    const dispatch = () =>
      sha !== undefined
        ? parentNumber
          ? repositoryForgeAPI.commitDiff(checkout, sha, parentNumber)
          : repositoryForgeAPI.commitDiff(checkout, sha)
        : repositoryForgeAPI.pullRequestDiff(checkout, number!);
    const request = readCompare && compareKey ? readCompare(compareKey, dispatch) : dispatch();
    void request
      .then((result) => {
        if (!cancelled) setDiff(result);
      })
      .catch((cause) => {
        if (!cancelled) setError(formatForgeError(cause, failure + "."));
      });
    return () => {
      cancelled = true;
    };
  }, [checkout, sha, parentNumber, number, failure, compareKey, readCompare, attempt]);
  const diffFiles = diff?.files ?? [];
  const activeFilePath =
    selectedFile === "__all__" || diffFiles.some((file) => file.path === selectedFile)
      ? selectedFile
      : "__all__";
  const startFileDraft = (mode: ReviewDraftMode) => {
    if (!pr || !diffFiles.length) return;
    if (activeFilePath === "__all__") {
      reviewDraft.start({
        mode,
        title:
          mode === "quote"
            ? `Quote changed files in #${pr.number}`
            : `Send changed files in #${pr.number} to agent`,
        prompt: formatPullRequestFilesSummaryDraft(pr, diffFiles, mode),
      });
      return;
    }
    const picked = diffFiles.find((file) => file.path === activeFilePath);
    if (!picked) return;
    reviewDraft.start({
      mode,
      title:
        mode === "quote"
          ? `Quote ${picked.path} from #${pr.number}`
          : `Send ${picked.path} from #${pr.number} to agent`,
      prompt: formatPullRequestFileDraft(pr, picked, mode),
    });
  };
  return (
    <>
      {notes && notes.items.length > 0 && (
        <PrivateDiffNotes key={notes.key} notes={notes} repoLabel={repoLabel} />
      )}
      {enabled && threadDrafts && pr && headSha && review.focus && (
        <PullRequestDiscussions
          checkout={checkout}
          number={pr.number}
          url={pr.url}
          headSha={headSha}
          spaceId={spaceId}
          repoLabel={repoLabel}
          branch={pr.headRef}
          onActive={onActive}
          gitlab={gitlab}
          github={!scope?.gitlab ? scope : undefined}
          focus={review.focus}
          {...threadDrafts}
        />
      )}
      {tour?.question && (
        <WorkDraftDialog
          {...tour.question}
          checkout={checkout}
          repoLabel={repoLabel}
          branch={pr?.headRef}
        />
      )}
      {review.controls?.onCommentBatch && (
        <GitLabBatchReviewBar
          batchMode={batchMode}
          onBatchModeChange={setBatchMode}
          pending={pendingDrafts}
          submitting={submittingBatch}
          onRemove={(index) =>
            setPendingDrafts((prev) => prev.filter((_, itemIndex) => itemIndex !== index))
          }
          onClear={() => setPendingDrafts([])}
          onSubmit={() => void submitBatch()}
        />
      )}
      {pr && reviewDraft.canDraft && diffFiles.length > 0 ? (
        <div className="flex shrink-0 items-center justify-between gap-2 border-b px-3 py-1.5">
          {diffFiles.length > 1 ? (
            <div className="min-w-0 flex-1">
              <OptionSelect
                aria-label="Changed file to draft"
                value={activeFilePath}
                onValueChange={setSelectedFile}
                options={[
                  { value: "__all__", label: `All changed files (${diffFiles.length})` },
                  ...diffFiles.map((file) => ({
                    value: file.path,
                    label: `${file.path} (+${file.added}/-${file.removed})`,
                  })),
                ]}
              />
            </div>
          ) : (
            <Text size="meta" tone="muted" full className="min-w-0 flex-1">
              {diffFiles[0]!.path}
            </Text>
          )}
          <ReviewDraftButtons
            itemLabel={
              activeFilePath === "__all__"
                ? `changed files in #${pr.number}`
                : `${activeFilePath} in #${pr.number}`
            }
            onQuote={() => startFileDraft("quote")}
            onSend={() => startFileDraft("send")}
          />
        </div>
      ) : null}
      {reviewDraft.dialog}
      <div ref={files} className="contents">
        <CombinedDiffViewer
          guide={tour?.options}
          viewStateKey={viewStateKey}
          review={controls && !enabled ? { ...controls, onOpenThread: undefined } : controls}
          reviewError={review.error}
          onRefreshReview={review.refresh}
          files={diff?.files ?? []}
          {...display}
          summary={!diff && pr ? `${pr.headRef} → ${pr.baseRef}` : undefined}
          additions={pr?.additions}
          deletions={pr?.deletions}
          renderIcon={(name) => <FileNameIcon name={name} />}
          placeholder={
            error ? (
              <ErrorState
                title={failure}
                line={error}
                action={{
                  label: "Try again",
                  onClick: () => {
                    setError(null);
                    setAttempt((value) => value + 1);
                  },
                }}
              />
            ) : !diff ? (
              <PaneLoading label={`Loading ${kind} diff`} />
            ) : !diff.files.length ? (
              <EmptyState
                title={
                  pr ? "No changed files in this pull request" : "No changed files in this commit"
                }
              />
            ) : undefined
          }
        />
      </div>
    </>
  );
}
