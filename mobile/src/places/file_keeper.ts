import type { Keeper, Write } from "@/library/edit/keeper";
import { useFiles } from "./files_store";
import { unsavedFile } from "./phone_cache";
import { FilesProblem, type FilePlace, type FileSource, type PhoneFile } from "./source";
import { forgetUnsaved, keepBoth, noteUnsaved, offerUnsaved, type Unsaved } from "./unsaved";

export type FileKeeper = Keeper & {
  /** Saves over this one from now on, because the file got another name. */
  follow: (file: PhoneFile) => void;
  /** Keeps the changes as a copy beside a file that changed meanwhile, and goes on with the copy. */
  both: () => Promise<void>;
  /** Forgets the changes, because the file was deleted. */
  drop: () => void;
  /** The file's name while its last change isn't even written down on this phone. */
  behind: () => string | undefined;
};

const open = new Map<FileKeeper, string>();
/** Lists the keeper of an open file until what this returns is called. */
export function listKeeper(placeId: string, keeper: FileKeeper) {
  open.set(keeper, placeId);
  return () => void open.delete(keeper);
}
/** The keepers of the files that are open now, for the places this is true for. */
export const openKeepers = (wanted: (placeId: string) => boolean) => [...open].filter(([, placeId]) => wanted(placeId)).map(([keeper]) => keeper);

export type Told = {
  onSaved: (file: PhoneFile) => void;
  /** Nothing when it is saved again. `changed` when the file isn't what was opened any more. */
  onProblem: (problem?: { message: string; changed: boolean }) => void;
};

/** How long after the last change it is written down on this phone. */
const soon = 700;
/** And how long until a computer gets it. Each time, the file it replaces goes to the Trash there. */
const later = 20_000;

/**
 * Saves a file of Files as it is edited, over the one it came from and only while that one is still what
 * was opened. Until then the changes are kept on this phone. It holds and flushes as the Library's does.
 * `left` says that the file's page is closed, so what goes wrong has to be told somewhere else.
 */
export function makeFileKeeper(
  { place, source, file, folder }: { place: FilePlace; source: FileSource; file: PhoneFile; folder: string },
  told: () => Told,
  left: () => boolean,
): FileKeeper {
  let target = file;
  const wait = place.kind === "computer" ? later : soon;
  let waiting: Write | undefined;
  /** What isn't saved yet, on this phone. */
  let draft: Unsaved | undefined;
  let changed = false;
  let timers: ReturnType<typeof setTimeout>[] = [];
  let line = Promise.resolve();
  const held = new Set<Promise<unknown>>();

  const settle = async () => {
    while (held.size) await Promise.allSettled(held);
  };
  const quiet = () => {
    timers.forEach(clearTimeout);
    timers = [];
  };
  const tell = (error: unknown) => {
    changed = error instanceof FilesProblem && error.code === "changed";
    const message = changed ? `“${target.name}” changed ${place.kind === "computer" ? "on" : "in"} ${place.name} while you were editing it.` : error instanceof Error ? error.message : "Try again.";
    told().onProblem({ message: changed ? message : `Not saved. ${message}`, changed });
    if (left() && draft) {
      offerUnsaved(place, source, draft, message, changed);
      draft = undefined;
    }
  };
  const write = async () => {
    const act = waiting;
    waiting = undefined;
    if (!act) return true;
    const to = unsavedFile(target.name);
    try {
      await act(to.uri);
      const before = draft;
      draft = { placeId: place.id, file: target, folder, uri: to.uri };
      await noteUnsaved(draft);
      if (before) forgetUnsaved(before.uri);
      return true;
    } catch (error) {
      waiting ??= act;
      tell(error);
      return false;
    }
  };
  const arrived = (saved: PhoneFile) => {
    if (draft) forgetUnsaved(draft.uri);
    draft = undefined;
    target = saved;
    changed = false;
    told().onSaved(saved);
    told().onProblem(undefined);
    useFiles.getState().changed(place.id);
  };
  const save = async () => {
    quiet();
    await settle();
    if (!(await write()) || !draft || !source.save) return;
    // A file that changed meanwhile is never saved over. The person says what to do with both.
    if (changed) {
      if (left()) tell(new FilesProblem("changed", ""));
      return;
    }
    try {
      arrived(await source.save(target, draft.uri));
    } catch (error) {
      tell(error);
    }
  };
  const next = (act: () => Promise<unknown>) => (line = line.then(act).then(() => undefined));
  const made: FileKeeper = {
    drop() {
      quiet();
      waiting = undefined;
      if (draft) forgetUnsaved(draft.uri);
      draft = undefined;
    },
    behind: () => (waiting ? target.name : undefined),
    flush: () => next(save),
    hold(work) {
      held.add(work);
      const done = () => void held.delete(work);
      work.then(done, done);
      return work;
    },
    changed(act) {
      waiting = act;
      quiet();
      timers = [
        setTimeout(() => void next(() => settle().then(write)), soon),
        setTimeout(() => void next(save), wait),
      ];
    },
    follow(renamed) {
      target = renamed;
      if (draft) draft = { ...draft, file: renamed };
    },
    both: () =>
      next(async () => {
        await settle();
        if (!(await write()) || !draft) return;
        try {
          arrived(await keepBoth(source, draft));
        } catch (error) {
          // Both are still to be kept, so the question stays.
          told().onProblem({ message: `The copy couldn't be saved. ${error instanceof Error ? error.message : ""}`.trim(), changed: true });
        }
      }),
  };
  return made;
}
