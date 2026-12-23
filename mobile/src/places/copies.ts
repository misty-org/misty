import { File } from "expo-file-system";
import { create } from "zustand";
import { copyBetween, isComputer } from "./computer_source";
import { countText, freeName, titleFor } from "./file_words";
import { useFiles } from "./files_store";
import { comingFile, dropFile } from "./phone_cache";
import { FilesProblem, wasStopped, type FilePlace, type FileSource, type Going, type Leave, type Over, type PhoneFile, type Progress, type PutBack, type Work } from "./source";

/** A place with what can be done in it. */
export type OpenPlace = { place: FilePlace; source: FileSource };

export type Copy = {
  id: number;
  /** "Copying 3 items to Mac mini", then how it ended. */
  label: string;
  state: "waiting" | "running" | "done" | "failed";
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
  /** Stops it, or takes it off the list once it has ended. */
  end: () => void;
  again?: { label: string; act: () => void };
  /** Asked before it is taken off the list, when something would be lost with it. */
  loses?: { title: string; body: string };
};

type Store = { copies: Copy[] };
export const useCopies = create<Store>(() => ({ copies: [] }));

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
type Told = (done: number, total: number, counts?: Copy["counts"]) => void;

type Job = {
  labels: { doing: string; done: string; failed: string };
  alone: boolean;
  /** Its contents pass through this phone. */
  here: boolean;
  /** The places that change by it. */
  places: string[];
  /** Nothing can stop it once it runs. */
  whole?: boolean;
  /** Called again when the person tries again, and then does only what is left. It can answer with other words for how it ended. */
  act: (progress: Told, signal: AbortSignal) => Promise<Pick<Copy, "label" | "note"> | void>;
  /** Called when it is off the list and won't be tried again, with some of it not done. */
  given?: () => void;
};

function run(job: Job) {
  const id = ++count;
  const turn = new AbortController();
  const { doing, done, failed } = job.labels;
  put({
    id, label: doing, state: job.here ? "waiting" : "running", done: 0, total: 0, counts: "bytes",
    alone: job.alone, whole: job.whole, places: job.places, end: () => (turn.abort(), drop(id)),
  });
  let told = 0;
  const progress: Told = (now, total, counts = "bytes") => {
    // A list of numbers that change faster than this can't be read.
    if (Date.now() - told < 200 && now < total) return;
    told = Date.now();
    change(id, { done: now, total, counts });
  };
  const start = async () => {
    if (turn.signal.aborted) return job.given?.();
    change(id, { state: "running" });
    try {
      const ending = (await job.act(progress, turn.signal)) || undefined;
      change(id, { state: "done", label: done, end: () => drop(id), ...ending });
      // Words about what was left out wait to be read.
      if (!ending?.note) setTimeout(() => drop(id), seen);
    } catch (error) {
      if (turn.signal.aborted) return job.given?.();
      if (wasStopped(error)) return (drop(id), job.given?.());
      const again = () => {
        drop(id);
        run(job);
      };
      change(id, {
        state: "failed",
        label: failed,
        problem: error instanceof Error ? error.message : "Something went wrong. Try again.",
        end: () => (drop(id), job.given?.()),
        // Nobody can tell what is done already, and doing it twice is worse than asking the person to look.
        again: error instanceof FilesProblem && error.rest === null ? undefined : { label: "Try again", act: again },
      });
    } finally {
      job.places.forEach(useFiles.getState().changed);
    }
  };
  if (job.here) line = line.then(start);
  else void start();
}

/** The same work each time, until a problem says what is left of it. */
function goingOn(first: Work): Work {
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

/** `made` is where it is in the new place, and `whole` says that all of it is there. Both outlast a problem. */
type Branch = {
  file: PhoneFile;
  inside: Branch[];
  made?: string;
  whole?: boolean;
  /** The name a folder is about to get for good. */
  named?: string;
  /** Its place has more to it than what was copied. */
  part?: boolean;
};

/** What a folder is called until all of it is there, so a copy that was cut off never looks whole. */
const unfinished = (name: string) => `${name} (not finished)`;

/** What a computer keeps in folders for itself. Nobody misses it. */
const leavings = /^(\.ds_store|\.localized|desktop\.ini|thumbs\.db)$/i;

/** Everything in a folder, all the way down, so it is known how much there is before it starts. */
async function grow(source: FileSource, file: PhoneFile, leftOut: () => void, signal: AbortSignal): Promise<Branch> {
  if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
  if (!file.folder) return { file, inside: [] };
  const found = await source.list(file.path, signal, { hidden: true });
  if (found.cut) throw new FilesProblem("too_many", `“${file.name}” holds too many files to copy to this phone.`);
  const inside: Branch[] = [];
  for (const item of found) {
    // This phone doesn't keep hidden files, so they are counted for the person instead.
    if (!item.hidden) inside.push(await grow(source, item, leftOut, signal));
    else if (!leavings.test(item.name)) leftOut();
  }
  return { file, inside };
}

/** Adds up the files in a branch, or only those that are in the new place already. */
const sum = (branch: Branch, of: (file: PhoneFile) => number, there = false): number =>
  branch.file.folder ? branch.inside.reduce((all, item) => all + sum(item, of, there), 0) : !there || branch.whole ? of(branch.file) : 0;
const sizeOf = (file: PhoneFile) => file.size;
const oneOf = () => 1;

/** A branch as it was copied: what a move may take away afterwards. */
const copied = (branch: Branch): PhoneFile[] => [branch.file, ...branch.inside.flatMap(copied)];

/** What was copied whole, and a way to show it with the share of the next file that is on its way. */
type Tally = { bytes: number; files: number; show: (part: number, file?: PhoneFile) => void };

/** Something else is there now than what the person said could be replaced, so trying again keeps both. */
async function orBoth<Answer>(work: Promise<Answer>, path: string, over: Over) {
  try {
    return await work;
  } catch (error) {
    if (error instanceof FilesProblem && error.code === "newer") over.delete(path);
    throw error;
  }
}

/** Gives a folder its own name, now that all of it is there. */
async function giveName(to: FileSource, branch: Branch, into: string, signal: AbortSignal) {
  if (!to.rename || branch.made === undefined) return;
  const { file, made, named } = branch;
  const there = await to.list(into, signal);
  const now = there.find((item) => item.path === made);
  // An answer can get lost after the work was done, so trying again looks for the name it was to get.
  const done = now || !named ? undefined : there.find((item) => item.name === named);
  if (done) {
    branch.made = done.path;
    return;
  }
  branch.named = freeName(file.name, new Set(there.map((item) => item.name)), true);
  branch.made = (await to.rename(now ?? { ...file, path: made }, branch.named)).path;
}

/**
 * Copies files one by one through this phone, into new folders of the same names. After a problem it goes on where it
 * was. A folder gets its name, or the one of what it replaces, only once everything is in it.
 */
async function carry(from: FileSource, to: FileSource, branch: Branch, into: string, tally: Tally, signal: AbortSignal, over: Over, nested = false) {
  if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
  if (branch.whole) return;
  const { file, inside } = branch;
  if (file.folder) {
    if (!to.createFolder) throw new FilesProblem("no_folders", "Folders can't be copied there. Pick the files in it instead.");
    if (branch.made === undefined) {
      const taken = new Set((await to.list(into, signal)).map((item) => item.name));
      const name = nested || !to.rename ? file.name : unfinished(file.name);
      branch.made = (await to.createFolder(into, freeName(name, taken, true))).path;
    }
    for (const item of inside) await carry(from, to, item, branch.made, tally, signal, over, true);
    const old = over.get(file.path);
    if (old && to.swap) {
      if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
      await orBoth(to.swap(branch.made, old), file.path, over);
      branch.made = old.path;
    } else if (!nested) await giveName(to, branch, into, signal);
    branch.whole = true;
    return;
  }
  if (!to.add) throw new FilesProblem("no_adding", "Files can't be copied there.");
  // Most of the wait is on the way from or to a computer, or from iCloud, so that part is counted.
  const away = isComputer(to);
  const progress: Progress = (done, total) => tally.show(total ? done / total : 0, file);
  const { uri, file: now, part } = await from.contents(file, away ? undefined : progress, signal, true);
  if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
  const added = await orBoth(to.add(uri, file.name, into, away ? progress : undefined, signal, over.get(file.path)), file.path, over);
  [branch.file, branch.made, branch.whole, branch.part] = [now, added.path, true, part];
  tally.bytes += file.size;
  tally.files++;
  tally.show(0);
}

/**
 * Copies or moves files into a folder, in the same place or another one. It goes on while other pages are open. What
 * the person wants replaced is in `chosen`; any other name that is taken gets a number.
 */
export function startCopy(
  from: OpenPlace,
  files: readonly PhoneFile[],
  to: OpenPlace,
  into: string,
  toName: string,
  how: "copy" | "move",
  chosen: Over = new Map(),
) {
  if (!files.length) return;
  const over: Over = new Map(chosen);
  const what = titleFor(files);
  const same = from.place.id === to.place.id;
  const { source } = from;
  const target = to.source;
  // What is copied is taken off this list, so trying again goes on with the rest.
  const left = [...files];
  /** Those that are in the new place, but may still have to leave the old one. */
  const there = new Set<PhoneFile>();
  const labels = {
    doing: `${how === "move" ? "Moving" : "Copying"} ${what} to ${toName}`,
    done: `${how === "move" ? "Moved" : "Copied"} ${what} to ${toName}`,
    failed: `Couldn't ${how} ${what} to ${toName}`,
  };
  /** Originals that a move left where they were, and why. */
  const stayed = new Map<PhoneFile, string>();
  const leave = async (gone: PhoneFile[], signal: AbortSignal) => {
    if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
    await source.remove?.(gone);
    return undefined;
  };
  /** `ends` takes the original away and says why it stayed, if it did. Without it, the original is just removed. */
  const each = async (signal: AbortSignal, act: (file: PhoneFile) => Promise<void>, ends?: (file: PhoneFile) => Promise<string | undefined>) => {
    while (left[0]) {
      const file = left[0];
      if (!there.has(file)) await act(file);
      there.add(file);
      // iOS asks before a photo is deleted, so it asks once for all of them, at the end.
      if (how === "move" && !source.iosAsks) {
        if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
        const why = ends ? await ends(file) : await leave([file], signal);
        if (why) stayed.set(file, why);
      }
      left.shift();
    }
    let kept = false;
    if (how === "move" && source.iosAsks) {
      const going = files.filter((file) => !stayed.has(file));
      try {
        if (going.length) await leave(going, signal);
      } catch (error) {
        // The person said no to iOS. The copies are there and the photos stayed, so it became a copy.
        if (!wasStopped(error) || signal.aborted) throw error;
        kept = true;
      }
    }
    const [first] = stayed;
    if (kept) return { label: `Copied ${what} to ${toName}` };
    if (first) {
      const at = `stayed ${isComputer(source) ? "on" : "in"} ${from.place.name}`;
      const note =
        files.length === 1 ? `The original ${at} because ${first[1]}.`
        : stayed.size === 1 ? `“${first[0].name}” also ${at} because ${first[1]}.`
        : `${countText(stayed.size, "item")} also ${at}, because they changed or weren't copied whole.`;
      return { label: stayed.size === files.length ? `Copied ${what} to ${toName}` : labels.done, note };
    }
  };
  const places = [from.place.id, to.place.id];
  if (same && source.put) {
    const { put: inside } = source;
    const far = isComputer(source);
    const work = goingOn((progress, signal) => inside([...files], into, how, progress, signal, over));
    run({
      labels, places, here: false, alone: far,
      // On this phone Stop ends it before the next file, and one file is over at once.
      whole: !far && files.length === 1,
      act: (progress, signal) => work((done, total) => (far || total > 1) && progress(done, total, far ? "bytes" : "files"), signal),
    });
  } else if (isComputer(source) && isComputer(target)) {
    /** What each original was before its first copy began. That stays when the copy is tried again. */
    const leaves = new Map<PhoneFile, Leave>();
    run({
      labels, places, here: false, alone: how === "copy" && files.length === 1,
      act: (progress, signal) => {
        // A folder's size is known once the computer starts to send it.
        let before = 0;
        return each(signal, async (file) => {
          const ends = leaves.has(file) ? undefined : await source.setOut?.(file, target, into, how);
          if (ends) leaves.set(file, ends);
          const rest = left.slice(1).reduce((all, item) => all + item.size, 0);
          let size = file.size;
          await orBoth(copyBetween(source, file, target, into, over.get(file.path), (done, total) => {
            size = total;
            progress(before + done, before + total + rest);
          }, signal), file.path, over);
          before += size;
        }, async (file) => {
          const ends = leaves.get(file);
          return ends ? ends([], "") : leave([file], signal);
        });
      },
    });
  } else {
    const branches = new Map<PhoneFile, Branch>();
    const hidden = new Map<PhoneFile, number>();
    const leaves = new Map<PhoneFile, Leave>();
    run({
      labels, places, here: true, alone: false,
      act: async (progress, signal) => {
        for (const file of left) {
          const begun = branches.get(file);
          if (begun?.made !== undefined || begun?.whole) continue;
          const ends = await source.setOut?.(file, target, into, how);
          if (ends) leaves.set(file, ends);
          hidden.set(file, 0);
          branches.set(file, await grow(source, file, () => hidden.set(file, (hidden.get(file) ?? 0) + 1), signal));
        }
        const all = (of: (file: PhoneFile) => number, done?: boolean) => [...branches.values()].reduce((so, branch) => so + sum(branch, of, done), 0);
        const [bytes, count] = [all(sizeOf), all(oneOf)];
        const tally: Tally = {
          bytes: all(sizeOf, true),
          files: all(oneOf, true),
          // Photos doesn't say how large its files are, so then the files are counted.
          show: (part, file) => (bytes ? progress(tally.bytes + part * (file?.size ?? 0), bytes) : progress(tally.files + part, count, "files")),
        };
        const ending = await each(
          signal,
          async (file) => {
            const branch = branches.get(file)!;
            await carry(source, target, branch, into, tally, signal, over);
            if (how === "move" && branch.part) stayed.set(file, "it has more to it than what was copied, such as a Live Photo's video");
          },
          async (file) => {
            const branch = branches.get(file)!;
            const ends = leaves.get(file);
            return ends ? ends(copied(branch), branch.made ?? "") : leave([file], signal);
          },
        );
        const out = [...hidden.values()].reduce((so, items) => so + items, 0);
        if (!out || ending) return ending;
        const items = countText(out, "hidden item");
        const at = `${isComputer(source) ? "on" : "in"} ${from.place.name}`;
        return { label: labels.done, note: how === "move" ? `${items} went to the Trash ${at} instead.` : `${items} stayed ${at}.` };
      },
    });
  }
}

/** Makes a copy beside each file. */
export function startDuplicate({ place, source }: OpenPlace, files: readonly PhoneFile[]) {
  const { duplicate } = source;
  if (!duplicate) return;
  const what = titleFor(files);
  run({
    labels: { doing: `Duplicating ${what}`, done: `Duplicated ${what}`, failed: `Couldn't duplicate ${what}` },
    places: [place.id],
    here: false,
    alone: isComputer(source),
    whole: true,
    act: goingOn(() => duplicate([...files])),
  });
}

/** Puts back what was moved to a computer's Trash. */
export function startPutBack(placeId: string, what: string, back: PutBack) {
  run({
    labels: { doing: `Putting back ${what}`, done: `Put back ${what}`, failed: `Couldn't put back ${what}` },
    places: [placeId],
    here: false,
    alone: true,
    whole: true,
    act: goingOn(back),
  });
}

/** Looks at which names are taken before files are added, which can take a while with a computer. It shows only when it does. */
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

/** Adds files the person picked with the phone's own picker. */
export function startAdding(files: readonly Going[], to: OpenPlace, into: string, toName: string, chosen: Over = new Map()) {
  const { add } = to.source;
  if (!add || !files.length) return;
  const what = files.length === 1 ? `“${files[0]!.name}”` : countText(files.length, "file");
  const left = [...files];
  const over: Over = new Map(chosen);
  run({
    labels: { doing: `Adding ${what} to ${toName}`, done: `Added ${what} to ${toName}`, failed: `Couldn't add ${what} to ${toName}` },
    places: [to.place.id],
    here: true,
    alone: false,
    given: () => dropPicked(left),
    act: async (progress, signal) => {
      const total = files.reduce((sum, file) => sum + file.size, 0);
      const added = () => {
        const file = left.shift();
        if (file) dropPicked([file]);
      };
      while (left[0]) {
        const before = total - left.reduce((sum, file) => sum + file.size, 0);
        const { path: uri, name, size } = left[0];
        try {
          await orBoth(add(uri, name, into, (done, all) => progress(before + (all ? (size * done) / all : 0), total), signal, over.get(uri)), uri, over);
        } catch (error) {
          // It may have landed, so adding it once more could make a second one. The others can still go.
          if (!(error instanceof FilesProblem) || error.rest !== null || signal.aborted || left.length < 2) throw error;
          added();
          throw new FilesProblem(error.code, `“${name}”: ${error.message} Trying again goes on with the others.`);
        }
        added();
      }
    },
  });
}

/** Lets go of picked files that aren't added after all. */
export const dropPicked = (files: readonly Going[]) => files.forEach(({ path }) => dropFile(new File(path)));

/** Opens the phone's own picker, and keeps what was picked where Misty can still read it later. */
export async function pickFiles(): Promise<Going[]> {
  const picked = await File.pickFileAsync({ multipleFiles: true });
  if (picked.canceled) return [];
  const files: Going[] = [];
  for (const file of picked.result) {
    const kept = comingFile(file.name);
    await file.copy(kept);
    files.push({ path: kept.uri, name: file.name, folder: false, size: kept.size });
  }
  return files;
}
