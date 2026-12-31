import { useLayoutEffect, useRef, useState } from "react";
import type { PRLineDraft, PRLineNote } from "@misty-ui/desktop";
import {
  readAPIAccountId,
  readAPISessionGeneration,
  isAPISessionTransitioning,
} from "@/api/client/session";
import { currentProfile, spaceWindow } from "@/features/app-windows";
import {
  repositoryForgeAPI,
  type GitPatchDiff,
  type ForgePullRequest,
} from "@/features/agents/projectRepository";
import { verifyViewedFiles } from "@misty/work/git/fileReview";
import {
  keepPrivateNote,
  notesStale as stale,
  privateNotesPrompt,
} from "@misty/work/git/privateNotes";
import type { useFileReview } from "./useFileReview";

const empty: readonly PRLineNote[] = [];

// A notebook lives only as long as this checkout's PR surface. Changing PRs
// or returning from Overview can restore notes only at exactly the same ref.
export function reviewGuideKey(pr: ForgePullRequest) {
  return JSON.stringify([pr.number, pr.url, pr.headSha, pr.ciHeadSha]);
}

export function useReviewNotebook(spaceId?: string, guides = false) {
  const [tour, requestTour] = useState<string>();
  const [entries, setEntries] = useState(() => new Map<string, readonly PRLineNote[]>());
  return spaceId ? { spaceId, entries, setEntries, guides, tour, requestTour } : undefined;
}

function ownerKey(spaceId: string) {
  const account = readAPIAccountId();
  if (!account || isAPISessionTransitioning() || spaceWindow().spaceId !== spaceId) return;
  const profile = currentProfile().id;
  if (profile) return JSON.stringify([account, profile, readAPISessionGeneration(), spaceId]);
}

export function usePrivateNotes(
  book: ReturnType<typeof useReviewNotebook>,
  checkout: string,
  pr: ForgePullRequest | undefined,
  snapshot: ReturnType<typeof useFileReview>["snapshot"],
  diff: GitPatchDiff | null,
) {
  const { number, url, headSha } = pr ?? {};
  const owner = book && snapshot && ownerKey(book.spaceId);
  const key = JSON.stringify([
    owner,
    checkout,
    url,
    number,
    headSha,
    snapshot?.baseSha,
    snapshot?.viewer,
  ]);
  const items = book?.entries.get(key) ?? empty;
  const live = useRef<object | null>(null);
  useLayoutEffect(() => {
    live.current = items;
    return () => {
      live.current = null;
    };
  }, [key, items, snapshot, diff]);
  if (
    !book ||
    !owner ||
    !snapshot ||
    !diff ||
    !number ||
    !url ||
    !headSha ||
    !/^[a-f0-9]{40}$/i.test(snapshot.baseSha) ||
    !snapshot.viewer ||
    pr?.state.toLowerCase() !== "open"
  )
    return;

  const checkOwner = () => {
    if (live.current !== items || ownerKey(book.spaceId) !== owner) throw Error(stale);
  };
  const replace = (next: readonly PRLineNote[]) => {
    checkOwner();
    book.setEntries((current) => {
      if ((current.get(key) ?? empty) !== items) return current;
      const updated = new Map(current);
      if (next.length) updated.set(key, next);
      else updated.delete(key);
      return updated;
    });
  };
  const keep = async (draft: PRLineDraft) => {
    checkOwner();
    const full = book.entries.size >= 32 && !items.length;
    const next = keepPrivateNote(items, draft, crypto.randomUUID(), snapshot.files, full);
    replace(next);
  };
  const clear = (rows: readonly PRLineNote[]) =>
    replace(items.filter((item) => !rows.includes(item)));
  const prompt = (rows: readonly PRLineNote[]) => {
    checkOwner();
    if (!rows.length || rows.some((row) => !items.includes(row))) throw Error(stale);
    return privateNotesPrompt({ number, headSha, baseSha: snapshot.baseSha }, rows);
  };
  const verify = async (rows: readonly PRLineNote[]) => {
    const target = { number, url, headSha };
    const paths = rows.map((item) => item.path);
    await verifyViewedFiles(
      repositoryForgeAPI,
      checkout,
      target,
      snapshot,
      paths,
      stale,
      checkOwner,
    ).catch(() => {
      throw Error(stale);
    });
  };
  return {
    key,
    spaceId: book.spaceId,
    checkout,
    branch: pr?.headRef,
    items,
    keep,
    clear,
    prompt,
    verify,
    checkOwner,
  };
}
