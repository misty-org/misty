import {
  askedInVain,
  asRemoteFilesError,
  RemoteFilesError,
  remoteJobs,
  remoteReceive,
  remoteSend,
  remoteStopJob,
  remoteTransfer,
  splitArguments,
  type RemoteConflict,
  type RemoteExpected,
  type RemoteFileJob,
  type RemoteItem,
  type RemoteTransfer,
} from "./remote_files";

/** What is used of an AbortSignal. */
export interface StopSignal {
  readonly aborted: boolean;
  addEventListener(type: "abort", listener: () => void): void;
  removeEventListener(type: "abort", listener: () => void): void;
}

export type Moved = (done: number, total: number) => void;

/** The most one part holds. */
export const partBytes = 8 * 1024 * 1024;
/** Parts count from 0, here, on the server and on a computer. An empty file is one empty part. */
export const firstPart = 0;

/**
 * Brings the bytes of one item from or to this device, through the server. Each app has its own,
 * because its sign-in and the bytes stay out of JavaScript.
 *
 * What goes wrong is thrown with a `code`: "waiting" when the other end wasn't there in time,
 * "retry" when it went away in the middle, "connection" when this device lost the server,
 * "stopped" when the transfer was ended and "unknown_transfer" when the server doesn't know it.
 */
export interface Carrier {
  /** Makes a transfer between two of the person's devices. An end that is left out is this device. */
  start(ends: { from?: string; to?: string }): Promise<string>;
  /**
   * Takes one part and writes it in the file at `to` from the byte `at`, over whatever is there
   * after that byte, so a part can be asked for again. Parts come in order, from `firstPart` on.
   * The last part has the hash of the whole item.
   */
  take(
    part: { transfer: string; part: number; to: string; at: number },
    moved: (bytes: number) => void,
  ): Promise<{ size: number; hash?: string }>;
  /** Sends `size` bytes of the file at `from`, from the byte `at`. With `hash` it is the last part. */
  send(
    part: { transfer: string; part: number; from: string; at: number; size: number; hash?: string },
    moved: (bytes: number) => void,
  ): Promise<void>;
  /** The BLAKE3 of a whole file on this device, in hex. */
  hash(file: string): Promise<string>;
  end(transfer: string): Promise<void>;
}

const pause = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const stopped = () => new RemoteFilesError("stopped");

/** Gives up on waiting for `work` as soon as the person stops it. */
function unless<T>(signal: StopSignal | undefined, work: Promise<T>): Promise<T> {
  if (!signal) return work;
  if (signal.aborted) {
    work.catch(() => undefined);
    return Promise.reject(stopped());
  }
  return new Promise<T>((resolve, reject) => {
    const stop = () => reject(stopped());
    signal.addEventListener("abort", stop);
    void work.then(resolve, reject).finally(() => signal.removeEventListener("abort", stop));
  });
}

/** How often in a row one part is tried again before the copy fails. */
const tries: Record<string, number> = { waiting: 2, timeout: 2, retry: 4, connection: 6 };

async function persist<T>(signal: StopSignal | undefined, act: () => Promise<T>): Promise<T> {
  for (let tried = 0; ; tried++) {
    if (signal?.aborted) throw stopped();
    try {
      return await unless(signal, act());
    } catch (cause) {
      const error = asRemoteFilesError(cause);
      if (tried >= (tries[error.code] ?? 0)) throw error;
      // Waiting has already taken a while.
      if (error.code !== "waiting") await unless(signal, pause(Math.min(8000, 500 * 2 ** tried)));
    }
  }
}

async function within<T>(
  carrier: Carrier,
  ends: { from?: string; to?: string },
  signal: StopSignal | undefined,
  act: (transfer: string) => Promise<T>,
): Promise<T> {
  if (signal?.aborted) throw stopped();
  const transfer = await carrier.start(ends).catch((cause: unknown) => {
    throw asRemoteFilesError(cause);
  });
  try {
    return await act(transfer);
  } finally {
    // It also frees one of the few transfers a person can have open.
    void carrier.end(transfer).catch(() => undefined);
  }
}

/** Brings one file from a computer to `to` on this device, and checks that it came whole. */
export function takeFile(
  carrier: Carrier,
  computer: string,
  path: string,
  to: string,
  moved?: Moved,
  signal?: StopSignal,
): Promise<RemoteItem> {
  return within(carrier, { from: computer }, signal, async (transfer) => {
    const item = await unless(signal, remoteSend(computer, transfer, path));
    if (item.folder) throw new RemoteFilesError("folder", "A folder can't be opened as a file.");
    let at = 0;
    for (let part = firstPart; ; part++) {
      const from = at;
      const got = await persist(signal, () =>
        carrier.take({ transfer, part, to, at: from }, (bytes) => moved?.(from + bytes, item.size)),
      );
      at += got.size;
      moved?.(at, item.size);
      if (got.hash === undefined) continue;
      if (at !== item.size || (await unless(signal, carrier.hash(to))) !== got.hash)
        throw new RemoteFilesError("damaged");
      return item;
    }
  });
}

/**
 * Sends one file from this device to a folder on a computer, and answers with the path it got. With
 * `expected` it only replaces a file that is still that one, and fails with "changed" otherwise.
 */
export function sendFile(
  carrier: Carrier,
  computer: string,
  file: { uri: string; name: string; size: number; modifiedMs: number },
  into: string,
  conflict: RemoteConflict,
  moved?: Moved,
  signal?: StopSignal,
  expected?: RemoteExpected,
): Promise<string | undefined> {
  return within(carrier, { to: computer }, signal, async (transfer) => {
    const hash = await unless(signal, carrier.hash(file.uri));
    const item = { name: file.name, folder: false, size: file.size, modified_ms: file.modifiedMs };
    const { job } = await unless(
      signal,
      remoteReceive(computer, transfer, into, item, conflict, expected),
    );
    try {
      const parts = Math.max(1, Math.ceil(file.size / partBytes));
      for (let index = 0; index < parts; index++) {
        const at = index * partBytes;
        const size = Math.min(partBytes, file.size - at);
        const last = index === parts - 1;
        await persist(signal, () =>
          carrier.send(
            {
              transfer,
              part: firstPart + index,
              from: file.uri,
              at,
              size,
              ...(last ? { hash } : {}),
            },
            (bytes) => moved?.(at + bytes, file.size),
          ),
        );
        moved?.(at + size, file.size);
      }
    } catch (cause) {
      const error = asRemoteFilesError(cause);
      if (signal?.aborted || error.code !== "stopped") throw error;
      // The computer ended it, so its job knows why.
      const [ended] = await remoteJobs(computer, [job]).catch(() => []);
      throw ended?.error || ended?.code ? failureOf(ended, computer) : error;
    }
    return (await jobsDone(computer, [job], undefined, signal))[0];
  });
}

/** Copies one file or folder from one computer to another. Its bytes don't come to this device. */
export function sendBetween(
  carrier: Carrier,
  from: { computer: string; path: string },
  to: { computer: string; into: string },
  conflict: RemoteConflict,
  moved?: Moved,
  signal?: StopSignal,
): Promise<string | undefined> {
  const ends = { from: from.computer, to: to.computer };
  return within(carrier, ends, signal, async (transfer) => {
    const item = await unless(signal, remoteSend(from.computer, transfer, from.path));
    const { job } = await unless(
      signal,
      remoteReceive(to.computer, transfer, to.into, item, conflict),
    );
    return (await jobsDone(to.computer, [job], moved, signal))[0];
  });
}

const pollMs = 700;
const over = (state: string) =>
  state === "completed" || state === "failed" || state === "cancelled";

/**
 * Waits until a computer's jobs are over, in the order of `ids`. A job it no longer knows is left
 * out. Stopping stops them there too; losing sight of them doesn't.
 */
async function jobsOver(
  computer: string,
  ids: readonly string[],
  moved?: Moved,
  signal?: StopSignal,
): Promise<(RemoteFileJob | undefined)[]> {
  try {
    for (;;) {
      // A computer that misses one question may still be copying.
      const jobs = await persist(signal, () => remoteJobs(computer, ids));
      const known = ids.map((id) => jobs.find((job) => job.id === id));
      const all = known.flatMap((job) => job ?? []);
      moved?.(
        all.reduce((sum, job) => sum + job.done, 0),
        all.reduce((sum, job) => sum + job.total, 0),
      );
      if (all.every((job) => over(job.state))) return known;
      await unless(signal, pause(pollMs));
    }
  } catch (cause) {
    if (signal?.aborted) {
      await Promise.allSettled(ids.map((id) => remoteStopJob(computer, id)));
      throw cause;
    }
    const { code, message } = asRemoteFilesError(cause);
    throw new RemoteFilesError(code, message, computer, true);
  }
}

/** What a failed job says went wrong. */
const failureOf = ({ code, error }: RemoteFileJob, computer: string, unsure = false) =>
  new RemoteFilesError(code || "failed", error, computer, unsure);

const forgotten = (computer: string) =>
  new RemoteFilesError("failed", "The computer no longer knows about this copy.", computer, true);

/** Waits for a computer's jobs, and answers with the full paths of what they made. */
export async function jobsDone(
  computer: string,
  ids: readonly string[],
  moved?: Moved,
  signal?: StopSignal,
): Promise<string[]> {
  const jobs = await jobsOver(computer, ids, moved, signal);
  return jobs.flatMap((job) => {
    if (!job) throw forgotten(computer);
    // A folder can land without a few of its files, and copying it again would make a second one.
    if (job.state === "failed") throw failureOf(job, computer, Boolean(job.created?.length));
    if (job.state === "cancelled") throw stopped();
    return job.created ?? [];
  });
}

const lastName = (path: string) => (path.split(/[\\/]/).at(-1) ?? "").normalize("NFC");

/** Whether a computer could have given `made` to a copy of `path`: its name, or that with a number. */
function cameFrom(path: string, made: string): boolean {
  const [name, given] = [lastName(path), lastName(made)];
  if (given === name) return true;
  const [, stem = name, ending = ""] = /^(.+)(\.[^.]+)$/s.exec(name) ?? [];
  const base = /^(.+) [1-9]\d*$/s.exec(stem)?.[1] ?? stem;
  const added = (start: string, end: string) =>
    given.length > start.length + end.length && given.startsWith(start) && given.endsWith(end)
      ? given.slice(start.length, given.length - end.length)
      : "";
  const copied = /^ copy( \d+)?$/;
  return (
    /^ \d+$/.test(added(base, ending)) ||
    copied.test(added(stem, ending)) ||
    copied.test(added(name, ""))
  );
}

/**
 * Which of `paths` didn't land, from the paths of what did. A job works in the order it was given,
 * so both lists run the same way. Answers with nothing when the names could be read in two ways.
 */
export function notLanded(
  paths: readonly string[],
  created: readonly string[],
): string[] | undefined {
  const matched = (from: readonly string[], made: readonly string[]) => {
    const found = new Set<string>();
    let at = 0;
    for (const item of made) {
      while (at < from.length && !cameFrom(from[at] ?? "", item)) at++;
      const path = from[at++];
      if (path === undefined) return undefined;
      found.add(path);
    }
    return found;
  };
  // The earliest and the latest way to pair them up are the same only when there is no other.
  const first = matched(paths, created);
  const last = matched([...paths].reverse(), [...created].reverse());
  if (!first || !last || [...first].some((path) => !last.has(path))) return undefined;
  return paths.filter((path) => !first.has(path));
}

/**
 * A copy or move inside one computer. When `go` fails and `canGoOn` says so, calling it again
 * watches the jobs it lost sight of and does only what isn't there yet, so nothing is done twice.
 */
export class InsideTransfer {
  /** The full paths of what is in its new place. */
  readonly created: string[] = [];
  private waiting: string[];
  private jobs: { id: string; paths: readonly string[] }[] = [];
  /** It can't be told what happened to some of it. */
  private unsure = false;

  constructor(
    private readonly computer: string,
    paths: readonly string[],
    private readonly how: RemoteTransfer,
  ) {
    this.waiting = [...paths];
  }

  get canGoOn(): boolean {
    return !this.unsure && this.jobs.length + this.waiting.length > 0;
  }

  async go(moved?: Moved, signal?: StopSignal): Promise<string[]> {
    let problem = await this.start(signal);
    const { computer, jobs } = this;
    const ids = jobs.map(({ id }) => id);
    const found = ids.length ? await jobsOver(computer, ids, moved, signal) : [];
    if (signal?.aborted) throw stopped();
    this.jobs = [];
    jobs.forEach(({ paths }, index) => {
      const job = found[index];
      this.created.push(...(job?.created ?? []));
      if (job?.state === "completed") return;
      const left = job?.created && notLanded(paths, job.created);
      if (left) this.waiting.push(...left);
      else this.unsure = true;
      if (!job) problem ??= forgotten(computer);
      else if (job.state === "cancelled") problem ??= stopped();
      else problem ??= failureOf(job, computer);
    });
    if (!problem) return this.created;
    throw new RemoteFilesError(problem.code, problem.message, computer, this.unsure);
  }

  /** Starts a job for each part of the list that fits in one request, until one isn't taken. */
  private async start(signal?: StopSignal): Promise<RemoteFilesError | undefined> {
    for (const paths of splitArguments(this.waiting, { ...this.how })) {
      if (signal?.aborted) return stopped();
      try {
        const { job } = await remoteTransfer(this.computer, paths, this.how);
        this.jobs.push({ id: job, paths });
      } catch (cause) {
        const error = askedInVain(asRemoteFilesError(cause));
        if (!error.unsure) return error;
        // It may be copying these without having said so.
        this.unsure = true;
        this.waiting.splice(0, paths.length);
        return error;
      }
      this.waiting.splice(0, paths.length);
    }
    return undefined;
  }
}
