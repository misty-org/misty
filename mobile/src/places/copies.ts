import { File } from "expo-file-system";
import { copyBetween, isComputer } from "./computer_source";
import { goingOn, run, type Rest } from "./copy_list";
import { countText, folderAbove, freeName, titleFor } from "./file_words";
import { comingFile, dropFile } from "./phone_cache";
import { FilesProblem, wasStopped, type FileSource, type Going, type Leave, type OpenPlace, type Over, type PhoneFile, type Progress, type PutBack } from "./source";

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

/** Whether a place is off this phone, and so keeps hidden files as they are. */
const isAway = (source: FileSource) => isComputer(source) || Boolean(source.far);

/** Everything in a folder, all the way down, so it is known how much there is before it starts. Without `leftOut`, hidden files come too. */
async function grow(source: FileSource, file: PhoneFile, leftOut: (() => void) | undefined, signal: AbortSignal): Promise<Branch> {
  if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
  if (!file.folder) return { file, inside: [] };
  const found = await source.list(file.path, signal, { hidden: true });
  if (found.cut) throw new FilesProblem("too_many", `“${file.name}” holds too many files to copy this way.`);
  const inside: Branch[] = [];
  for (const item of found) {
    // This phone doesn't keep hidden files, so there they are counted for the person instead.
    if (!item.hidden || (!leftOut && !leavings.test(item.name))) inside.push(await grow(source, item, leftOut, signal));
    else if (!leavings.test(item.name)) leftOut?.();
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
  const there = await to.list(into, signal, { hidden: true });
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
async function carry(from: FileSource, to: FileSource, branch: Branch, into: string, tally: Tally, signal: AbortSignal, rest: Rest, over: Over, nested = false) {
  if (!branch.whole && !branch.file.folder) await rest();
  if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
  if (branch.whole) return;
  const { file, inside } = branch;
  if (file.folder) {
    if (!to.createFolder) throw new FilesProblem("no_folders", "Folders can't be copied there. Pick the files in it instead.");
    if (branch.made === undefined) {
      const taken = new Set((await to.list(into, signal, { hidden: true })).map((item) => item.name));
      const name = nested || !to.rename ? file.name : unfinished(file.name);
      branch.made = (await to.createFolder(into, freeName(name, taken, true))).path;
    }
    for (const item of inside) await carry(from, to, item, branch.made, tally, signal, rest, over, true);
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
  // Most of the wait is on the way from or to a computer or a storage, or from iCloud, so that part is counted.
  const away = isComputer(to) || Boolean(to.far && !from.far && !isComputer(from));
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
  const each = async (signal: AbortSignal, rest: Rest, act: (file: PhoneFile) => Promise<void>, ends?: (file: PhoneFile) => Promise<string | undefined>) => {
    while (left[0]) {
      const file = left[0];
      await rest();
      if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
      if (!there.has(file)) await act(file);
      there.add(file);
      // iOS asks before a photo is deleted, so it asks once for all of them, at the end.
      if (how === "move" && !source.phoneAsks) {
        if (signal.aborted) throw new FilesProblem("stopped", "The copy was stopped.");
        const why = ends ? await ends(file) : await leave([file], signal);
        if (why) stayed.set(file, why);
      }
      left.shift();
    }
    let kept = false;
    if (how === "move" && source.phoneAsks) {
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
  if (same && source.put && !(source.far && how === "copy")) {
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
      labels, places, here: false, alone: how === "copy" && files.length === 1, rests: files.length > 1,
      act: (progress, signal, rest) => {
        // A folder's size is known once the computer starts to send it.
        let before = 0;
        return each(signal, rest, async (file) => {
          const ends = leaves.has(file) ? undefined : await source.setOut?.(file, target, into, how);
          if (ends) leaves.set(file, ends);
          const after = left.slice(1).reduce((all, item) => all + item.size, 0);
          let size = file.size;
          await orBoth(copyBetween(source, file, target, into, over.get(file.path), (done, total) => {
            size = total;
            progress(before + done, before + total + after);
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
    const carries = isAway(source) && isAway(target);
    run({
      labels, places, here: true, alone: false, rests: true,
      act: async (progress, signal, rest) => {
        for (const file of left) {
          const begun = branches.get(file);
          if (begun?.made !== undefined || begun?.whole) continue;
          const ends = await source.setOut?.(file, target, into, how);
          if (ends) leaves.set(file, ends);
          hidden.set(file, 0);
          branches.set(file, await grow(source, file, carries ? undefined : () => hidden.set(file, (hidden.get(file) ?? 0) + 1), signal));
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
          rest,
          async (file) => {
            const branch = branches.get(file)!;
            await carry(source, target, branch, into, tally, signal, rest, over);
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
  if (source.far) {
    const at = { place, source };
    // A search can find files in several folders, and each copy stays beside its own.
    for (const above of new Set(files.map(({ path }) => folderAbove(path))))
      startCopy(at, files.filter(({ path }) => folderAbove(path) === above), at, above, above === place.root ? place.name : above.slice(above.lastIndexOf("/") + 1), "copy");
    return;
  }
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
    rests: files.length > 1,
    act: async (progress, signal, rest) => {
      const total = files.reduce((sum, file) => sum + file.size, 0);
      const added = () => {
        const file = left.shift();
        if (file) dropPicked([file]);
      };
      while (left[0]) {
        await rest();
        if (signal.aborted) throw new FilesProblem("stopped", "Stopped.");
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
