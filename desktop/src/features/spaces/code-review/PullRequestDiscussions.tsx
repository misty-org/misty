import { useCallback, useLayoutEffect, useRef, useState } from "react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  PullRequestThreads,
  type PullRequestThread,
  type ReviewThreadAction,
  type ReviewReactionAction,
  type GithubCommentEdit,
} from "@misty/ui";
import { formatForgeError, relativeTime } from "@misty/work/git/forge_words";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { openExternalLink } from "@/shared/platform/open_external_link";
import { ForgeMarkdown } from "./ForgeVisuals";
import { PullRequestThreadDraftBar } from "./PullRequestThreadDraftBar";
import { ReviewDraftButtons, useReviewDraftController } from "./ReviewDraftButtons";
import { formatPullRequestThreadDraft, type ReviewDraftMode } from "./review_draft_prompts";

import { readGitLab, type GitLabScope, pageNumber } from "./gitlab_inline_review";
import { pullRequestScope } from "./pull_request_scope";
import { matchingThread } from "@misty/work/git/inline_threads";
import type { ThreadDrafts, FocusedThread } from "./inline_review_threads";

type Row = PullRequestThread & { cursor: string | null; revision?: string };

export function ProjectDiscussions({
  source,
  drafts,
  spaceId,
  repoLabel,
  branch,
  onActive,
}: {
  source: Parameters<typeof pullRequestScope>;
  drafts: ThreadDrafts;
  spaceId?: string;
  repoLabel?: string;
  branch?: string;
  onActive?(active: boolean): void;
}) {
  const [pr, checkout] = source;
  if (pr.headSha && pr.url.startsWith("https://github.com/"))
    return (
      <PullRequestDiscussions
        checkout={checkout}
        number={pr.number}
        url={pr.url}
        headSha={pr.headSha}
        spaceId={spaceId}
        repoLabel={repoLabel}
        branch={branch ?? pr.headRef}
        onActive={onActive}
        github={pullRequestScope(...source)}
        {...drafts}
      />
    );
  if (
    !pr.url.startsWith("https://gitlab.com/") ||
    !["open", "opened"].includes(pr.state.toLowerCase())
  )
    return null;
  const gitlab = pullRequestScope(...source);
  if (!gitlab?.gitlab) return null;
  return (
    <PullRequestDiscussions
      checkout={checkout}
      number={pr.number}
      url={pr.url}
      headSha={gitlab.target.headSha}
      spaceId={spaceId}
      repoLabel={repoLabel}
      branch={branch ?? pr.headRef}
      onActive={onActive}
      gitlab={gitlab}
      {...drafts}
    />
  );
}

// The parent keys this by checkout, URL and reviewed head. Read only on
// expansion. Do not query every PR as part of a list refresh.
export function PullRequestDiscussions({
  checkout,
  number,
  url,
  headSha,
  spaceId,
  repoLabel,
  branch,
  onActive,
  drafts,
  onDraft,
  current,
  focus,
  gitlab,
  github,
}: ThreadDrafts & {
  checkout: string;
  number: number;
  url: string;
  headSha: string;
  spaceId?: string;
  repoLabel?: string;
  branch?: string;
  onActive?(active: boolean): void;
  focus?: FocusedThread;
  gitlab?: GitLabScope;
  github?: ReturnType<typeof pullRequestScope>;
}) {
  const [open, setOpen] = useState(!!focus);
  const [invalidated, setInvalidated] = useState(false);
  const [posting, setPosting] = useState(false);
  const note = focus?.note;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string>();
  const [threads, setThreads] = useState<Row[]>();
  const [next, setNext] = useState<string | null>(null);
  const request = useRef<symbol | null>(null);
  const target = { number, url, headSha };
  const reviewDraft = useReviewDraftController({
    spaceId,
    checkout,
    repoLabel,
    branch,
    onActive,
  });
  const load = useCallback(
    async (cursor: string | null = note?.threadCursor ?? null) => {
      if (request.current || !current()) return;
      const id = Symbol();
      request.current = id;
      setBusy(true);
      setError(undefined);
      try {
        const page = gitlab
          ? await readGitLab(gitlab, cursor)
          : await repositoryForgeAPI.reviewThreads(checkout, {
              number,
              url,
              headSha,
              cursor,
            });
        if (request.current !== id || !current()) return;
        if (note) {
          setThreads([{ ...matchingThread(page.threads, note), cursor }]);
          return;
        }
        setThreads((prev) => {
          const unique = new Map((cursor ? prev : undefined)?.map((row) => [row.id, row]));
          for (const row of page.threads) unique.set(row.id, { ...row, cursor });
          return Array.from(unique.values());
        });
        setNext(page.next === cursor ? null : page.next);
      } catch (cause) {
        if (request.current === id) {
          if (note) setThreads([]);
          setError(formatForgeError(cause, "Couldn’t load this discussion."));
        }
      } finally {
        if (request.current === id) {
          request.current = null;
          setBusy(false);
        }
      }
    },
    [checkout, current, number, url, headSha, note, gitlab],
  );
  useLayoutEffect(() => {
    if (note) void load();
  }, [note, load]);
  // A GitHub page only needs the extra scoped listener when it actually
  // exposes reactions. Keep closed thread and read-only views passive.
  const watch =
    gitlab ??
    (threads?.some((row) => row.comments.some((comment) => comment.reactions))
      ? github
      : undefined);
  useLayoutEffect(() => {
    return watch?.onInvalidate(() => {
      request.current = null;
      setInvalidated(true);
    });
  }, [watch]);
  useLayoutEffect(() => {
    return () => {
      request.current = null;
    };
  }, []);
  async function act(
    threadId: string,
    action: ReviewThreadAction | ReviewReactionAction | GithubCommentEdit,
  ) {
    const thread = threads?.find((t) => t.id === threadId);
    if (!thread || request.current || !current()) return false;
    setPosting(true);
    const id = Symbol();
    request.current = id;
    setBusy(true);
    setError(undefined);
    let posted = false;
    let latest: PullRequestThread = thread;
    try {
      if (focus) {
        // File-review actions must still match the viewer, base, head and
        // original thread line. Never fall back to a top-level conversation.
        await focus.verify();
        if (request.current !== id || !current()) return false;
        const page = gitlab
          ? await readGitLab(gitlab, thread.cursor)
          : await repositoryForgeAPI.reviewThreads(checkout, {
              ...target,
              cursor: thread.cursor,
            });
        if (request.current !== id || !current()) return false;
        latest = matchingThread(page.threads, focus.note);
        if (
          (gitlab && (latest as Row).revision !== thread.revision) ||
          latest.resolved !== thread.resolved
        )
          throw Error("The thread status changed. Refresh it before continuing.");
      }
      if (action.kind === "edit") {
        if (!github || github.gitlab || gitlab) throw Error("Reopen the GitHub review.");
        github.verify();
        const entries = latest.comments.filter((c) => c.id === action.commentId);
        const meta = entries[0]?.reactions;
        if (entries.length !== 1 || !meta?.canUpdate || meta.revision !== action.revision)
          throw Error("The comment changed. Refresh the review.");
        const { commentId, revision, body } = action;
        await repositoryForgeAPI.editReviewComment(github.target, thread.cursor, threadId, {
          commentId,
          revision,
          body,
        });
        github.verify();
        posted = true;
      } else if (action.kind === "reaction") {
        if (!github || github.gitlab || gitlab) throw Error("Reopen the GitHub review.");
        github.verify();
        const entries = latest.comments.filter((c) => c.id === action.commentId);
        const meta = entries[0]?.reactions;
        if (
          entries.length !== 1 ||
          !meta ||
          meta.revision !== action.revision ||
          Boolean(meta.items.find((item) => item.content === action.content)?.viewerHasReacted) ===
            action.reacted
        )
          throw Error("The comment or reaction changed. Refresh the review.");
        const { commentId, revision, content, reacted } = action;
        await repositoryForgeAPI.reviewReaction(github.target, thread.cursor, threadId, {
          commentId,
          revision,
          content,
          reacted,
        });
        github.verify();
        posted = true;
      } else if (gitlab) {
        gitlab.verify();
        if (!thread.revision) throw Error("Refresh the GitLab discussion.");
        await repositoryForgeAPI.gitlabDiscussionAction(gitlab.target, pageNumber(thread.cursor), {
          id: threadId,
          revision: thread.revision,
          action,
        });
        gitlab.verify();
        posted = true;
      } else
        await repositoryForgeAPI.reviewThreadAction(
          checkout,
          { ...target, cursor: thread.cursor },
          threadId,
          action,
        );
      if (action.kind === "reply") {
        posted = true;
        onDraft(threadId, "", drafts[threadId]);
      }
      if (request.current !== id || !current()) return true;
      if (
        action.kind === "reply" ||
        gitlab ||
        action.kind === "reaction" ||
        action.kind === "edit"
      ) {
        const page = gitlab
          ? await readGitLab(gitlab, thread.cursor)
          : await repositoryForgeAPI.reviewThreads(checkout, {
              ...target,
              cursor: thread.cursor,
            });
        if (request.current !== id || !current()) return true;
        const refreshed = focus
          ? matchingThread(page.threads, focus.note)
          : page.threads.find((row) => row.id === threadId);
        if (!refreshed) throw Error("Refresh to see the latest comments.");
        focus?.onChanged(refreshed);
        setThreads((prev) =>
          prev?.map((row) => (row.id === threadId ? { ...refreshed, cursor: row.cursor } : row)),
        );
      } else {
        const updated = { ...latest, resolved: action.kind === "resolve" };
        focus?.onChanged(updated);
        setThreads((prev) =>
          prev?.map((row) => (row.id === threadId ? { ...updated, cursor: row.cursor } : row)),
        );
      }
      return true;
    } catch (cause) {
      if (request.current === id) {
        setError(
          posted
            ? action.kind === "reply"
              ? "Reply posted. Refresh to see the latest comments."
              : "Thread updated. Refresh to see the latest comments."
            : formatForgeError(cause, "Couldn’t update this discussion."),
        );
      }
      return posted;
    } finally {
      if (request.current === id) {
        request.current = null;
        setBusy(false);
        setPosting(false);
      }
    }
  }
  if (invalidated || !current()) return null;

  const checkDraftOwner = () => {
    if (invalidated || !current()) throw Error("Reopen this review before continuing.");
    github?.verify();
    gitlab?.verify();
  };

  const startSingleThreadDraft = (thread: PullRequestThread, mode: ReviewDraftMode) => {
    const label = thread.path
      ? `${thread.path}${thread.line ? `:${thread.line}` : ""}`
      : `#${number}`;
    reviewDraft.start({
      mode,
      title:
        mode === "quote"
          ? `Quote review thread on ${label}`
          : `Send review thread on ${label} to agent`,
      prompt: formatPullRequestThreadDraft({ number, headSha }, thread, mode),
      checkOwner: checkDraftOwner,
    });
  };

  const discussion = (
    <PullRequestThreads
      focused={!!focus}
      open={open}
      onOpenChange={(visible) => {
        setOpen(visible);
        if (visible && !threads) void load();
      }}
      threads={threads ?? []}
      busy={busy}
      error={error}
      drafts={drafts}
      onDraft={onDraft}
      onAction={act}
      onEditComment={github && !github.gitlab && !gitlab ? act : undefined}
      onReaction={github && !github.gitlab && !gitlab ? act : undefined}
      onRefresh={() => void load()}
      onMore={next ? () => void load(next) : undefined}
      formatTime={relativeTime}
      renderBody={(text) => <ForgeMarkdown text={text} />}
      onOpenLink={(href) => void openExternalLink(href)}
    />
  );

  if (!focus) {
    return (
      <>
        {discussion}
        {open && reviewDraft.canDraft && threads && threads.length > 0 ? (
          <PullRequestThreadDraftBar
            number={number}
            headSha={headSha}
            threads={threads}
            busy={busy}
            onDraft={(mode, title, prompt) =>
              reviewDraft.start({ mode, title, prompt, checkOwner: checkDraftOwner })
            }
          />
        ) : null}
        {reviewDraft.dialog}
      </>
    );
  }
  const focusedThread = threads?.[0];
  return (
    <>
      <Dialog
        open
        onOpenChange={(visible) => {
          if (!visible && !posting) focus.onClose();
        }}
      >
        <DialogContent aria-describedby={undefined} tone="page">
          <DialogHeader>
            <DialogTitle>Review thread in #{number}</DialogTitle>
          </DialogHeader>
          <DialogBody>{discussion}</DialogBody>
          {reviewDraft.canDraft && focusedThread ? (
            <DialogFooter>
              <ReviewDraftButtons
                itemLabel={
                  focusedThread.path
                    ? `review thread on ${focusedThread.path}`
                    : `review thread in #${number}`
                }
                disabled={busy || posting}
                onQuote={() => startSingleThreadDraft(focusedThread, "quote")}
                onSend={() => startSingleThreadDraft(focusedThread, "send")}
              />
            </DialogFooter>
          ) : null}
        </DialogContent>
      </Dialog>
      {reviewDraft.dialog}
    </>
  );
}
