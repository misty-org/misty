// Pull request reviews as this phone has them open: the diff, which files were looked at, and what is written on lines.
// All of it is asked of the computer that has the project, with the sign-in it has there.
import {
  readLineNotes,
  readViewedFiles,
  reviewChanged,
  sameDiff,
  verifyViewedFiles,
  type ReviewSnapshot,
} from "@misty/core/git/fileReview";
import { itemRemote } from "@misty/core/git/forgeItems";
import { formatForgeError } from "@misty/core/git/forgeWords";
import {
  pageNumber,
  readGitLabReview,
  readGitLabThreads,
  type GitLabReviewScope,
  type GitLabSnapshot,
} from "@misty/core/git/gitlabReview";
import { matchingThread, withThread } from "@misty/core/git/inlineThreads";
import { keepPrivateNote, notesStale, privateNotesPrompt } from "@misty/core/git/privateNotes";
import type { GitPatchDiff } from "@misty/core/git/repositoryTypes";
import {
  reviewForge,
  type PullRequestTarget,
  type ReviewForge,
} from "@misty/core/git/reviewForge";
import { forgeArgs } from "@misty/core/project/remoteForgeCommands";
import type {
  GuideStop,
  PRLineDraft,
  PRLineNote,
  ReviewThreadAction,
} from "@misty-ui/shared/review";
import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { projectAt, useWorkspaceFolder, workspacesAt } from "@/features/build/workspaces/projects";
import { workspaceChanged } from "@/state/asked";
import { newId } from "@/state/turnEvents";
import { providerOf } from "./forgeItem";

/** A pull request at the revision that was looked at. */
export type ReviewedPull = { number: number; url: string; headSha: string; open: boolean };
/** Where a review is: its project's address, and the pull request there. */
export type ReviewPlace = { folder: string; pull: ReviewedPull };

export type Review = {
  reading: boolean;
  diff?: GitPatchDiff;
  diffProblem?: string;
  /** Which files were looked at. Without it nothing can be written on lines. */
  snapshot?: ReviewSnapshot | GitLabSnapshot;
  problem?: string;
  /** What is written on lines there. */
  notes?: PRLineNote[];
  notesProblem?: string;
  /** Notes that stay on this phone while Misty is open, and are never posted. */
  kept: PRLineNote[];
  /** Comments on a merge request that go out together. */
  batch: boolean;
  staged: PRLineDraft[];
  /** The stops an agent wrote for the guided review. */
  guide?: GuideStop[];
};

const fresh: Review = { reading: false, kept: [], batch: false, staged: [] };
const useReviews = create<Record<string, Review>>(() => ({}));
const latest = new Map<string, symbol>();
const readingNotes = new Set<string>();

const keyOf = ({ folder, pull }: ReviewPlace) => JSON.stringify([folder, pull.url, pull.headSha]);
const reviewAt = (place: ReviewPlace) => useReviews.getState()[keyOf(place)] ?? fresh;
const put = (place: ReviewPlace, change: Partial<Review>) => {
  const key = keyOf(place);
  useReviews.setState((state) => ({ [key]: { ...(state[key] ?? fresh), ...change } }));
};

const forges = new Map<string, ReviewForge>();
/** The pull requests of a project, on the computer that has it. */
export function forgeAt(folder: string): ReviewForge {
  let forge = forges.get(folder);
  if (!forge) {
    const run = <Answer>(command: string, args: Record<string, unknown>) =>
      projectAt(folder).forge(command, forgeArgs(args)) as Promise<Answer>;
    forges.set(folder, (forge = reviewForge(run)));
  }
  return forge;
}

/** A pull request with its repository. The computer puts in its own folder and account. */
export function targetOf({
  number,
  url,
  headSha,
}: Pick<ReviewedPull, "number" | "url" | "headSha">): PullRequestTarget {
  const remote = itemRemote(url, number);
  if (!remote) throw new Error("Refresh this pull request first.");
  return { folder: "", account: "", remote, number, url, headSha };
}

const at = ({ pull: { number, url, headSha } }: ReviewPlace) => ({ number, url, headSha });
const onGitLab = ({ pull }: ReviewPlace) => providerOf(pull) === "GitLab";

/** Whether what was read is still the review that is open. */
function owned(place: ReviewPlace) {
  const key = keyOf(place);
  const mine = latest.get(key);
  const active = () => mine !== undefined && latest.get(key) === mine;
  return {
    active,
    verify: () => {
      if (!active()) throw new Error(notesStale);
    },
  };
}
const scopeOf = (place: ReviewPlace): GitLabReviewScope => ({
  target: targetOf(place.pull),
  verify: owned(place).verify,
});

/** Reads a review from its start. What was kept on the phone stays while it is the same review. */
export async function readReview(place: ReviewPlace) {
  latest.set(keyOf(place), Symbol());
  const { active } = owned(place);
  const forge = forgeAt(place.folder);
  put(place, {
    reading: true,
    diffProblem: undefined,
    problem: undefined,
    notesProblem: undefined,
  });
  let diff: GitPatchDiff;
  try {
    diff = await forge.pullRequestDiff("", place.pull.number);
  } catch (error) {
    if (active())
      put(place, {
        reading: false,
        diffProblem: formatForgeError(error, "Couldn’t load the diff."),
      });
    return;
  }
  if (!active()) return;
  const shown = reviewAt(place).diff;
  // A guide quotes lines of the diff, so it goes when they change.
  put(place, { diff, ...(shown && !sameDiff(diff, shown) && { guide: undefined }) });
  try {
    const gitlab = onGitLab(place);
    // A merge request that is over takes no comments, so there is nothing to check.
    const can =
      diff.files.length > 0 &&
      /^[a-f\d]{40}$/i.test(place.pull.headSha) &&
      (gitlab ? place.pull.open : providerOf(place.pull) === "GitHub");
    const snapshot = !can
      ? undefined
      : gitlab
        ? await readGitLabReview(forge, scopeOf(place), diff, active)
        : await readViewedFiles(forge, "", at(place), diff, active);
    if (!active()) return;
    const before = reviewAt(place).snapshot;
    const same =
      !before ||
      before.gitlab ||
      (snapshot &&
        !snapshot.gitlab &&
        before.viewer === snapshot.viewer &&
        before.baseSha === snapshot.baseSha);
    put(place, { snapshot, notes: undefined, ...(same ? {} : { kept: [] }) });
  } catch (error) {
    if (active())
      put(place, { problem: formatForgeError(error, "Couldn’t read review progress.") });
  } finally {
    if (active()) put(place, { reading: false });
  }
}

const readThreads = (place: ReviewPlace, cursor: string | null) =>
  onGitLab(place)
    ? readGitLabThreads(forgeAt(place.folder), scopeOf(place), cursor)
    : forgeAt(place.folder).reviewThreads("", { ...at(place), cursor });

/** Reads what is written on lines. */
export async function readNotes(place: ReviewPlace) {
  const key = keyOf(place);
  const { snapshot } = reviewAt(place);
  if (!snapshot || readingNotes.has(key)) return;
  readingNotes.add(key);
  const { active } = owned(place);
  put(place, { notesProblem: undefined });
  try {
    const notes = await readLineNotes(
      (cursor) => readThreads(place, cursor),
      snapshot.files,
      active,
    );
    if (notes) put(place, { notes });
  } catch (error) {
    if (active())
      put(place, { notesProblem: formatForgeError(error, "Couldn’t load review comments.") });
  } finally {
    readingNotes.delete(key);
  }
}

/** The discussions on the pull request's page show the same comments. */
const tell = (place: ReviewPlace) => {
  for (const workspace of workspacesAt(place.folder)) workspaceChanged(workspace);
};

/** A thread changed on another page, so what is on the lines is read again. */
export const notesChanged = (url: string) =>
  useReviews.setState((state) =>
    Object.fromEntries(
      Object.entries(state).flatMap(([key, review]): [string, Review][] =>
        (JSON.parse(key) as string[])[1] === url
          ? [[key, { ...review, notes: undefined, notesProblem: undefined }]]
          : [],
      ),
    ),
  );

export async function setViewed(place: ReviewPlace, path: string, viewed: boolean) {
  const { snapshot } = reviewAt(place);
  const cursor = snapshot?.cursors.get(path);
  if (!snapshot || snapshot.gitlab || cursor === undefined) throw new Error(reviewChanged);
  const { active } = owned(place);
  await forgeAt(place.folder).setViewed(
    "",
    { ...at(place), cursor },
    { viewer: snapshot.viewer, baseSha: snapshot.baseSha, path, viewed },
  );
  const now = reviewAt(place).snapshot;
  if (active() && now && !now.gitlab)
    put(place, { snapshot: { ...now, files: new Map(now.files).set(path, viewed) } });
}

/** Posts a comment on lines, or holds it for the batch. */
export async function postNote(place: ReviewPlace, draft: PRLineDraft) {
  const { snapshot, batch, staged } = reviewAt(place);
  const cursor = snapshot?.cursors.get(draft.path);
  if (!snapshot || cursor === undefined || !place.pull.open) throw new Error(reviewChanged);
  if (snapshot.gitlab && batch) return put(place, { staged: [...staged, draft] });
  const { active } = owned(place);
  const id = snapshot.gitlab
    ? (await snapshot.post(draft)).id
    : await forgeAt(place.folder).lineComment(
        "",
        { ...at(place), cursor },
        { ...draft, viewer: snapshot.viewer, baseSha: snapshot.baseSha },
      );
  const { notes } = reviewAt(place);
  if (active() && notes) put(place, { notes: [...notes, { ...draft, id, author: "You" }] });
  tell(place);
}

export const setBatch = (place: ReviewPlace, batch: boolean) => put(place, { batch });
export const unstage = (place: ReviewPlace, drafts: readonly PRLineDraft[]) =>
  put(place, { staged: reviewAt(place).staged.filter((draft) => !drafts.includes(draft)) });

/** Posts the batch. The ones that were refused stay in it. */
export async function postBatch(place: ReviewPlace) {
  const { snapshot, staged } = reviewAt(place);
  if (!snapshot?.gitlab || !place.pull.open) throw new Error(reviewChanged);
  const { active } = owned(place);
  const { posted, failed } = await snapshot.postBatch(staged);
  if (active()) {
    const { notes, staged: now } = reviewAt(place);
    put(place, {
      staged: now.filter((draft) => !posted.some((done) => done.draft === draft)),
      ...(notes && {
        notes: [
          ...notes,
          ...posted.map(({ draft, id, threadId }) => ({ ...draft, id, threadId, author: "You" })),
        ],
      }),
    });
  }
  tell(place);
  if (failed[0]) throw new Error(failed[0].error);
}

/** Answers, resolves or reopens a thread, once it is still the one that is shown on these lines. */
export async function changeThread(
  place: ReviewPlace,
  note: PRLineNote,
  action: ReviewThreadAction,
) {
  const { snapshot } = reviewAt(place);
  const { threadId, threadCursor: cursor } = note;
  if (!snapshot || !threadId || cursor === undefined) throw new Error(reviewChanged);
  const { active, verify } = owned(place);
  const forge = forgeAt(place.folder);
  if (snapshot.gitlab) await snapshot.verify(note.path);
  else await verifyViewedFiles(forge, "", at(place), snapshot, [note.path], reviewChanged, verify);
  const read = async () => matchingThread((await readThreads(place, cursor)).threads, note);
  const thread = await read();
  if (thread.resolved !== Boolean(note.resolved))
    throw new Error("The thread status changed. Refresh it before continuing.");
  if (snapshot.gitlab) {
    const { revision } = thread as typeof thread & { revision?: string };
    if (!revision) throw new Error("Refresh the GitLab discussion.");
    await forge.gitlabDiscussionAction(targetOf(place.pull), pageNumber(cursor), {
      id: threadId,
      revision,
      action,
    });
  } else await forge.reviewThreadAction("", { ...at(place), cursor }, threadId, action);
  tell(place);
  // It is done. When it can't be read again, everything on the lines is.
  const after = await read().catch(() => undefined);
  if (active())
    put(place, { notes: after && withThread(reviewAt(place).notes ?? [], after, cursor) });
}

export function keepNote(place: ReviewPlace, draft: PRLineDraft) {
  const { snapshot, kept } = reviewAt(place);
  if (!snapshot || snapshot.gitlab) throw new Error(notesStale);
  put(place, { kept: keepPrivateNote(kept, draft, newId(), snapshot.files) });
}
export const dropNotes = (place: ReviewPlace, rows: readonly PRLineNote[]) =>
  put(place, { kept: reviewAt(place).kept.filter((note) => !rows.includes(note)) });

/** What an agent is asked about private notes. */
export function notesPrompt(place: ReviewPlace, rows: readonly PRLineNote[]) {
  const { snapshot } = reviewAt(place);
  if (!snapshot || snapshot.gitlab || !rows.length) throw new Error(notesStale);
  return privateNotesPrompt({ ...at(place), baseSha: snapshot.baseSha }, rows);
}

/** Checks that the files of the notes are still the ones they were written on. */
export async function verifyNotes(place: ReviewPlace, rows: readonly PRLineNote[]) {
  const { snapshot } = reviewAt(place);
  if (!snapshot || snapshot.gitlab) throw new Error(notesStale);
  await verifyViewedFiles(
    forgeAt(place.folder),
    "",
    at(place),
    snapshot,
    rows.map((note) => note.path),
    notesStale,
    owned(place).verify,
  );
}

export const setGuide = (place: ReviewPlace, guide: GuideStop[]) => put(place, { guide });

/** A pull request's review, read once and again when it is asked for. */
export function useReview(workspaceId: string, pull: ReviewedPull | undefined) {
  const { folder, problem, reload } = useWorkspaceFolder(workspaceId);
  const { number, url, headSha, open } = pull ?? {};
  const place = useMemo(
    (): ReviewPlace | undefined =>
      folder && number && url && headSha
        ? { folder, pull: { number, url, headSha, open: Boolean(open) } }
        : undefined,
    [folder, headSha, number, open, url],
  );
  const review = useReviews((state) => (place ? state[keyOf(place)] : undefined));
  useEffect(() => {
    if (place && !useReviews.getState()[keyOf(place)]) void readReview(place);
  }, [place]);
  const refresh = async () => {
    if (place) await readReview(place);
    else reload();
  };
  return { place, review, problem: review?.diffProblem ?? (place ? undefined : problem), refresh };
}

export function forgetReviews() {
  latest.clear();
  useReviews.setState({}, true);
}
