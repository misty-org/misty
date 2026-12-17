// Adapted from Orca's pull-request-detail-context.ts and use-github-work-item-details.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useLayoutEffect, useRef, useState } from "react";
import { notify, type PRLineDraft, type PRLineNote } from "@misty/ui";
import {
  repositoryForgeAPI,
  type ForgePullRequest,
  type GitPatchDiff,
  type ViewedPage,
} from "@/features/agents/project_repository";
import { buildInlineReviewComments, type FocusedThread } from "./inline_review_threads";
import {
  readGitLab,
  readGitLabFiles,
  type GitLabScope,
  type GitLabSnapshot,
} from "./gitlab_inline_review";
import { formatForgeError } from "./ForgeVisuals";

type Target = { number: number; headSha: string; url: string };
type Snapshot = Pick<ViewedPage, "viewer" | "baseSha"> & {
  gitlab?: never;
  files: Map<string, boolean>;
  cursors: Map<string, string | null>;
};

const changed = "The pull request changed. Refresh it before continuing.";

// Keep the page cursor for each path. Before each write the native service
// verifies the exact page against the PR, viewer, base and head.
async function readFiles(
  checkout: string,
  target: Target,
  diff: GitPatchDiff,
  active: () => boolean,
) {
  const cursors = new Map<string, string | null>();
  const files = new Map<string, boolean>();
  const seen = new Set<string | null>();
  let cursor: string | null = null;
  let first: ViewedPage | undefined;
  do {
    if (seen.has(cursor) || seen.size >= 200) throw Error(changed);
    seen.add(cursor);
    const page: ViewedPage = await repositoryForgeAPI.viewedPage(checkout, { ...target, cursor });
    if (!active()) return;
    first ??= page;
    if (first.viewer !== page.viewer || first.baseSha !== page.baseSha) throw Error(changed);
    for (const [path, viewed] of Object.entries(page.files)) {
      if (files.has(path)) throw Error(changed);
      files.set(path, viewed);
      cursors.set(path, cursor);
    }
    cursor = page.next;
  } while (cursor);
  if (files.size !== diff.files.length || diff.files.some((file) => !files.has(file.path)))
    throw Error("GitHub’s file list differs from this diff. Refresh the pull request.");
  return { viewer: first.viewer, baseSha: first.baseSha, files, cursors };
}

export function useFileReview(
  checkout: string,
  pr: ForgePullRequest | undefined,
  diff: GitPatchDiff | null,
  gitlab?: GitLabScope,
) {
  const { number, url } = pr ?? {};
  const headSha = gitlab?.target.headSha ?? pr?.headSha;
  const writable = !!gitlab || pr?.state.toLowerCase() === "open";
  const [snapshot, setSnapshot] = useState<Snapshot | GitLabSnapshot>();
  const [pending, setPending] = useState<string>();
  const [error, setError] = useState<string>();
  const [attempt, setAttempt] = useState(0);
  const generation = useRef<symbol | null>(null);
  const writing = useRef(false);
  const reading = useRef(false);
  const [comments, setComments] = useState<PRLineNote[]>([]);
  const [selection, setSelected] = useState<{ note: PRLineNote; generation: symbol }>();
  const [loadingComments, setLoadingComments] = useState(false);

  useLayoutEffect(() => {
    setSnapshot(undefined);
    setError(undefined);
    setPending(undefined);
    writing.current = false;
    reading.current = false;
    setLoadingComments(false);
    setComments([]);
    setSelected(undefined);
    if (
      !number ||
      !headSha ||
      !/^[a-f\d]{40}$/i.test(headSha) ||
      !url ||
      (!gitlab && !url.startsWith("https://github.com/")) ||
      !diff?.files.length
    )
      return;
    const id = Symbol();
    generation.current = id;
    const active = () => generation.current === id && (!gitlab || gitlab.current());
    const disconnect = gitlab?.onInvalidate(() => {
      generation.current = null;
      setSnapshot(undefined);
      setSelected(undefined);
      setComments([]);
    });
    const operation = gitlab
      ? readGitLabFiles(gitlab, diff, active)
      : readFiles(checkout, { number, url, headSha }, diff, active);
    void operation
      .then((result) => {
        if (active()) setSnapshot(result);
      })
      .catch((cause) => {
        if (active()) setError(formatForgeError(cause, "Couldn't read review progress."));
      });
    return () => {
      disconnect?.();
      generation.current = null;
    };
  }, [checkout, number, headSha, url, diff, attempt, gitlab]);

  async function onViewedChange(path: string, viewed: boolean) {
    const id = generation.current;
    const cursor = snapshot?.cursors.get(path);
    if (
      !id ||
      !url ||
      !number ||
      !headSha ||
      !snapshot ||
      snapshot.gitlab ||
      writing.current ||
      cursor === undefined ||
      snapshot.files.get(path) !== !viewed
    )
      return false;
    writing.current = true;
    setPending(path);
    try {
      await repositoryForgeAPI.setViewed(
        checkout,
        { number, url, headSha, cursor },
        { viewer: snapshot.viewer, baseSha: snapshot.baseSha, path, viewed },
      );
      if (generation.current !== id) return false;
      setError(undefined);
      setSnapshot({ ...snapshot, files: new Map(snapshot.files).set(path, viewed) });
      return true;
    } catch (cause) {
      if (generation.current === id) {
        setError(formatForgeError(cause, "Couldn't update review progress."));
      }
      return false;
    } finally {
      if (generation.current === id) {
        writing.current = false;
        setPending(undefined);
      }
    }
  }

  // Read only when requested. Never attach outdated or orphaned lines to
  // the current diff. Keep page cursors separate from file-view cursors.
  async function loadComments() {
    const id = generation.current;
    if (!id || !url || !number || !headSha || !snapshot || reading.current || writing.current)
      return;
    reading.current = true;
    setLoadingComments(true);
    try {
      const notes: PRLineNote[] = [];
      const threadIds = new Set<string>();
      const seen = new Set<string | null>();
      let cursor: string | null = null;
      do {
        if (seen.has(cursor) || seen.size >= 200) throw Error(changed);
        seen.add(cursor);
        const result: Awaited<ReturnType<typeof repositoryForgeAPI.reviewThreads>> = gitlab
          ? await readGitLab(gitlab, cursor)
          : await repositoryForgeAPI.reviewThreads(checkout, {
              number,
              headSha,
              url,
              cursor,
            });
        if (generation.current !== id) return;
        for (const row of result.threads) {
          if (!row.id || threadIds.has(row.id)) throw Error(changed);
          threadIds.add(row.id);
          if (snapshot.files.has(row.path)) notes.push(...buildInlineReviewComments(row, cursor));
        }
        cursor = result.next;
      } while (cursor);
      setComments(notes);
      if (!notes.length) notify({ message: "No review comments on this revision." });
    } catch (cause) {
      if (generation.current === id)
        notify({
          tone: "error",
          message: formatForgeError(cause, "Couldn't load review comments."),
        });
    } finally {
      if (generation.current === id) {
        reading.current = false;
        setLoadingComments(false);
      }
    }
  }

  async function onComment(draft: PRLineDraft) {
    const id = generation.current;
    const cursor = snapshot?.cursors.get(draft.path);
    if (!id || !url || !number || !headSha || !snapshot || cursor === undefined || !writable)
      throw Error(changed);
    if (writing.current || reading.current)
      throw Error("Wait for the current review action to finish.");
    writing.current = true;
    try {
      const comment = snapshot.gitlab
        ? (await snapshot.post(draft)).id
        : await repositoryForgeAPI.lineComment(
            checkout,
            { number, url, headSha, cursor },
            { ...draft, viewer: snapshot.viewer, baseSha: snapshot.baseSha },
          );
      if (generation.current !== id) return;
      setComments((previous) => [...previous, { ...draft, id: comment, author: "You" }]);
      notify({ message: "Review comment posted to #" + number + "." });
    } catch (cause) {
      throw Error(formatForgeError(cause, "Couldn't post this review comment."));
    } finally {
      if (generation.current === id) writing.current = false;
    }
  }

  async function onCommentBatch(drafts: readonly PRLineDraft[]) {
    const id = generation.current;
    if (!id || !url || !number || !headSha || !snapshot?.gitlab || !writable) throw Error(changed);
    if (writing.current || reading.current)
      throw Error("Wait for the current review action to finish.");
    writing.current = true;
    try {
      const result = await snapshot.postBatch(drafts);
      if (generation.current !== id) return result;
      if (result.posted.length > 0) {
        setComments((previous) => [
          ...previous,
          ...result.posted.map((entry) => ({
            ...entry.draft,
            id: entry.id,
            threadId: entry.threadId,
            author: "You",
          })),
        ]);
        notify({
          message: `Posted ${result.posted.length} review ${
            result.posted.length === 1 ? "comment" : "comments"
          } to !${number}.`,
        });
      }
      if (result.failed.length > 0) {
        setError(result.failed[0]?.error || "Some review comments could not be posted.");
      }
      return result;
    } catch (cause) {
      throw Error(formatForgeError(cause, "Couldn't post the review batch."));
    } finally {
      if (generation.current === id) writing.current = false;
    }
  }

  const mounted = selection?.generation;
  const selected = selection?.note;
  const focus: FocusedThread | undefined =
    selected && snapshot && mounted && number && url && headSha
      ? {
          note: selected,
          onClose: () => setSelected(undefined),
          async verify() {
            const cursor = snapshot.cursors.get(selected.path);
            if (cursor === undefined || generation.current !== mounted) throw Error(changed);
            if (snapshot.gitlab) {
              await snapshot.verify(selected.path);
              if (generation.current !== mounted) throw Error(changed);
              return;
            }
            const page = await repositoryForgeAPI.viewedPage(checkout, {
              number,
              url,
              headSha,
              cursor,
            });
            if (
              generation.current !== mounted ||
              page.viewer !== snapshot.viewer ||
              page.baseSha !== snapshot.baseSha ||
              !Object.hasOwn(page.files, selected.path)
            )
              throw Error(changed);
          },
          onChanged(thread) {
            if (generation.current !== mounted || selected.threadCursor === undefined) return;
            const replacement = buildInlineReviewComments(thread, selected.threadCursor);
            setComments((previous) =>
              previous.flatMap((note) =>
                note.threadId !== thread.id
                  ? [note]
                  : note.threadCursor !== undefined
                    ? replacement
                    : [],
              ),
            );
          },
        }
      : undefined;

  return {
    focus,
    guideSnapshot: snapshot,
    snapshot: snapshot?.gitlab ? undefined : snapshot,
    controls: snapshot
      ? {
          files: snapshot.files,
          pending,
          onViewedChange: snapshot.gitlab ? undefined : onViewedChange,
          provider: snapshot.gitlab ? ("GitLab" as const) : ("GitHub" as const),
          label: gitlab
            ? gitlab.target.remote.slice("https://gitlab.com/".length) + " !" + number
            : (url?.slice("https://github.com/".length).replace(/\/pull\/(\d+)$/, " #$1") ?? ""),
          comments,
          loadingComments,
          onLoadComments: loadComments,
          onOpenThread(note: PRLineNote) {
            if (
              generation.current &&
              note.threadId &&
              note.threadCursor !== undefined &&
              comments.includes(note) &&
              !writing.current &&
              !reading.current
            )
              setSelected({ note, generation: generation.current });
          },
          onComment: writable ? onComment : undefined,
          onCommentBatch: writable && snapshot.gitlab ? onCommentBatch : undefined,
        }
      : undefined,
    error,
    refresh: () => {
      if (!writing.current) setAttempt((count) => count + 1);
    },
  };
}
