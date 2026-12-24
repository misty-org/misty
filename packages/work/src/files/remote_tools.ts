import type { ArchiveItem } from "./archive_tree";
import type { MediaFacts } from "./media_facts";
import {
  RemoteFilesError,
  askComputer,
  askedInVain,
  asRemoteFilesError,
  splitArguments,
  type RemoteFailure,
  type RemoteFileHead,
  type RemoteTrashed,
} from "./remote_files";
import { ruleFrom, type RenamePreview } from "./rename_names";
import type { RenameRule } from "./rename_steps";

/** A list that may end before all of it, since an answer has a largest size. */
export interface RemoteCut<T> {
  items: T[];
  cut: boolean;
}

export interface DuplicateGroup {
  size: number;
  hash: string;
  paths: string[];
}

export interface CompareRow {
  /** Where it is in both folders, with a slash between names. */
  relative: string;
  state: "same" | "changed" | "only-left" | "only-right";
  folder: boolean;
  leftSize?: number;
  rightSize?: number;
}

export interface SizePart {
  name: string;
  path: string;
  folder: boolean;
  bytes: number;
  items: number;
}

export interface ArchiveLook {
  items: ArchiveItem[];
  /** How many Files won't unpack, since they would land outside the archive's folder. */
  leftOut: number;
  cut: boolean;
}

/** Why an item can't simply go back from the Trash. */
export interface PutBackDoubt {
  id: string;
  name: string;
  folder: string;
  why: "unknown" | "gone" | "taken";
}

export interface FileVersion {
  id: number;
  size: number;
  atMs: number;
  who: string;
}

export type OrganizeBy = "taken" | "modified" | "kind" | "extension";
export type Period = "year" | "month" | "day";
export type MergePolicy = "skip" | "replace" | "keep-both" | "keep-newer";

/** A way to sort a folder out. */
export type Arrangement =
  | { how: "organize"; dir: string; by: OrganizeBy; period: Period }
  | { how: "flatten"; dir: string }
  | { how: "merge"; path: string; into: string; policy: MergePolicy };

export interface PlannedMove {
  from: string;
  to: string;
  name: string;
  replace: boolean;
}

export interface ArrangePlan {
  /** The first of them. `count` says how many there are. */
  moves: PlannedMove[];
  count: number;
  skipped: number;
  trashAfter: string[];
  /** Names this very plan. A computer refuses it once the folder is another. */
  mark: string;
}

let works = 0;
/** Something that can take a computer long. When the person gives up, the computer is told to stop too. */
async function long<T>(
  computer: string,
  op: string,
  args: Record<string, unknown>,
  signal?: AbortSignal,
): Promise<T> {
  const work = `${Date.now().toString(36)}-${++works}`;
  const stopped = () => new RemoteFilesError("stopped", "", computer);
  if (signal?.aborted) throw stopped();
  let stop: (() => void) | undefined;
  const given = new Promise<never>((_, reject) => {
    stop = () => {
      void askComputer(computer, "files.work_stop", { work }).catch(() => undefined);
      reject(stopped());
    };
    signal?.addEventListener("abort", stop);
  });
  try {
    return await Promise.race([askComputer<T>(computer, op, { ...args, work }), given]);
  } finally {
    if (stop) signal?.removeEventListener("abort", stop);
  }
}

/** Says of a change that got no answer that it may have happened. */
async function changing<T>(computer: string, asked: Promise<T>): Promise<T> {
  try {
    return await asked;
  } catch (cause) {
    throw askedInVain(asRemoteFilesError(cause, computer));
  }
}

export const remoteTrashed = (computer: string) =>
  askComputer<RemoteCut<RemoteTrashed>>(computer, "files.trashed", {});

export async function remotePutBackDoubts(computer: string, ids: readonly string[]) {
  const found: PutBackDoubt[] = [];
  for (const part of splitArguments(ids, {}))
    found.push(
      ...(await askComputer<PutBackDoubt[]>(computer, "files.put_back_doubts", { ids: part })),
    );
  return found;
}

export const remoteDuplicates = (computer: string, dir: string, signal?: AbortSignal) =>
  long<RemoteCut<DuplicateGroup>>(computer, "files.duplicates", { dir }, signal);

export const remoteCompare = (
  computer: string,
  left: string,
  right: string,
  signal?: AbortSignal,
) => long<RemoteCut<CompareRow>>(computer, "files.compare", { left, right }, signal);

export const remoteSizes = (computer: string, path: string, signal?: AbortSignal) =>
  long<RemoteCut<SizePart>>(computer, "files.size_tree", { path }, signal);

export const remoteLookInside = (computer: string, path: string, signal?: AbortSignal) =>
  long<ArchiveLook>(computer, "files.look_inside", { path }, signal);

export const remoteHeadInside = (computer: string, path: string, item: string) =>
  askComputer<RemoteFileHead>(computer, "files.head_inside", { path, item, limit: 256 * 1024 });

/** Unpacks an archive, or some of what is in it, into a new folder beside it. */
export function remoteExtract(
  computer: string,
  path: string,
  items?: readonly string[],
  signal?: AbortSignal,
) {
  if (items && splitArguments(items, { path }).length > 1)
    throw new RemoteFilesError(
      "failed",
      "That is too much to choose at once. Extract all of it, or choose fewer.",
      computer,
    );
  const args = items ? { path, items } : { path };
  return changing(
    computer,
    long<{ created: string; leftOut: number }>(computer, "files.extract", args, signal),
  );
}

/** Makes one zip of items beside them, and answers with where it is. */
export function remoteCompress(computer: string, paths: readonly string[], signal?: AbortSignal) {
  if (splitArguments(paths, {}).length > 1)
    throw new RemoteFilesError(
      "failed",
      "That is too much for one archive. Put it in a folder and compress that.",
      computer,
    );
  return changing(computer, long<string>(computer, "files.compress", { paths }, signal));
}

/** The parts of a long rename. Each goes on counting where the one before it ended. */
function renameParts(paths: readonly string[], rule: RenameRule) {
  const typed = rule.kind === "steps" ? rule.typed : [];
  const plain = rule.kind === "steps" ? { ...rule, typed: [] } : rule;
  // A typed name takes about as much room again as its path.
  const heavy = typed.length ? { rule: plain, typed: "x".repeat(2048) } : { rule: plain };
  let position = 0;
  return splitArguments(paths, heavy).map((part) => {
    const args = { paths: part, rule: ruleFrom(rule, position, new Set(part)) };
    position += part.length;
    return args;
  });
}

export async function remoteRenamePreview(
  computer: string,
  paths: readonly string[],
  rule: RenameRule,
) {
  const found: RenamePreview[] = [];
  for (const args of renameParts(paths, rule))
    found.push(...(await askComputer<RenamePreview[]>(computer, "files.rename_preview", args)));
  return found;
}

/** Renames many. It throws only when none was renamed. */
export async function remoteRenameMany(
  computer: string,
  paths: readonly string[],
  rule: RenameRule,
) {
  const created: string[] = [];
  const failed: RemoteFailure[] = [];
  for (const args of renameParts(paths, rule)) {
    try {
      const done = await askComputer<{ created: string[]; failed: RemoteFailure[] }>(
        computer,
        "files.rename_many",
        args,
      );
      created.push(...done.created);
      failed.push(...done.failed);
    } catch (cause) {
      const error = askedInVain(asRemoteFilesError(cause, computer));
      if (!created.length) throw error;
      return { created, failed, error };
    }
  }
  return { created, failed };
}

export const remoteMedia = (computer: string, path: string) =>
  askComputer<MediaFacts | null>(computer, "files.media", { path });

export const remoteChecksum = (computer: string, path: string) =>
  askComputer<string>(computer, "files.checksum", { path });

export const remoteFreeSpace = (computer: string, path: string) =>
  askComputer<{ free: number; total: number }>(computer, "files.free_space", { path });

export const remoteArrangePlan = (computer: string, arrangement: Arrangement) =>
  askComputer<ArrangePlan>(computer, "files.arrange_plan", { ...arrangement });

/** Starts a job that does the plan with this mark. */
export const remoteArrange = (computer: string, arrangement: Arrangement, mark: string) =>
  changing(
    computer,
    askComputer<{ job: string }>(computer, "files.arrange", { ...arrangement, mark }),
  );

export const remoteVersions = (computer: string, path: string) =>
  askComputer<FileVersion[]>(computer, "files.versions", { path });

/** Puts an earlier version in the file's place. The computer keeps what is there now as a version too. */
export const remoteRestoreVersion = (computer: string, path: string, id: number) =>
  changing(
    computer,
    askComputer<Record<string, never>>(computer, "files.version_restore", { path, id }),
  );
