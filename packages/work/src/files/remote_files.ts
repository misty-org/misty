import { hostTransport } from "../host/host_requests";

export type RemoteFileKind = "folder" | "file" | "link" | "package";

export interface RemoteFileEntry {
  name: string;
  path: string;
  kind: RemoteFileKind;
  size: number;
  modifiedMs: number;
  createdMs: number;
  hidden: boolean;
  ext?: string;
  linkTarget?: string;
  tags?: { name: string; color: number }[];
}

export interface RemoteListing {
  path: string;
  entries: RemoteFileEntry[];
  /** There are more than the 20,000 that are sent. */
  truncated?: boolean;
}

export interface RemotePlace {
  name: string;
  path: string;
  kind: string;
}

export interface RemoteHello {
  name: string;
  platform: string;
  home: string;
  places: RemotePlace[];
}

export interface RemoteFileInfo {
  entry: RemoteFileEntry;
  kindLabel: string;
  parent: string;
  permissions: string;
  owner?: string;
  ownedByYou: boolean;
  dimensions?: { width: number; height: number };
  defaultApp?: string;
}

export interface RemoteFileHead {
  text: string;
  truncated: boolean;
  binary: boolean;
}

export interface RemoteThumbnail {
  mime: string;
  /** Base64. */
  data: string;
}

export interface RemoteFound {
  items: RemoteFileEntry[];
  /** How far the computer's index is: "off", "indexing" or "ready". */
  state: string;
}

export interface RemoteTrashed {
  id: string;
  name: string;
  originalPath: string;
  trashedPath: string;
  trashedAt: number;
  kind: RemoteFileKind;
  size: number;
}

/** One item that something couldn't be done with, and why. */
export interface RemoteFailure {
  path: string;
  error: string;
  code?: string;
}

/** What an item is, with all that is in it. Null when that can't be told: then it may not be trashed after a move. */
export interface RemoteMark {
  path: string;
  mark: string | null;
}

/** What stopped a long list partway. Nothing is said of the items that were left by then. */
interface RemotePart {
  error?: RemoteFilesError;
}

export interface RemoteTrashing extends RemotePart {
  trashed: RemoteTrashed[];
  failed: RemoteFailure[];
}

export interface RemoteDuplicated extends RemotePart {
  created: string[];
  failed: RemoteFailure[];
}

/** `back` and `gone` are ids. One that is in neither can be tried again. */
export interface RemotePutBack extends RemotePart {
  created: string[];
  back: string[];
  gone: string[];
  failed: RemoteFailure[];
}

export interface RemoteFileJob {
  id: string;
  state: "queued" | "running" | "paused" | "completed" | "failed" | "cancelled";
  done: number;
  total: number;
  error?: string;
  /** Why it failed, when the computer has a code for that. */
  code?: string;
  /**
   * The full paths of what it made, in the order it was asked for. A job that failed names what
   * landed before or after what failed. Without a list the computer doesn't know.
   */
  created?: string[];
}

export type RemoteConflict = "skip" | "keep_both" | "replace";

/** One item on its way between devices, as `files.send` names it and `files.receive` takes it. */
export interface RemoteItem {
  name: string;
  folder: boolean;
  size: number;
  modified_ms: number;
}

/** What a file that is about to be replaced should still be. */
export interface RemoteExpected {
  size: number;
  modified_ms: number;
}

/** Why a computer or the way to it didn't do something. `code` is one of the relay's or the computer's. */
export class RemoteFilesError extends Error {
  readonly code: string;
  /** The device that was asked, if one was. */
  readonly computer?: string;
  /** What was asked for may have happened all the same, so asking again could do it twice. */
  readonly unsure: boolean;
  constructor(code: string, message = "", computer?: string, unsure = false) {
    super(message || code);
    this.name = "RemoteFilesError";
    this.code = code;
    this.computer = computer;
    this.unsure = unsure;
  }
}

/** Codes for a request that got no answer. The computer may have done what it says. */
const unanswered = new Set(["timeout", "connection", "gone", "retry", "lost"]);

/** Says of a request that changes something whether it may have happened without an answer. */
export const askedInVain = (error: RemoteFilesError) =>
  unanswered.has(error.code)
    ? new RemoteFilesError(error.code, error.message, error.computer, true)
    : error;

export function asRemoteFilesError(cause: unknown, computer?: string): RemoteFilesError {
  if (cause instanceof RemoteFilesError) {
    if (cause.computer || !computer) return cause;
    return new RemoteFilesError(cause.code, cause.message, computer, cause.unsure);
  }
  const { code, message } = (cause ?? {}) as { code?: unknown; message?: unknown };
  return new RemoteFilesError(
    typeof code === "string" && code ? code : "failed",
    typeof message === "string" ? message : "",
    computer,
  );
}

/** Reads what `POST /me/computers/{device}/requests` answers with status 200. */
export function readComputerAnswer<T>(body: unknown): T {
  const answer = (body ?? {}) as { ok?: unknown; result?: unknown; error?: unknown };
  if (answer.ok === true) return answer.result as T;
  throw asRemoteFilesError(answer.error);
}

const sentences: Record<string, (computer: string) => string> = {
  asleep: (computer) => `${computer} is asleep or offline.`,
  gone: (computer) => `${computer} is asleep or offline.`,
  off: (computer) => `Remote control is off on ${computer}. Turn it on in its Settings.`,
  app_closed: (computer) => `Open Misty on ${computer}.`,
  files_off: (computer) => `Files is off on ${computer}. Turn it on in its Settings, under Files.`,
  device_waiting: (computer) => `Say yes on ${computer} to open its files here.`,
  device_refused: (computer) =>
    `${computer} doesn't let this device open its files. You can change that in its Settings, under Files.`,
  two_factor_required: () =>
    "Turn on two-factor authentication to reach your other computers' files.",
  timeout: (computer) => `${computer} didn't answer.`,
  lost: (computer) =>
    `${computer} stopped answering. Look there whether it was done before you try again.`,
  op_not_allowed: (computer) =>
    `${computer} can't do that for another device. Update Misty there and try again.`,
  connection: () => "This device is offline. Check your connection and try again.",
  waiting: (computer) => `${computer} stopped answering before the copy was done. Try again.`,
  retry: () => "The connection was lost before the copy was done. Try again.",
  stopped: () => "The copy was stopped.",
  unknown_transfer: () => "The copy took too long and ended. Try again.",
  changed: (computer) => `The file changed on ${computer} in the meantime, so it wasn't replaced.`,
  damaged: () => "The file changed while it was being copied. Try again.",
};

/**
 * What to tell the person when a computer's files couldn't be reached or changed. A code that isn't
 * known here keeps the computer's own words.
 */
export function remoteFilesMessage(code: string, computer: string, said?: string): string {
  const known = Object.hasOwn(sentences, code) ? sentences[code] : undefined;
  if (known) return known(computer);
  const words = said?.trim();
  return words && words !== code ? words : `${computer} couldn't do that. Try again.`;
}

/** The arguments of one request stay under this. */
export const mostArgumentBytes = 6 * 1024;

function jsonBytes(value: unknown): number {
  let bytes = 0;
  for (const char of JSON.stringify(value)) {
    const code = char.codePointAt(0) ?? 0;
    bytes += code < 0x80 ? 1 : code < 0x800 ? 2 : code < 0x10000 ? 3 : 4;
  }
  return bytes;
}

/** Splits a long list so each part fits in one request beside `rest`, in the same order. */
export function splitArguments(list: readonly string[], rest: Record<string, unknown>): string[][] {
  // The list's own name, brackets and quotes, with a little to spare.
  const room = mostArgumentBytes - jsonBytes(rest) - 64;
  const parts: string[][] = [];
  let used = 0;
  for (const item of list) {
    const size = jsonBytes(item) + 1;
    const last = parts.at(-1);
    if (last && used + size <= room) {
      last.push(item);
      used += size;
    } else {
      parts.push([item]);
      used = size;
    }
  }
  return parts;
}

type StillWorking = { stillWorking: string };
const isWorking = (answer: unknown): answer is StillWorking =>
  typeof answer === "object" &&
  answer !== null &&
  "stillWorking" in answer &&
  Object.keys(answer).length === 1;

/** Codes that say nothing of the work itself, so its answer may still come. */
const onTheWay = new Set([
  "asleep",
  "busy",
  "connection",
  "gone",
  "internal_error",
  "rate_limited",
  "stopping",
  "timeout",
]);
/** How often in a row asking about an answer may fail before it is given up. */
const waitTries = 5;
const waitRest = 2000;

/** Waits for the answer to something a computer is still working on. */
async function theAnswer<T>(computer: string, { stillWorking }: StillWorking): Promise<T> {
  const { request } = hostTransport();
  for (let failed = 0; ;) {
    try {
      const answer = await request<T | StillWorking>(computer, "app.wait", { id: stillWorking });
      if (!isWorking(answer)) return answer;
      failed = 0;
    } catch (cause) {
      const error = asRemoteFilesError(cause, computer);
      const isAway = onTheWay.has(error.code);
      // An answer that got lost on the way isn't kept there, so nobody can say what came of it.
      if (error.code === "not_found" || (isAway && failed >= waitTries))
        throw new RemoteFilesError("lost", "", computer, true);
      if (!isAway) throw error;
      failed++;
      await new Promise<void>((resolve) => setTimeout(resolve, waitRest));
    }
  }
}

/** Asks a computer for one of Files' operations, however long its answer takes. */
export async function askComputer<T>(
  computer: string,
  op: string,
  args: Record<string, unknown>,
): Promise<T> {
  try {
    const answer = await hostTransport().request<T | StillWorking>(computer, op, args);
    return isWorking(answer) ? await theAnswer<T>(computer, answer) : answer;
  } catch (cause) {
    throw asRemoteFilesError(cause, computer);
  }
}

const ask = askComputer;

/** Asks for one thing after another. What stops it partway is told beside what was answered by then. */
async function askEach<T>(
  computer: string,
  op: string,
  each: readonly Record<string, unknown>[],
): Promise<{ answers: T[]; error?: RemoteFilesError }> {
  const answers: T[] = [];
  for (const args of each) {
    try {
      answers.push(await ask<T>(computer, op, args));
    } catch (cause) {
      const error = askedInVain(asRemoteFilesError(cause, computer));
      if (!answers.length) throw error;
      return { answers, error };
    }
  }
  return { answers };
}

const inParts = (key: string, list: readonly string[]) =>
  splitArguments(list, {}).map((part) => ({ [key]: part }));

/** Nothing was done, so there is only what went wrong to tell. */
function noneDone(computer: string, failed: readonly RemoteFailure[], error?: RemoteFilesError) {
  const [first] = failed;
  if (error) throw error;
  if (first) throw new RemoteFilesError(first.code ?? "failed", first.error, computer);
}

async function askInParts<T>(
  computer: string,
  op: string,
  key: string,
  list: readonly string[],
  rest: Record<string, unknown> = {},
): Promise<T[]> {
  const answers: T[] = [];
  for (const part of splitArguments(list, rest))
    answers.push(await ask<T>(computer, op, { ...rest, [key]: part }));
  return answers;
}

/** Says hello, which is also how a device asks to be allowed. */
export const remoteHello = (computer: string) => ask<RemoteHello>(computer, "files.hello", {});

export const remoteList = (computer: string, path: string, hidden = false) =>
  ask<RemoteListing>(computer, "files.list", { path, hidden });

export const remoteInfo = (computer: string, path: string) =>
  ask<RemoteFileInfo>(computer, "files.info", { path });

/** The start of a file as text, at most 256 KiB of it. */
export const remoteReadHead = (computer: string, path: string, limit: number) =>
  ask<RemoteFileHead>(computer, "files.read_head", { path, limit: Math.min(limit, 256 * 1024) });

/** Which of `sources` have a name that `dir` already holds. */
export async function remoteConflicts(computer: string, sources: readonly string[], dir: string) {
  const found = await askInParts<{ source: string; existing: RemoteFileEntry }[]>(
    computer,
    "files.conflicts",
    "sources",
    sources,
    { dir },
  );
  return found.flat();
}

export const remoteFolderSize = (computer: string, path: string) =>
  ask<{ bytes: number; items: number }>(computer, "files.folder_size", { path });

export const remoteThumbnail = (computer: string, path: string, size: number) =>
  ask<RemoteThumbnail | null>(computer, "files.thumbnail", { path, size });

/** Files by name from the computer's own index, everywhere or under `path`. */
export const remoteFind = (computer: string, query: string, limit: number, path?: string) =>
  ask<RemoteFound>(computer, "files.find", { query, limit, ...(path ? { path } : {}) });

export const remoteCreateFolder = (computer: string, dir: string, name: string) =>
  ask<RemoteFileEntry>(computer, "files.create_folder", { dir, name });

export const remoteRename = (computer: string, path: string, name: string) =>
  ask<RemoteFileEntry>(computer, "files.rename", { path, name });

/** Copies items beside themselves. It throws only when none was copied. */
export async function remoteDuplicate(
  computer: string,
  paths: readonly string[],
): Promise<RemoteDuplicated> {
  const { answers, error } = await askEach<RemoteDuplicated>(
    computer,
    "files.duplicate",
    inParts("paths", paths),
  );
  const created = answers.flatMap((answer) => answer.created);
  const failed = answers.flatMap((answer) => answer.failed);
  if (!created.length) noneDone(computer, failed, error);
  return { created, failed, error };
}

/** What each item is now. Two marks that are the same mean that nothing in it changed. */
export const remoteMarks = async (computer: string, paths: readonly string[]) =>
  (await askInParts<RemoteMark[]>(computer, "files.marks", "paths", paths)).flat();

/**
 * Moves items to a computer's Trash. One with an entry in `marks` goes only while it is still what
 * its mark says, and fails with the code "changed" otherwise. It throws only when none went.
 */
export async function remoteTrash(
  computer: string,
  paths: readonly string[],
  marks?: ReadonlyMap<string, string | null>,
): Promise<RemoteTrashing> {
  const marked = paths.filter((path) => marks?.has(path));
  const { answers, error } = await askEach<RemoteTrashing>(computer, "files.trash", [
    ...inParts(
      "paths",
      paths.filter((path) => !marks?.has(path)),
    ),
    ...marked.map((path) => ({ paths: [path], mark: marks?.get(path) ?? null })),
  ]);
  const trashed = answers.flatMap((answer) => answer.trashed);
  const failed = answers.flatMap((answer) => answer.failed);
  if (!trashed.length) noneDone(computer, failed, error);
  return { trashed, failed, error };
}

/** Puts back what `remoteTrash` moved. It throws only when the first request got no answer. */
export async function remotePutBack(
  computer: string,
  ids: readonly string[],
): Promise<RemotePutBack> {
  const { answers, error } = await askEach<RemotePutBack>(
    computer,
    "files.put_back",
    inParts("ids", ids),
  );
  return {
    created: answers.flatMap((answer) => answer.created),
    back: answers.flatMap((answer) => answer.back),
    gone: answers.flatMap((answer) => answer.gone),
    failed: answers.flatMap((answer) => answer.failed),
    error,
  };
}

/** How a computer copies or moves what is on it already. */
export interface RemoteTransfer {
  into: string;
  move: boolean;
  conflict: RemoteConflict;
}

/**
 * Starts jobs that copy or move inside one computer, one for each path and in their order. Split a
 * long list with `splitArguments`.
 */
export const remoteTransfer = (
  computer: string,
  paths: readonly string[],
  { into, move, conflict }: RemoteTransfer,
) => ask<{ jobs: string[] }>(computer, "files.transfer", { into, move, conflict, paths });

export const remoteJobs = async (computer: string, ids: readonly string[]) =>
  (await askInParts<RemoteFileJob[]>(computer, "files.jobs", "ids", ids)).flat();

export const remoteStopJobs = (computer: string, ids: readonly string[]) =>
  askInParts<Record<string, never>>(computer, "files.job_stop", "ids", ids);

/** Has the computer send one item's parts to a transfer, with a job that knows how that goes. */
export const remoteSend = (computer: string, transfer: string, path: string) =>
  ask<RemoteItem & { job: string }>(computer, "files.send", { transfer, path });

/**
 * Has the computer take one item's parts from a transfer, and put it in `into`. With `expected` it
 * refuses with the code "changed" once the file it would replace is another one, now or at the end.
 */
export const remoteReceive = (
  computer: string,
  transfer: string,
  into: string,
  { name, folder, size, modified_ms }: RemoteItem,
  conflict: RemoteConflict,
  expected?: RemoteExpected,
) =>
  ask<{ job: string }>(computer, "files.receive", {
    transfer,
    into,
    name,
    folder,
    size,
    modified_ms,
    conflict,
    ...(expected ? { expected } : {}),
  });
