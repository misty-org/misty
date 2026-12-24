import { create } from "zustand";
import { useFiles } from "./files_store";
import { FilesProblem, wasStopped, type Work } from "./source";
import { noteTransfer, type Transfer } from "./transfers";

export type Copy = {
  id: number;
  /** "Copying 3 items to Mac mini", then how it ended. */
  label: string;
  state: "waiting" | "running" | "paused" | "done" | "failed";
  done: number;
  /** 0 while it isn't known. */
  total: number;
  /** What is counted. Photos doesn't say how large its files are. */
  counts: "bytes" | "files";
  /** It goes on when this phone sleeps or Misty is closed. */
  alone: boolean;
  /** It can't be stopped once it runs. */
  whole?: boolean;
  /** The places it reaches, by their IDs. */
  places: readonly string[];
  problem?: string;
  /** Something to know about how it went well. */
  note?: string;
  /** Its line in the list of transfers. */
  noted?: string;
  /** Stops it, or takes it off the list once it has ended. */
  end: () => void;
  /** Lets it rest before its next file, or go on. Only for one that this phone does file by file. */
  rest?: (on: boolean) => void;
  again?: { label: string; act: () => void };
  /** Asked before it is taken off the list, when something would be lost with it. */
  loses?: { title: string; body: string };
};

/** `held` lets nothing new start, and those that can rest do. */
type Store = { copies: Copy[]; held: boolean };
export const useCopies = create<Store>(() => ({ copies: [], held: false }));

let count = 0;
/** How long a finished copy stays in sight. */
const seen = 4000;
/** And one with something to do about it. */
const seenLonger = 12_000;
/** Contents that pass through this phone go one copy after another. */
let line: Promise<unknown> = Promise.resolve();

const put = (copy: Copy) => useCopies.setState(({ copies }) => ({ copies: [...copies.filter((item) => item.id !== copy.id), copy] }));
const change = (id: number, next: Partial<Copy>) =>
  useCopies.setState(({ copies }) => ({ copies: copies.map((item) => (item.id === id ? { ...item, ...next } : item)) }));
const drop = (id: number) => useCopies.setState(({ copies }) => ({ copies: copies.filter((item) => item.id !== id) }));

/** Something that ended badly and waits for the person. */
export function addFailed({ label, problem, places, again, loses, forget }: Pick<Copy, "label" | "loses" | "places"> & { problem: string; again: NonNullable<Copy["again"]>; forget?: () => void }) {
  const id = ++count;
  const end = () => {
    drop(id);
    forget?.();
  };
  const act = () => {
    drop(id);
    again.act();
  };
  put({ id, label, state: "failed", done: 0, total: 0, counts: "bytes", alone: false, places, problem, loses, end, again: { label: again.label, act } });
}

/** Something that went well in a way that the person has to know about. It stays until they take it off the list. */
export function addNote(label: string, note: string, placeId: string) {
  const id = ++count;
  put({ id, label, note, state: "done", done: 0, total: 0, counts: "bytes", alone: false, places: [placeId], end: () => drop(id) });
}

/** Something that went well and can still be undone. */
export function addDone({ label, places, again }: Pick<Copy, "label" | "places"> & { again: NonNullable<Copy["again"]> }) {
  const id = ++count;
  const end = () => drop(id);
  put({ id, label, state: "done", done: 0, total: 0, counts: "bytes", alone: false, places, end, again: { label: again.label, act: () => (end(), again.act()) } });
  setTimeout(end, seenLonger);
}

/** How far it is. Without `counts` it is told in bytes. */
export type Told = (done: number, total: number, counts?: Copy["counts"]) => void;
/** Waits for as long as the person has the copy paused. */
export type Rest = () => Promise<void>;

export type Job = {
  labels: { doing: string; done: string; failed: string };
  alone: boolean;
  /** Its contents pass through this phone. */
  here: boolean;
  /** The places that change by it. */
  places: string[];
  /** Nothing can stop it once it runs. */
  whole?: boolean;
  /** It asks `rest` before each file, so it can be paused. */
  rests?: boolean;
  /** Called again when the person tries again, and then does only what is left. It can answer with other words for how it ended. */
  act: (progress: Told, signal: AbortSignal, rest: Rest) => Promise<Pick<Copy, "label" | "note"> | void>;
  /** Called when it is off the list and won't be tried again, with some of it not done. */
  given?: () => void;
};

/** Those that wait for the person to let them go on, by their copy. */
const resting = new Map<number, () => void>();
const paused = new Set<number>();
const isHeld = (id: number) => paused.has(id) || useCopies.getState().held;
const wake = (id: number) => {
  if (!isHeld(id)) resting.get(id)?.();
};

/** Pauses everything that can rest and what waits its turn, or lets all of it go on. */
export function holdAll(held: boolean) {
  useCopies.setState({ held });
  if (held) return;
  paused.clear();
  [...resting.keys()].forEach(wake);
}

export function run(job: Job) {
  const id = ++count;
  const turn = new AbortController();
  const { doing, done, failed } = job.labels;
  const noted = `${Date.now().toString(36)}-${id}`;
  const note = (state: Transfer["state"], label: string, line?: string) => noteTransfer({ id: noted, label, state, alone: job.alone, line, at: Date.now(), places: job.places });
  let begun = false;
  const stop = () => {
    turn.abort();
    paused.delete(id);
    resting.get(id)?.();
    drop(id);
    note("stopped", doing);
  };
  const pause = (on: boolean) => {
    if (on) paused.add(id);
    else paused.delete(id);
    // It says so at once, though the file that is on its way still gets there.
    change(id, { state: on ? "paused" : begun ? "running" : "waiting" });
    wake(id);
  };
  put({
    id, label: doing, state: job.here ? "waiting" : "running", done: 0, total: 0, counts: "bytes",
    alone: job.alone, whole: job.whole, places: job.places, noted, end: stop, ...(job.rests ? { rest: pause } : {}),
  });
  note("running", doing);
  const rest: Rest = async () => {
    if (!isHeld(id) || turn.signal.aborted) return;
    change(id, { state: "paused" });
    await new Promise<void>((go) => resting.set(id, go));
    resting.delete(id);
    if (!turn.signal.aborted) change(id, { state: "running" });
  };
  let told = 0;
  const progress: Told = (now, total, counts = "bytes") => {
    // A list of numbers that change faster than this can't be read.
    if (Date.now() - told < 200 && now < total) return;
    told = Date.now();
    change(id, { done: now, total, counts });
  };
  const start = async () => {
    // Its turn comes only once the person lets the list go on.
    if (job.here) await rest();
    if (turn.signal.aborted) return job.given?.();
    begun = true;
    change(id, { state: "running" });
    try {
      const ending = (await job.act(progress, turn.signal, rest)) || undefined;
      change(id, { state: "done", label: done, end: () => drop(id), rest: undefined, ...ending });
      note("done", ending?.label ?? done, ending?.note);
      // Words about what was left out wait to be read.
      if (!ending?.note) setTimeout(() => drop(id), seen);
    } catch (error) {
      if (turn.signal.aborted) return job.given?.();
      if (wasStopped(error)) {
        drop(id);
        note("stopped", doing);
        return job.given?.();
      }
      const again = () => {
        drop(id);
        run(job);
      };
      const problem = error instanceof Error ? error.message : "Something went wrong. Try again.";
      note("failed", failed, problem);
      change(id, {
        state: "failed",
        label: failed,
        problem,
        end: () => (drop(id), job.given?.()),
        rest: undefined,
        // Nobody can tell what is done already, and doing it twice is worse than asking the person to look.
        again: error instanceof FilesProblem && error.rest === null ? undefined : { label: "Try again", act: again },
      });
    } finally {
      paused.delete(id);
      job.places.forEach(useFiles.getState().changed);
    }
  };
  if (job.here) line = line.then(start);
  else void start();
}

/** The same work each time, until a problem says what is left of it. */
export function goingOn(first: Work): Work {
  let next = first;
  return async (progress, signal) => {
    try {
      await next(progress, signal);
    } catch (error) {
      if (error instanceof FilesProblem && error.rest) next = error.rest;
      throw error;
    }
  };
}

/**
 * Ends the copies that reach these places, on both ends. A change that isn't saved only leaves the list: its contents
 * stay on this phone.
 */
export function endCopies(reaches: (placeId: string) => boolean) {
  for (const copy of useCopies.getState().copies) {
    if (!copy.places.some(reaches)) continue;
    if (copy.loses) drop(copy.id);
    else copy.end();
  }
}

/** Looks at something before the work starts, which can take a while with a computer. It shows only when it does. */
export async function whileLooking<Answer>(toName: string, placeId: string, look: () => Promise<Answer>): Promise<Answer> {
  const id = ++count;
  const timer = setTimeout(
    () => put({ id, label: `Looking at the names in ${toName}`, state: "running", done: 0, total: 0, counts: "bytes", alone: false, whole: true, places: [placeId], end: () => drop(id) }),
    400,
  );
  try {
    return await look();
  } finally {
    clearTimeout(timer);
    drop(id);
  }
}
