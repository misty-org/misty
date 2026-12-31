import { useMemo } from "react";
import { notify, type PRFileReview, type PRLineDraft } from "@misty-ui/desktop";
import {
  keepWorkingComment,
  workingCommentsPrompt,
  type WorkingComment,
} from "@misty/work/git/privateNotes";
import type { GitPatchDiff, WorkingDiffScope } from "@/features/agents/projectRepository";
import { createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
import { patchHint } from "./reviewViewKey";

/** Remembered with the patch it was written on, so it is drawn only on those lines. */
type Kept = WorkingComment & { patch: number };
interface Review {
  /** The patch each file had when it was marked, by scope and path. A changed file is unviewed again. */
  viewed: Record<string, number>;
  comments: Kept[];
}

const MOST_VIEWED = 2000;
const none: Review = { viewed: {}, comments: [] };

const isComment = (value: unknown): value is Kept => {
  const row = value as Partial<Kept> | null;
  return (
    !!row &&
    typeof row === "object" &&
    typeof row.id === "string" &&
    typeof row.path === "string" &&
    typeof row.body === "string" &&
    typeof row.excerpt === "string" &&
    typeof row.left === "boolean" &&
    typeof row.line === "number" &&
    typeof row.patch === "number"
  );
};

const reviews = createDeviceSettingMap<Review>({
  scope: "misty.working-review.v1",
  limit: 60,
  normalize(stored) {
    const { viewed, comments } = (stored ?? {}) as Partial<Review>;
    return {
      viewed: Object.fromEntries(
        Object.entries(viewed ?? {}).filter(([, hint]) => typeof hint === "number"),
      ),
      comments: Array.isArray(comments) ? comments.filter(isComment) : [],
    };
  },
});

/** Viewed marks and comments on the changes of one checkout. They stay on this computer. */
export function useWorkingReview({
  account,
  checkout,
  scope,
  files,
}: {
  account?: string;
  checkout?: string;
  scope: WorkingDiffScope;
  files: GitPatchDiff["files"];
}) {
  const key = account && checkout ? JSON.stringify([account, checkout]) : undefined;
  const { viewed, comments } = reviews.useEntry(key) ?? none;
  const hints = useMemo(
    () => new Map(files.map((file) => [file.path, patchHint(file.patch)])),
    [files],
  );
  const controls = useMemo<PRFileReview | undefined>(() => {
    if (!key) return undefined;
    return {
      label: "your changes",
      postLabel: "Add comment",
      files: new Map([...hints].map(([path, hint]) => [path, viewed[`${scope}:${path}`] === hint])),
      comments: comments
        .filter((note) => hints.get(note.path) === note.patch)
        .map((note) => ({ ...note, author: "You" })),
      async onViewedChange(path, seen) {
        const hint = hints.get(path);
        if (hint === undefined) return false;
        const name = `${scope}:${path}`;
        reviews.set(key, (current = none) => {
          const rest = Object.entries(current.viewed).filter(([other]) => other !== name);
          if (seen) rest.push([name, hint]);
          return { ...current, viewed: Object.fromEntries(rest.slice(-MOST_VIEWED)) };
        });
        return true;
      },
      async onComment(draft: PRLineDraft) {
        const hint = hints.get(draft.path);
        const patch = files.find((file) => file.path === draft.path)?.patch;
        const id = crypto.randomUUID();
        const before = reviews.get(key)?.comments ?? [];
        const added = keepWorkingComment(before, draft, id, patch).at(-1);
        if (!added || hint === undefined) return;
        reviews.set(key, (current = none) => ({
          ...current,
          comments: [...current.comments, { ...added, patch: hint }],
        }));
      },
    };
  }, [comments, files, hints, key, scope, viewed]);

  const remove = (rows: readonly Kept[], said: string) => {
    if (!key || !rows.length) return;
    const ids = new Set(rows.map(({ id }) => id));
    reviews.set(key, (current = none) => ({
      ...current,
      comments: current.comments.filter(({ id }) => !ids.has(id)),
    }));
    notify({
      message: said,
      action: {
        label: "Undo",
        onSelect: () =>
          reviews.set(key, (current = none) => ({
            ...current,
            comments: [...rows, ...current.comments.filter(({ id }) => !ids.has(id))],
          })),
      },
    });
  };
  return {
    controls,
    comments,
    /** Whether the file still has the lines a comment was written on. */
    current: (note: Kept) => hints.get(note.path) === note.patch,
    remove,
    prompt: () => workingCommentsPrompt(comments),
  };
}
