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

export interface RemotePutBack {
  created: string[];
  failed: { path: string; error: string }[];
  cancelled: boolean;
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
const unanswered = new Set(["timeout", "connection", "gone", "retry"]);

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

async function ask<T>(computer: string, op: string, args: Record<string, unknown>): Promise<T> {
  try {
    return await hostTransport().request<T>(computer, op, args);
  } catch (cause) {
    throw asRemoteFilesError(cause, computer);
  }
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

export const remoteDuplicate = async (computer: string, paths: readonly string[]) =>
  (await askInParts<string[]>(computer, "files.duplicate", "paths", paths)).flat();

export const remoteTrash = async (computer: string, paths: readonly string[]) =>
  (await askInParts<RemoteTrashed[]>(computer, "files.trash", "paths", paths)).flat();

export async function remotePutBack(
  computer: string,
  ids: readonly string[],
): Promise<RemotePutBack> {
  const parts = await askInParts<RemotePutBack>(computer, "files.put_back", "ids", ids);
  return {
    created: parts.flatMap((part) => part.created),
    failed: parts.flatMap((part) => part.failed),
    cancelled: parts.some((part) => part.cancelled),
  };
}

/** How a computer copies or moves what is on it already. */
export interface RemoteTransfer {
  into: string;
  move: boolean;
  conflict: RemoteConflict;
}

/** Starts a job that copies or moves inside one computer. Split a long list with `splitArguments`. */
export const remoteTransfer = (
  computer: string,
  paths: readonly string[],
  { into, move, conflict }: RemoteTransfer,
) => ask<{ job: string }>(computer, "files.transfer", { into, move, conflict, paths });

export const remoteJobs = async (computer: string, ids: readonly string[]) =>
  (await askInParts<RemoteFileJob[]>(computer, "files.jobs", "ids", ids)).flat();

export const remoteStopJob = (computer: string, id: string) =>
  ask<Record<string, never>>(computer, "files.job_stop", { id });

/** Has the computer send one item's parts to a transfer. */
export const remoteSend = (computer: string, transfer: string, path: string) =>
  ask<RemoteItem>(computer, "files.send", { transfer, path });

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
