import { useLayoutEffect, useRef, type ReactNode } from "react";
import {
  ArrowUp,
  PanelsTopLeft,
  CheckCircle2,
  ExternalLink,
  GitBranch,
  GitMerge,
  GitPullRequest,
  Link2,
  RefreshCw,
  Undo2,
  XCircle,
} from "lucide-react";
import {
  ActionBar,
  Badge,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuItem,
  MenuTrigger,
  Pressable,
  PullRequestReviewers,
  PullRequestStackPanel,
  type PullRequestStackPanelProps,
  GitHubItemFields,
  type ItemFieldSource,
  type ReviewerSource,
  PullRequestChecks,
  type CheckLogLookup,
  Surface,
  Text,
  Textarea,
  notify,
  pullRequestActionTitles,
  type ActionBarItem,
  type ForgeKind,
  type PullRequestAction,
} from "@misty-ui/desktop";
import {
  prStateLabel,
  prStateTone,
  pullRequestMoves,
  relativeTime,
  reviewBadge,
} from "@misty/work/git/forgeWords";
import type { ForgePullRequest } from "@/features/agents/projectRepository";
import type { PullRequestBlockerThread } from "@misty/work/git/prBlockers";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { ForgeLabelBadge, ForgeUserAvatar } from "./ForgeVisuals";
import {
  PullRequestActivitySection,
  PullRequestDescriptionSection,
} from "./PullRequestActivitySection";
import { PullRequestBlockers } from "./PullRequestBlockers";
import type { ReviewType } from "./PullRequestForms";
import { useReviewDraftController } from "./ReviewDraftButtons";
import {
  formatPullRequestCommentDraft,
  formatPullRequestDescriptionDraft,
} from "./reviewDraftPrompts";
import { usePullRequestNumber } from "./pullRequestOverviewHelpers";

interface Controls {
  stack?: PullRequestStackPanelProps;
  activePr: ForgePullRequest;
  actionBusy: boolean;
  checkoutBranch(): void;
  onStartWorkspace?(): void;
  setReviewDialog(action: ReviewType): void;
  setPendingAction(action: PullRequestAction): void;
  load(): void;
}

function PullRequestControls(
  props: Controls & { numberItem: ActionBarItem; checksItem?: ActionBarItem },
) {
  const { stack, numberItem, checksItem, activePr, actionBusy, checkoutBranch, onStartWorkspace } =
    props;
  const { setReviewDialog, setPendingAction, load } = props;
  const checkoutLabel = `Checkout ${activePr.headRef}`;
  const actions: ActionBarItem[] = [
    {
      id: "checkout",
      icon: GitBranch,
      label: checkoutLabel,
      priority: 2,
      disabled: actionBusy,
      onSelect: checkoutBranch,
      render: () => (
        <IconButton label={checkoutLabel} disabled={actionBusy} onClick={checkoutBranch}>
          <GitBranch />
        </IconButton>
      ),
    },
  ];
  if (onStartWorkspace)
    actions.push({
      id: "workspace",
      priority: 3,
      label: "Start workspace from pull request",
      icon: PanelsTopLeft,
      onSelect: onStartWorkspace,
      render: () => (
        <IconButton label="Start workspace from pull request" onClick={onStartWorkspace}>
          <PanelsTopLeft />
        </IconButton>
      ),
    });
  if (activePr.state.toLowerCase() === "open") {
    const reviewActions = (
      <>
        <MenuItem icon={CheckCircle2} label="Approve" onSelect={() => setReviewDialog("approve")} />
        <MenuItem
          icon={XCircle}
          label="Request changes"
          onSelect={() => setReviewDialog("request-changes")}
        />
        {pullRequestMoves(activePr, !!stack).map((move) => (
          <MenuItem
            key={move}
            label={pullRequestActionTitles[move]}
            onSelect={() => setPendingAction(move)}
          />
        ))}
      </>
    );
    const mergeLabel = `Merge #${activePr.number}`;
    actions.push({
      id: "review",
      label: "Review",
      icon: GitPullRequest,
      priority: 4,
      disabled: actionBusy,
      menu: reviewActions,
      render: (mode) => (
        <DropdownMenu>
          <MenuTrigger
            variant="secondary"
            label="Review"
            disabled={actionBusy}
            icon={mode === "icon" ? GitPullRequest : undefined}
            iconOnly={mode === "icon"}
          />
          <DropdownMenuContent align="end">{reviewActions}</DropdownMenuContent>
        </DropdownMenu>
      ),
    });
    if (!stack)
      actions.push({
        id: "merge",
        icon: GitMerge,
        label: mergeLabel,
        priority: 3,
        disabled: actionBusy || activePr.isDraft,
        onSelect: () => setPendingAction("merge"),
        render: () => (
          <IconButton
            label={mergeLabel}
            variant="primary"
            disabled={actionBusy || activePr.isDraft}
            onClick={() => setPendingAction("merge")}
          >
            <GitMerge />
          </IconButton>
        ),
      });
  } else if (pullRequestMoves(activePr).includes("reopen")) {
    actions.push({
      id: "reopen",
      icon: Undo2,
      label: "Reopen",
      priority: 3,
      disabled: actionBusy,
      onSelect: () => setPendingAction("reopen"),
    });
  }
  if (activePr.url) {
    const copy = async () => {
      try {
        await navigator.clipboard.writeText(activePr.url);
        notify({ message: "Copied pull request link." });
      } catch {
        notify({ message: "Couldn't copy the pull request link.", tone: "error" });
      }
    };
    actions.push({
      id: "copy",
      label: "Copy pull request link",
      icon: Link2,
      priority: 0,
      onSelect: copy,
      render: () => (
        <IconButton label="Copy pull request link" onClick={copy}>
          <Link2 />
        </IconButton>
      ),
    });
  }
  if (checksItem) actions.push(checksItem);
  actions.push(numberItem);
  actions.push({
    id: "refresh",
    label: "Refresh pull request",
    icon: RefreshCw,
    priority: 1,
    onSelect: load,
    render: () => (
      <IconButton label="Refresh pull request" onClick={load}>
        <RefreshCw />
      </IconButton>
    ),
  });
  return <ActionBar width="content" label="Pull request actions" items={actions} />;
}

type OverviewProps = Controls & {
  repoLabel: string;
  checkout?: string;
  spaceId?: string;
  blockerThreads?: readonly PullRequestBlockerThread[];
  discussions?: ReactNode;
  reviewers?: ReviewerSource;
  fields?: ItemFieldSource;
  onReviewersActive(active: boolean): void;
  checksAction?: ReactNode;
  checkLogs?: CheckLogLookup;
  forge: ForgeKind;
  loading: boolean;
  commentText: string;
  setCommentText(value: string): void;
  commenting: boolean;
  submitComment(): void;
  descOpen: boolean;
  setDescOpen(value: boolean): void;
  activityOpen: boolean;
  setActivityOpen(value: boolean): void;
};

export function PullRequestOverview(props: OverviewProps) {
  const { repoLabel, checkout, spaceId, blockerThreads, discussions, reviewers, fields } = props;
  const { onReviewersActive, checksAction, checkLogs, forge, loading, activePr, load } = props;
  const { commentText, setCommentText, commenting, submitComment } = props;
  const { descOpen, setDescOpen, activityOpen, setActivityOpen } = props;
  const controls: Controls = {
    stack: props.stack,
    activePr,
    actionBusy: props.actionBusy,
    checkoutBranch: props.checkoutBranch,
    onStartWorkspace: props.onStartWorkspace,
    setReviewDialog: props.setReviewDialog,
    setPendingAction: props.setPendingAction,
    load,
  };
  const review = reviewBadge(activePr.reviewDecision);
  const reviewDraft = useReviewDraftController({
    spaceId,
    checkout,
    repoLabel,
    branch: activePr.headRef,
    onActive: onReviewersActive,
  });
  const { root, numberItem, checksItem, revealChecks } = usePullRequestNumber(
    activePr.number,
    loading,
    !!activePr.checks?.length,
  );
  const reviewerButton = useRef<HTMLButtonElement>(null);
  const returnToReviewers = useRef<string | null>(null);
  // Refresh removes the reviewer controls until the exact same PR and
  // provider are verified again. Never reclaim focus after the user moved.
  useLayoutEffect(() => {
    if (loading || !returnToReviewers.current) return;
    const key = returnToReviewers.current;
    returnToReviewers.current = null;
    if (reviewers?.key === key && reviewers.current() && document.activeElement === document.body)
      reviewerButton.current?.focus();
  }, [loading, reviewers]);
  return (
    <div ref={root} className="flex min-h-0 flex-1 flex-col overflow-hidden">
      <div className="misty-scrollbar-stable @container flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-4 py-4">
        <div className="flex min-w-0 shrink-0 flex-col gap-2 @md:flex-row @md:items-center @md:justify-between">
          <Pressable
            disabled={!activePr.url}
            onClick={() => void openExternalLink(activePr.url)}
            className="inline-flex min-w-0 items-center gap-1.5 hover:underline"
          >
            {repoLabel && (
              <Text size="meta" tone="muted" full>
                {repoLabel}
              </Text>
            )}
            <Badge tone={prStateTone(activePr)}>
              {`#${activePr.number}`}
              {activePr.url && <ExternalLink aria-hidden />}
            </Badge>
          </Pressable>
          <PullRequestControls {...controls} numberItem={numberItem} checksItem={checksItem} />
        </div>
        <div className="flex min-w-0 shrink-0 flex-col gap-2">
          <Text size="title" weight="semibold" tone="bright" wrap>
            {activePr.title}
          </Text>
          <div className="flex min-w-0 items-center gap-2">
            <ForgeUserAvatar login={activePr.author} forge={forge} size="xs" />
            <Text size="meta" weight="medium" tone="bright" full>
              {activePr.author || "unknown"}
            </Text>
            {activePr.createdAt && (
              <Text size="meta" tone="muted">{`opened ${relativeTime(activePr.createdAt)}`}</Text>
            )}
          </div>
          <div className="flex min-w-0 items-center gap-2">
            <Badge tone="blue" className="min-w-0 shrink">
              <Text full>{`${activePr.headRef} → ${activePr.baseRef}`}</Text>
            </Badge>
            {!!(activePr.additions || activePr.deletions) && (
              <>
                <Text size="meta" tone="added" className="shrink-0 tabular-nums">
                  +{activePr.additions ?? 0}
                </Text>
                <Text size="meta" tone="removed" className="shrink-0 tabular-nums">
                  -{activePr.deletions ?? 0}
                </Text>
              </>
            )}
          </div>
        </div>
        {controls.stack && <PullRequestStackPanel {...controls.stack} />}
        <div className="grid min-w-0 shrink-0 gap-2 @sm:grid-cols-[auto_minmax(0,1fr)] @sm:gap-x-6">
          <Text size="meta" tone="muted">
            Status
          </Text>
          <div className="flex flex-wrap gap-1.5">
            <Badge
              tone={prStateTone(activePr)}
              variant={activePr.isDraft ? "secondary" : "default"}
            >
              {prStateLabel(activePr)}
            </Badge>
            {review ? <Badge tone={review.tone}>{review.label}</Badge> : null}
          </div>
          {reviewers && (
            <PullRequestReviewers
              key={reviewers.key}
              source={reviewers}
              onActive={onReviewersActive}
              triggerRef={reviewerButton}
              onRefresh={() => {
                returnToReviewers.current = reviewers.key;
                void load();
              }}
            />
          )}
          {!!activePr.labels?.length && (
            <>
              <Text size="meta" tone="muted">
                Labels
              </Text>
              <div className="flex flex-wrap gap-1.5">
                {activePr.labels.map((label) => (
                  <ForgeLabelBadge
                    key={label}
                    name={label}
                    color={activePr.labelColors?.[label]}
                    className="max-w-full"
                  />
                ))}
              </div>
            </>
          )}
        </div>

        {fields && (
          <GitHubItemFields
            key={fields.key}
            source={fields}
            onActive={onReviewersActive}
            onRefresh={load}
          />
        )}
        <PullRequestBlockers
          key={JSON.stringify([
            activePr.number,
            activePr.headSha ?? activePr.ciHeadSha ?? "",
            activePr.url,
          ])}
          pr={activePr}
          repoLabel={repoLabel}
          checkout={checkout}
          spaceId={spaceId}
          threads={blockerThreads}
          disabled={loading || controls.actionBusy}
          onActive={onReviewersActive}
        />
        <PullRequestDescriptionSection
          number={activePr.number}
          body={activePr.body}
          open={descOpen}
          onOpenChange={setDescOpen}
          canDraft={reviewDraft.canDraft}
          disabled={loading || controls.actionBusy}
          onQuote={() =>
            reviewDraft.start({
              mode: "quote",
              title: `Quote description of #${activePr.number}`,
              prompt: formatPullRequestDescriptionDraft(activePr, "quote"),
            })
          }
          onSend={() =>
            reviewDraft.start({
              mode: "send",
              title: `Send #${activePr.number} description to agent`,
              prompt: formatPullRequestDescriptionDraft(activePr, "send"),
            })
          }
        />

        <PullRequestChecks
          key={activePr.number}
          revealRef={revealChecks}
          checks={activePr.checks ?? []}
          draftAction={checksAction}
          inspection={checkLogs}
          onRefresh={() => void load()}
          refreshing={loading}
          onOpen={(url) => void openExternalLink(url)}
        />

        {discussions}
        <PullRequestActivitySection
          comments={activePr.reviewComments ?? []}
          forge={forge}
          open={activityOpen}
          onOpenChange={setActivityOpen}
          canDraft={reviewDraft.canDraft}
          disabled={loading || controls.actionBusy}
          onQuoteComment={(comment) =>
            reviewDraft.start({
              mode: "quote",
              title: `Quote comment by ${comment.author} on #${activePr.number}`,
              prompt: formatPullRequestCommentDraft(activePr, comment, "quote"),
            })
          }
          onSendComment={(comment) =>
            reviewDraft.start({
              mode: "send",
              title: `Send comment by ${comment.author} on #${activePr.number} to agent`,
              prompt: formatPullRequestCommentDraft(activePr, comment, "send"),
            })
          }
        />
      </div>
      {reviewDraft.dialog}

      <div className="shrink-0 p-4 pt-2">
        <Surface tone="card" edge="field" radius="xl" className="flex flex-col gap-2 p-2.5">
          <Textarea
            rows={2}
            aria-label="Leave a comment"
            placeholder="Leave a comment"
            className="resize-none border-0 bg-transparent p-1"
            value={commentText}
            disabled={commenting}
            onChange={(event) => setCommentText(event.target.value)}
            onKeyDown={(event) => {
              if (
                !event.nativeEvent.isComposing &&
                event.key === "Enter" &&
                (event.metaKey || event.ctrlKey)
              ) {
                event.preventDefault();
                void submitComment();
              }
            }}
          />
          <div className="flex items-center justify-end">
            <IconButton
              label="Post comment"
              variant={commentText.trim() ? "primary" : "secondary"}
              disabled={commenting || !commentText.trim()}
              onClick={() => void submitComment()}
            >
              <ArrowUp />
            </IconButton>
          </div>
        </Surface>
      </div>
    </div>
  );
}
