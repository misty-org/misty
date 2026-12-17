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
  SectionHeading,
  Surface,
  Text,
  Textarea,
  notify,
  type ActionBarItem,
  type ForgeKind,
  type PullRequestAction,
} from "@misty/ui";
import type { ForgePullRequest } from "@/features/agents/project_repository";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { ForgeLabelBadge, ForgeMarkdown, ForgeUserAvatar, relativeTime } from "./ForgeVisuals";
import type { ReviewType } from "./PullRequestForms";

import { reviewBadge, prStateTone, usePullRequestNumber } from "./pull_request_overview";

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

function PullRequestControls({
  stack,
  numberItem,
  checksItem,
  activePr,
  actionBusy,
  checkoutBranch,
  onStartWorkspace,
  setReviewDialog,
  setPendingAction,
  load,
}: Controls & { numberItem: ActionBarItem; checksItem?: ActionBarItem }) {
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
        {activePr.headSha && (
          <>
            <MenuItem
              label={activePr.isDraft ? "Mark ready for review" : "Convert to draft"}
              onSelect={() => setPendingAction(activePr.isDraft ? "ready" : "draft")}
            />
            {activePr.autoMerge && !stack && (
              <MenuItem
                label="Disable auto-merge"
                onSelect={() => setPendingAction("disable-auto")}
              />
            )}
            <MenuItem label="Close pull request" onSelect={() => setPendingAction("close")} />
          </>
        )}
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
  } else if (activePr.headSha && activePr.state.toLowerCase() === "closed") {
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

export function PullRequestOverview({
  repoLabel,
  discussions,
  reviewers,
  fields,
  onReviewersActive,
  checksAction,
  checkLogs,
  forge,
  loading,
  commentText,
  setCommentText,
  commenting,
  submitComment,
  descOpen,
  setDescOpen,
  activityOpen,
  setActivityOpen,
  ...controls
}: Controls & {
  repoLabel: string;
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
}) {
  const { activePr, load } = controls;
  const review = reviewBadge(activePr.reviewDecision);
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
              {activePr.isDraft
                ? "Draft"
                : activePr.state.charAt(0).toUpperCase() + activePr.state.slice(1).toLowerCase()}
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
        <div className="flex shrink-0 flex-col gap-2">
          <SectionHeading
            title="Description"
            kind="label"
            open={descOpen}
            onOpenChange={setDescOpen}
          />
          {descOpen ? (
            activePr.body?.trim() ? (
              <ForgeMarkdown text={activePr.body} />
            ) : (
              <Text size="meta" tone="muted">
                No description provided.
              </Text>
            )
          ) : null}
        </div>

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
        <div className="flex shrink-0 flex-col gap-3">
          <SectionHeading
            title="Activity"
            count={activePr.reviewComments?.length || undefined}
            kind="label"
            open={activityOpen}
            onOpenChange={setActivityOpen}
          />
          {activityOpen ? (
            (activePr.reviewComments?.length ?? 0) > 0 ? (
              <div className="flex shrink-0 flex-col gap-3">
                {activePr.reviewComments!.map((comment) => (
                  <Surface
                    key={comment.id}
                    tone="faint"
                    edge="hairline"
                    radius="xl"
                    className="flex min-w-0 flex-col gap-2 p-3"
                  >
                    <div className="flex min-w-0 flex-col gap-1 @md:flex-row @md:items-center @md:justify-between">
                      <div className="flex min-w-0 items-center gap-2">
                        <ForgeUserAvatar login={comment.author} forge={forge} size="xs" />
                        <Text size="meta" weight="medium" tone="bright">
                          {comment.author}
                        </Text>
                        {comment.createdAt ? (
                          <Text size="caption" tone="muted">
                            {relativeTime(comment.createdAt)}
                          </Text>
                        ) : null}
                      </div>
                      {comment.path ? (
                        <Badge variant="secondary" className="min-w-0 max-w-full shrink">
                          <Text full>
                            {comment.line ? `${comment.path}:${comment.line}` : comment.path}
                          </Text>
                        </Badge>
                      ) : null}
                    </div>
                    <div className="pl-7">
                      <ForgeMarkdown text={comment.body} />
                    </div>
                  </Surface>
                ))}
              </div>
            ) : (
              <Text size="meta" tone="muted">
                No comments or reviews yet.
              </Text>
            )
          ) : null}
        </div>
      </div>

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
