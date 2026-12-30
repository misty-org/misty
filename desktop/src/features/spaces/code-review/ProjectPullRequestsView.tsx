import { ProjectTrackerPicker } from "@/features/spaces/tasks/trackers/ProjectTrackerPicker";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import type { LocalTrackerTarget as TrackerTarget } from "@misty/work/git/tracker_pages";
import { usePullRequestStack } from "./use_pull_request_stack";
import { usePullRequestList } from "./use_pull_request_list";
import { forgeKindFromUrl, forgeLabelName, formatForgeError } from "@misty/work/git/forge_words";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { useSourceControl } from "@/features/settings/source_control";
import { withMergePreference, useReviewRefresh, reviewInterval } from "./review_preferences";
import { ReviewGuide } from "./SourceDraftAction";
import { OpenRequestTabs, type PrDetailTab } from "./OpenRequestTabs";
import { useCallback, useLayoutEffect, useState } from "react";
import {
  EmptyState,
  PullRequestActionDialog,
  SplitHandle,
  SplitPane,
  SplitPanes,
  notify,
  type PullRequestAction,
  type PullRequestActionDialogProps,
} from "@misty/ui";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { repositoryForgeAPI, type ForgePullRequest } from "@/features/agents/project_repository";
import { NewPullRequestDialog, PullRequestReviewDialog, type ReviewType } from "./PullRequestForms";
import { PullRequestList } from "./PullRequestList";
import { reviewThreadOwner, useThreadDrafts } from "./inline_review_threads";
import { ProjectDiscussions } from "./PullRequestDiscussions";
import { useReviewNotebook } from "./use_review_notebook";
import { reviewerLookup } from "./reviewer_lookup";
import { trackerFieldLookup } from "@/features/spaces/tasks/trackers/tracker_field_lookup";
import { checkLogLookup } from "./check_log_lookup";
import { FixChecksDraft } from "./FixChecksDraft";
import { PullRequestOverview } from "./PullRequestOverview";
import { useDiffDisplay } from "@/features/settings/diff_display";
import { RepositoryDiffFiles } from "./RepositoryDiffFiles";

export function ProjectPullRequestsView(props: Parameters<typeof CheckoutPullRequests>[0]) {
  return (
    <CheckoutPullRequests
      key={JSON.stringify([reviewThreadOwner(), props.spaceId, props.checkout, props.webUrl])}
      {...props}
    />
  );
}
function CheckoutPullRequests({
  spaceId,
  checkout,
  initialItem,
  trackerProject,
  teamTable,
  repoLabel,
  defaultBranch,
  webUrl,
  onStartWorkspace,
  canSwitch,
}: {
  checkout: string;
  spaceId?: string;
  initialItem?: TrackerTarget;
  teamTable?: React.ReactNode;
  trackerProject?: SpaceTeam;
  repoLabel: string;
  defaultBranch: string;
  webUrl: string | null;
  canSwitch?(): boolean;
  onStartWorkspace?(pr: ForgePullRequest): void;
}) {
  const settings = useSourceControl();
  const forge = forgeKindFromUrl(webUrl);
  const {
    stateFilter,
    setStateFilter,
    prs,
    listRevision,
    loading,
    error,
    pendingItem,
    activePr,
    refresh,
    load,
    selectPr,
    visibleTabs,
    closeTab,
    pickItem,
  } = usePullRequestList(checkout, initialItem, settings.filter);
  const [tab, setDetailTab] = useState<PrDetailTab>("overview");
  const detailTab = tab === "guide" && !settings.guides ? "overview" : tab;
  const display = useDiffDisplay();
  const [descOpen, setDescOpen] = useState(true);
  const [activityOpen, setActivityOpen] = useState(true);
  const [comments, setComments] = useState<Record<number, string>>({});
  const [commenting, setCommenting] = useState(false);
  const [actionBusy, setActionBusy] = useState(false);
  const [reviewDialog, setReviewDialog] = useState<ReviewType | null>(null);
  const [reviews, setReviews] = useState<Record<number, string>>({});
  const [pendingAction, setPendingAction] = useState<PullRequestAction | null>(null);
  const notebook = useReviewNotebook(spaceId, settings.guides);
  const [reviewersOpen, setReviewersOpen] = useState(false);
  const [fixingChecks, setFixingChecks] = useState(false);
  const [creatingPr, setCreatingPr] = useState(false);
  const commentText = activePr ? (comments[activePr.number] ?? "") : "";
  const setCommentText = (text: string) => {
    if (activePr) setComments((prev) => ({ ...prev, [activePr.number]: text }));
  };

  const selectedNumber = activePr?.number;
  const headSha = forge === "gitlab" ? activePr?.ciHeadSha : activePr?.headSha;
  const discussionKey = JSON.stringify([checkout, selectedNumber, activePr?.url, headSha]);
  const threadDrafts = useThreadDrafts(discussionKey);
  const reviewBody = activePr ? (reviews[activePr.number] ?? "") : "";
  const setReviewBody = (text: string) => {
    if (activePr) setReviews((prev) => ({ ...prev, [activePr.number]: text }));
  };
  useLayoutEffect(() => {
    setPendingAction(null);
    setReviewDialog(null);
  }, [selectedNumber, headSha, activePr?.state, activePr?.isDraft, activePr?.autoMerge]);
  const readMergeOptions = useCallback(
    async () =>
      withMergePreference(await repositoryForgeAPI.mergeOptions(checkout), settings.merge),
    [checkout, settings.merge],
  );
  const sourceArgs = [checkout, webUrl, spaceId, loading || !!error || actionBusy] as const;
  const isMergeAction = pendingAction === "merge" || pendingAction === "disable-auto";
  const stack = usePullRequestStack({
    pr: activePr,
    listRevision,
    checkout,
    webUrl,
    spaceId,
    teamId: trackerProject?.id ?? initialItem?.projectId,
    filter: stateFilter,
    loading,
    failedList: !!error,
    busy: actionBusy,
    setBusy: setActionBusy,
    readOptions: readMergeOptions,
    pickItem,
    reload: load,
    async onMerged(number) {
      if (pendingItem.current?.number === number && pendingItem.current.filter !== "all")
        pendingItem.current = undefined;
      await refresh.current?.();
    },
  });
  useLayoutEffect(() => {
    if (!stack.single && isMergeAction) setPendingAction(null);
  }, [stack.single, isMergeAction]);
  const paused =
    stack.reviewing ||
    reviewersOpen ||
    fixingChecks ||
    loading ||
    error ||
    reviewDialog ||
    pendingAction ||
    creatingPr ||
    commenting ||
    actionBusy ||
    detailTab !== "overview" ||
    commentText ||
    Object.values(threadDrafts.drafts).some(Boolean);
  const panel = useReviewRefresh(paused ? null : reviewInterval(settings.refresh, activePr), load);
  const submitComment = async () => {
    if (!activePr || !commentText.trim() || commenting) return;
    setCommenting(true);
    try {
      await repositoryForgeAPI.commentPullRequest(checkout, activePr.number, commentText.trim());
      setComments((prev) =>
        prev[activePr.number] === commentText ? { ...prev, [activePr.number]: "" } : prev,
      );
      notify({ message: `Comment posted to #${activePr.number}.` });
      await refresh.current?.();
    } catch (cause) {
      notify({
        message: formatForgeError(cause, "Couldn't post comment."),
        tone: "error",
      });
    } finally {
      setCommenting(false);
    }
  };

  const checkoutBranch = async () => {
    if (!activePr || actionBusy || (canSwitch && !canSwitch())) return;
    setActionBusy(true);
    try {
      await repositoryForgeAPI.checkoutPullRequest(checkout, activePr.number);
      checkoutChanged(checkout);
      notify({ message: `Checked out ${activePr.headRef}.` });
    } catch (cause) {
      notify({
        message: formatForgeError(cause, "Couldn't check out branch."),
        tone: "error",
      });
    } finally {
      setActionBusy(false);
    }
  };

  const applyAction: PullRequestActionDialogProps["onSubmit"] = async (method, auto) => {
    if (!activePr || !pendingAction || actionBusy) throw Error("Refresh the pull request.");
    setActionBusy(true);
    try {
      const target = isMergeAction ? stack.singleTarget() : undefined;
      if (pendingAction === "merge") {
        await repositoryForgeAPI.mergePullRequest(
          checkout,
          activePr.number,
          auto,
          method,
          activePr.headSha,
          ...(target ? ([target] as const) : ([] as const)),
        );
      } else {
        await repositoryForgeAPI.transitionPullRequest(checkout, activePr.number, pendingAction);
      }
      if (
        pendingItem.current?.number === activePr.number &&
        pendingItem.current.filter !== "all" &&
        (pendingAction === "close" ||
          pendingAction === "reopen" ||
          (pendingAction === "merge" && !auto))
      )
        pendingItem.current = undefined;
      notify({ message: `Pull request #${activePr.number} updated.` });
      await refresh.current?.();
    } catch (cause) {
      throw new Error(formatForgeError(cause, "Couldn't update this pull request."));
    } finally {
      setActionBusy(false);
    }
  };

  const submitReview = async () => {
    if (!activePr || !reviewDialog || actionBusy) return;
    if (reviewDialog === "request-changes" && !reviewBody.trim()) return;
    setActionBusy(true);
    try {
      await repositoryForgeAPI.reviewPullRequest(
        checkout,
        activePr.number,
        reviewDialog,
        reviewBody.trim(),
      );
      setReviewBody("");
      setReviewDialog(null);
      notify({
        message:
          reviewDialog === "approve"
            ? `Approved #${activePr.number}.`
            : `Requested changes on #${activePr.number}.`,
      });
      await refresh.current?.();
    } catch (cause) {
      notify({
        message: formatForgeError(cause, "Review failed."),
        tone: "error",
      });
    } finally {
      setActionBusy(false);
    }
  };

  return (
    <section
      ref={panel}
      aria-label="Pull requests"
      className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
    >
      <SplitPanes direction="horizontal" className="min-h-0 flex-1 overflow-hidden">
        <SplitPane
          defaultSize={36}
          minSize={24}
          maxSize={52}
          className="flex min-h-0 flex-col overflow-hidden"
        >
          <PullRequestList
            initialSort={settings.sort}
            prs={prs}
            forge={forge}
            repoLabel={repoLabel}
            activeNumber={selectedNumber}
            selectPr={selectPr}
            stateFilter={stateFilter}
            setStateFilter={setStateFilter}
            loading={loading}
            error={error}
            load={load}
            onCreate={() => setCreatingPr(true)}
          />
          {teamTable}
          {trackerProject && prs.length >= 50 && (
            <ProjectTrackerPicker
              team={trackerProject}
              source="prs"
              filter={stateFilter}
              disabled={loading}
              onPick={pickItem}
            />
          )}
        </SplitPane>
        <SplitHandle direction="horizontal" seam label="Resize pull requests list" />
        <SplitPane className="flex min-h-0 flex-col overflow-hidden">
          {activePr ? (
            <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
              <OpenRequestTabs
                visibleTabs={visibleTabs}
                activePr={activePr}
                detailTab={detailTab}
                selectPr={selectPr}
                closeTab={closeTab}
                setDetailTab={setDetailTab}
                guides={settings.guides}
              />
              {detailTab === "guide" ? (
                <ReviewGuide
                  startTour={() => setDetailTab("files")}
                  notebook={notebook}
                  key={discussionKey}
                  spaceId={spaceId}
                  checkout={checkout}
                  repoLabel={repoLabel}
                  pr={activePr}
                />
              ) : detailTab === "files" ? (
                <RepositoryDiffFiles
                  spaceId={spaceId}
                  repoLabel={repoLabel}
                  notebook={notebook}
                  remote={webUrl}
                  threadDrafts={threadDrafts}
                  key={discussionKey}
                  pr={activePr}
                  checkout={checkout}
                  display={display}
                  onActive={setReviewersOpen}
                />
              ) : (
                <PullRequestOverview
                  stack={stack.panel}
                  checkout={checkout}
                  spaceId={spaceId}
                  checkLogs={checkLogLookup(activePr, ...sourceArgs)}
                  reviewers={reviewerLookup(activePr, ...sourceArgs)}
                  fields={trackerFieldLookup("pr", activePr, ...sourceArgs)}
                  onReviewersActive={setReviewersOpen}
                  checksAction={
                    spaceId &&
                    webUrl && (
                      <FixChecksDraft
                        key={discussionKey}
                        checkout={checkout}
                        spaceId={spaceId}
                        remote={webUrl}
                        pr={activePr}
                        disabled={loading || !!error || actionBusy}
                        onActive={setFixingChecks}
                      />
                    )
                  }
                  discussions={
                    <ProjectDiscussions
                      key={discussionKey}
                      source={[activePr, ...sourceArgs]}
                      drafts={threadDrafts}
                      spaceId={spaceId}
                      repoLabel={repoLabel}
                      branch={activePr.headRef}
                      onActive={setReviewersOpen}
                    />
                  }
                  activePr={activePr}
                  forge={forge}
                  repoLabel={repoLabel}
                  load={load}
                  loading={loading}
                  actionBusy={actionBusy}
                  checkoutBranch={checkoutBranch}
                  onStartWorkspace={onStartWorkspace ? () => onStartWorkspace(activePr) : undefined}
                  setReviewDialog={setReviewDialog}
                  setPendingAction={setPendingAction}
                  commentText={commentText}
                  setCommentText={setCommentText}
                  commenting={commenting}
                  submitComment={submitComment}
                  descOpen={descOpen}
                  setDescOpen={setDescOpen}
                  activityOpen={activityOpen}
                  setActivityOpen={setActivityOpen}
                />
              )}
            </div>
          ) : (
            <EmptyState
              title="No pull request selected"
              line={
                webUrl
                  ? `Open pull requests for ${repoLabel || "this repository"} appear here with checks, reviews, and full diffs.`
                  : "Choose a pull request from the list or create a new one."
              }
              action={
                webUrl
                  ? {
                      label: `Open on ${forgeLabelName(forge)}`,
                      onClick: () =>
                        void openExternalLink(
                          forge === "gitlab" ? `${webUrl}/-/merge_requests` : `${webUrl}/pulls`,
                        ),
                    }
                  : undefined
              }
            />
          )}
        </SplitPane>
      </SplitPanes>

      {activePr && pendingAction && (!isMergeAction || stack.single) && (
        <PullRequestActionDialog
          key={JSON.stringify([checkout, activePr.number, activePr.headSha, pendingAction])}
          title={activePr.title}
          number={activePr.number}
          action={pendingAction}
          head={activePr.headRef}
          headSha={activePr.headSha}
          base={activePr.baseRef}
          mergeState={activePr.mergeState}
          checks={activePr.checks}
          allowAuto={!activePr.autoMerge && (!!activePr.headSha || forge === "gitlab")}
          readOptions={activePr.headSha ? readMergeOptions : undefined}
          onClose={() => setPendingAction(null)}
          onSubmit={applyAction}
        />
      )}

      <PullRequestReviewDialog
        number={selectedNumber}
        reviewDialog={reviewDialog}
        setReviewDialog={setReviewDialog}
        reviewBody={reviewBody}
        setReviewBody={setReviewBody}
        actionBusy={actionBusy}
        submitReview={submitReview}
      />
      <NewPullRequestDialog
        spaceId={spaceId}
        draftByDefault={settings.draft}
        checkout={checkout}
        repoLabel={repoLabel}
        defaultBranch={defaultBranch}
        creatingPr={creatingPr}
        setCreatingPr={setCreatingPr}
        onCreated={() => refresh.current?.()}
      />
    </section>
  );
}
